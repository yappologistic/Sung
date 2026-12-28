//! Named pipes, with an end to every wait.
//! <https://learn.microsoft.com/windows/win32/ipc/named-pipes>

use std::io;
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_IO_PENDING, ERROR_NO_DATA, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED,
    GENERIC_READ, GENERIC_WRITE, HANDLE, WAIT_OBJECT_0, WIN32_ERROR,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, FILE_FLAGS_AND_ATTRIBUTES,
    FILE_SHARE_NONE, OPEN_EXISTING, PIPE_ACCESS_DUPLEX, ReadFile, SECURITY_IDENTIFICATION,
    SECURITY_SQOS_PRESENT, WriteFile,
};
use windows::Win32::System::IO::{
    CancelIoEx, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeServerProcessId,
    PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES,
    PIPE_WAIT, PeekNamedPipe, WaitNamedPipeW,
};
use windows::Win32::System::Threading::{
    CreateEventW, INFINITE, ResetEvent, SetEvent, WaitForMultipleObjects, WaitForSingleObject,
};
use windows::core::{HSTRING, PCWSTR};

use super::person::{self, Only};
use super::process::Process;
use crate::line::Line;

/// What the system keeps for a side that does not read yet. The longest line about a song fits many
/// times.
const BUFFER: u32 = 1 << 16;

/// The name of the pipe. Everybody's pipes are in one place, so it says whose it is.
fn path(name: &str) -> io::Result<HSTRING> {
    Ok(format!(r"\\.\pipe\{name}.{}", person::number()?).into())
}

fn handle(owned: &OwnedHandle) -> HANDLE {
    HANDLE(owned.as_raw_handle())
}

/// Gives a handle that was just made its owner.
fn own(handle: HANDLE) -> OwnedHandle {
    #[expect(unsafe_code, reason = "the handle gets an owner")]
    // SAFETY: this is only called with what a call of the system has just made and returned.
    unsafe {
        OwnedHandle::from_raw_handle(handle.0)
    }
}

/// An event that stays set until it is reset. One with a name is the same for all who ask for it.
fn event(name: Option<&HSTRING>) -> io::Result<OwnedHandle> {
    let name = name.map_or(PCWSTR::null(), |name| PCWSTR(name.as_ptr()));
    #[expect(unsafe_code, reason = "a call of the system")]
    // SAFETY: the name, if there is one, ends with a zero and outlives the call.
    let event = unsafe { CreateEventW(None, true, false, name) }?;
    Ok(own(event))
}

fn set(event: &OwnedHandle) {
    #[expect(unsafe_code, reason = "a call of the system without pointers")]
    // SAFETY: the handle is open.
    let _ = unsafe { SetEvent(handle(event)) };
}

/// The error as the standard library knows it, which has a kind for a pipe that is broken.
fn known(error: &windows::core::Error) -> io::Error {
    WIN32_ERROR::from_error(error).map_or_else(
        || io::Error::other(error.message()),
        |code| io::Error::from_raw_os_error(code.0.cast_signed()),
    )
}

/// Milliseconds from now, rounded up, so that a wait does not end just before.
fn left(until: Option<Instant>) -> u32 {
    until.map_or(INFINITE, |until| {
        let left = until.saturating_duration_since(Instant::now());
        u32::try_from(left.as_micros().div_ceil(1000)).unwrap_or(INFINITE - 1)
    })
}

/// One end of a pipe.
#[derive(Debug)]
pub(crate) struct Stream {
    pipe: OwnedHandle,
    /// Set by the system when a read or a write is over.
    over: OwnedHandle,
}

impl Stream {
    pub(crate) fn connect(name: &str, until: Instant) -> io::Result<Self> {
        let path = path(name)?;
        // The other side may ask who this is, but not act in their name.
        let flags = FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION;
        loop {
            #[expect(unsafe_code, reason = "a call of the system")]
            // SAFETY: the path ends with a zero and outlives the call.
            let pipe = unsafe {
                CreateFileW(
                    &path,
                    (GENERIC_READ | GENERIC_WRITE).0,
                    FILE_SHARE_NONE,
                    None,
                    OPEN_EXISTING,
                    flags,
                    None,
                )
            };
            match pipe {
                Ok(pipe) => {
                    return Ok(Self {
                        pipe: own(pipe),
                        over: event(None)?,
                    });
                }
                Err(error) if error.code() == ERROR_PIPE_BUSY.to_hresult() => {
                    let left = left(Some(until));
                    // Zero would be the time the pipe itself names.
                    if left == 0 {
                        return Err(io::ErrorKind::TimedOut.into());
                    }
                    #[expect(unsafe_code, reason = "a call of the system")]
                    // SAFETY: the path ends with a zero and outlives the call.
                    let _ = unsafe { WaitNamedPipeW(&path, left) };
                }
                Err(error) => return Err(known(&error)),
            }
        }
    }

    /// Nothing once the other side has gone.
    pub(crate) fn read(&self, into: &mut [u8], until: Option<Instant>) -> io::Result<usize> {
        let mut state = self.state();
        #[expect(unsafe_code, reason = "a call of the system")]
        // SAFETY: `into` and `state` stay where they are until `finish` says that the system is done
        // with them. The handle was opened for this way of reading.
        let begun = unsafe { ReadFile(handle(&self.pipe), Some(into), None, Some(&raw mut state)) };
        match self.finish(begun, &state, until) {
            Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(0),
            read => read,
        }
    }

    pub(crate) fn write(&self, bytes: &[u8], until: Instant) -> io::Result<usize> {
        let mut state = self.state();
        #[expect(unsafe_code, reason = "a call of the system")]
        // SAFETY: as for reading.
        let begun =
            unsafe { WriteFile(handle(&self.pipe), Some(bytes), None, Some(&raw mut state)) };
        self.finish(begun, &state, Some(until))
    }

    pub(crate) fn is_open(&self) -> bool {
        #[expect(unsafe_code, reason = "a call of the system without pointers")]
        // SAFETY: the handle is open, and what is not given may be left out.
        unsafe { PeekNamedPipe(handle(&self.pipe), None, 0, None, None, None) }.is_ok()
    }

    pub(crate) fn answerer(&self) -> io::Result<Process> {
        let mut number = 0;
        #[expect(unsafe_code, reason = "a call of the system")]
        // SAFETY: the handle is open, and `number` outlives the call.
        unsafe { GetNamedPipeServerProcessId(handle(&self.pipe), &raw mut number) }?;
        Process::open(number)
    }

    fn state(&self) -> OVERLAPPED {
        OVERLAPPED {
            hEvent: handle(&self.over),
            ..OVERLAPPED::default()
        }
    }

    /// Waits for a read or a write that has begun. In every case it is over when this returns.
    fn finish(
        &self,
        begun: windows::core::Result<()>,
        state: &OVERLAPPED,
        until: Option<Instant>,
    ) -> io::Result<usize> {
        if let Err(error) = begun
            && error.code() != ERROR_IO_PENDING.to_hresult()
        {
            return Err(known(&error));
        }
        let (pipe, mut count) = (handle(&self.pipe), 0);
        #[expect(unsafe_code, reason = "calls of the system")]
        // SAFETY: `state` is that of the read or write that was begun on this handle, and it and
        // `count` outlive the calls. What did not end in time is called off, and the last call
        // returns only when the system is done with it, one way or the other.
        let ended = unsafe {
            GetOverlappedResultEx(pipe, state, &raw mut count, left(until), false).or_else(|_| {
                let _ = CancelIoEx(pipe, Some(state));
                GetOverlappedResult(pipe, state, &raw mut count, true)
            })
        };
        ended
            .map(|()| count as usize)
            .map_err(|error| known(&error))
    }
}

/// Where others call. Only one program can have a name at a time.
#[derive(Debug)]
pub struct Door {
    path: HSTRING,
    only: Only,
    /// There is always one that waits for a call, or a caller in between would find nobody.
    next: Stream,
    closing: Arc<OwnedHandle>,
    /// Is there while the door is, for who looks for it.
    _opened: OwnedHandle,
}

/// Ends the waiting of a [`Door`] when it is dropped.
#[derive(Debug)]
pub struct Closer(Arc<OwnedHandle>);

impl Drop for Closer {
    fn drop(&mut self) {
        set(&self.0);
    }
}

impl Door {
    /// Opens it, and tells who waits for that. The name is taken if this fails with `AddrInUse`.
    pub fn open(name: &str) -> io::Result<(Self, Closer)> {
        let path = path(name)?;
        let only = Only::me()?;
        let next = instance(&path, &only, FILE_FLAG_FIRST_PIPE_INSTANCE)?;
        let closing = Arc::new(event(None)?);
        let opened = Opening::watch(name)?.0;
        set(&opened);
        let closer = Closer(Arc::clone(&closing));
        let door = Self {
            path,
            only,
            next,
            closing,
            _opened: opened,
        };
        Ok((door, closer))
    }

    /// Waits for a call. `None` once the [`Closer`] is dropped, or if the system refuses.
    pub fn wait(&mut self) -> Option<Line> {
        while !self.is_called()? {}
        let next = instance(&self.path, &self.only, FILE_FLAGS_AND_ATTRIBUTES(0)).ok()?;
        Some(Line::over(std::mem::replace(&mut self.next, next)))
    }

    /// `Some(false)` if somebody has called and gone again.
    fn is_called(&self) -> Option<bool> {
        let pipe = handle(&self.next.pipe);
        let mut state = self.next.state();
        #[expect(unsafe_code, reason = "a call of the system")]
        // SAFETY: `state` stays where it is until the call is over: either it did not begin, or it
        // is waited for below.
        let begun = unsafe { ConnectNamedPipe(pipe, Some(&raw mut state)) };
        let Err(error) = begun else {
            return Some(true);
        };
        if error.code() == ERROR_PIPE_CONNECTED.to_hresult() {
            return Some(true);
        }
        if error.code() == ERROR_NO_DATA.to_hresult() {
            #[expect(unsafe_code, reason = "a call of the system without pointers")]
            // SAFETY: the handle is open.
            unsafe { DisconnectNamedPipe(pipe) }.ok()?;
            return Some(false);
        }
        if error.code() != ERROR_IO_PENDING.to_hresult() {
            return None;
        }
        let both = [handle(&self.closing), handle(&self.next.over)];
        #[expect(unsafe_code, reason = "a call of the system without pointers")]
        // SAFETY: both handles are open.
        let first = unsafe { WaitForMultipleObjects(&both, false, INFINITE) };
        // The time is up, so what is not there by now is called off.
        let called = self.next.finish(Ok(()), &state, Some(Instant::now()));
        (first != WAIT_OBJECT_0 && called.is_ok()).then_some(true)
    }
}

fn instance(path: &HSTRING, only: &Only, first: FILE_FLAGS_AND_ATTRIBUTES) -> io::Result<Stream> {
    let over = event(None)?;
    let security = only.attributes();
    #[expect(unsafe_code, reason = "a call of the system")]
    // SAFETY: the path ends with a zero, and it and what `security` points to, which belongs to
    // `only`, outlive the call.
    let pipe = unsafe {
        CreateNamedPipeW(
            path,
            PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | first,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            BUFFER,
            BUFFER,
            0,
            Some(&raw const security),
        )
    };
    if pipe.is_invalid() {
        let error = io::Error::last_os_error();
        // That is how it says that there is one with this name.
        let taken = Some(ERROR_ACCESS_DENIED.0.cast_signed());
        return Err(if error.raw_os_error() == taken {
            io::ErrorKind::AddrInUse.into()
        } else {
            error
        });
    }
    Ok(Stream {
        pipe: own(pipe),
        over,
    })
}

/// Hears when a [`Door`] is opened.
#[derive(Debug)]
pub struct Opening(OwnedHandle);

impl Opening {
    /// Listens for the door of this name.
    pub fn watch(name: &str) -> io::Result<Self> {
        let name = format!(r"Local\{name}.{}", person::number()?);
        event(Some(&name.into())).map(Self)
    }

    /// Forgets a door that was opened before.
    pub fn forget(&mut self) {
        #[expect(unsafe_code, reason = "a call of the system without pointers")]
        // SAFETY: the handle is open.
        let _ = unsafe { ResetEvent(handle(&self.0)) };
    }

    /// Waits until one is opened, or was since [`Opening::forget`], for at most this long.
    pub fn wait(&mut self, within: Duration) {
        let until = Instant::now() + within;
        #[expect(unsafe_code, reason = "a call of the system without pointers")]
        // SAFETY: the handle is open.
        unsafe {
            WaitForSingleObject(handle(&self.0), left(Some(until)))
        };
    }
}
