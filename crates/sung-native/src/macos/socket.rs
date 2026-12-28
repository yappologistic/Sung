//! Sockets in a folder of the person, with an end to every wait.

use std::ffi::OsString;
use std::io::{self, ErrorKind, Read as _, Write as _};
use std::os::fd::AsRawFd as _;
use std::os::unix::ffi::OsStringExt as _;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, sync_channel};
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};

use super::notice::{self, Notice};
use super::process::Process;
use crate::line::Line;

/// The file of a door. Its folder is one that the system makes for each person and lets nobody else
/// into. Unlike the one for temporary files, it is not tidied up while the player runs. Its path is
/// short, because that of a socket has no more than 104 bytes.
///
/// The name alone is taken: the system makes a folder there for each program, named as the program
/// is, and puts the shaders into it that it has made for its windows.
fn path(name: &str) -> io::Result<PathBuf> {
    let mut folder = vec![0_u8; 1024];
    #[expect(unsafe_code, reason = "a call of the system")]
    // SAFETY: it writes no more than the length that it is given.
    let length = unsafe {
        libc::confstr(
            libc::_CS_DARWIN_USER_CACHE_DIR,
            folder.as_mut_ptr().cast(),
            folder.len(),
        )
    };
    // The zero at the end is counted, and so is what did not fit.
    if length == 0 || length > folder.len() {
        return Err(io::Error::last_os_error());
    }
    folder.truncate(length - 1);
    Ok(Path::new(&OsString::from_vec(folder)).join(format!("{name}~")))
}

/// By its beginning only programs of the same person can send it:
/// `notify(3)`, "NAMESPACE CONVENTIONS".
fn opening(name: &str) -> String {
    let person = rustix::process::getuid().as_raw();
    format!("user.uid.{person}.{name}")
}

/// Waits until one of them has something, or is closed at the other end.
fn wait(fds: &mut [PollFd<'_>], until: Option<Instant>) -> io::Result<()> {
    loop {
        let left = until.map(|until| until.saturating_duration_since(Instant::now()));
        let left = left.and_then(|left| Timespec::try_from(left).ok());
        match poll(fds, left.as_ref()) {
            Ok(0) => return Err(ErrorKind::TimedOut.into()),
            Ok(_) => return Ok(()),
            Err(rustix::io::Errno::INTR) => {}
            Err(error) => return Err(error.into()),
        }
    }
}

/// One end of a connection. Nothing it does waits by itself.
#[derive(Debug)]
pub(crate) struct Stream(UnixStream);

impl Stream {
    /// The system says at once whether somebody is there, so there is nothing to wait for.
    pub(crate) fn connect(name: &str, _: Instant) -> io::Result<Self> {
        Self::over(UnixStream::connect(path(name)?)?)
    }

    fn over(stream: UnixStream) -> io::Result<Self> {
        stream.set_nonblocking(true)?;
        Ok(Self(stream))
    }

    /// Nothing once the other side has gone.
    pub(crate) fn read(&self, into: &mut [u8], until: Option<Instant>) -> io::Result<usize> {
        self.patiently(PollFlags::IN, until, || match (&self.0).read(into) {
            Err(error) if error.kind() == ErrorKind::ConnectionReset => Ok(0),
            read => read,
        })
    }

    pub(crate) fn write(&self, bytes: &[u8], until: Instant) -> io::Result<usize> {
        self.patiently(PollFlags::OUT, Some(until), || (&self.0).write(bytes))
    }

    pub(crate) fn is_open(&self) -> bool {
        let mut fds = [PollFd::new(&self.0, PollFlags::IN)];
        let _ = wait(&mut fds, Some(Instant::now()));
        let [fd] = fds;
        !fd.revents().contains(PollFlags::HUP)
    }

    pub(crate) fn answerer(&self) -> io::Result<Process> {
        let mut number: libc::pid_t = 0;
        let mut size = libc::socklen_t::try_from(size_of_val(&number)).map_err(io::Error::other)?;
        #[expect(unsafe_code, reason = "a call of the system")]
        // SAFETY: the socket is open, and the system writes no more than `size` bytes to `number`.
        let known = unsafe {
            libc::getsockopt(
                self.0.as_raw_fd(),
                libc::SOL_LOCAL,
                libc::LOCAL_PEERPID,
                (&raw mut number).cast(),
                &raw mut size,
            )
        };
        if known != 0 {
            return Err(io::Error::last_os_error());
        }
        Process::open(number)
    }

    fn patiently(
        &self,
        wanted: PollFlags,
        until: Option<Instant>,
        mut work: impl FnMut() -> io::Result<usize>,
    ) -> io::Result<usize> {
        loop {
            match work() {
                Err(error) if error.kind() == ErrorKind::WouldBlock => {
                    wait(&mut [PollFd::new(&self.0, wanted)], until)?;
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                done => return done,
            }
        }
    }
}

/// Where others call. Only one program can have a name at a time.
#[derive(Debug)]
pub struct Door {
    listener: UnixListener,
    path: PathBuf,
    /// Closed at the other end when there is nothing more to wait for.
    closed: UnixStream,
}

/// Ends the waiting of a [`Door`] when it is dropped.
#[derive(Debug)]
pub struct Closer {
    _other: UnixStream,
}

impl Door {
    /// Opens it, and tells who waits for that. The name is taken if this fails with `AddrInUse`.
    pub fn open(name: &str) -> io::Result<(Self, Closer)> {
        let path = path(name)?;
        let listener = match UnixListener::bind(&path) {
            Err(error) if error.kind() == ErrorKind::AddrInUse => {
                // The file outlives a program that was ended. Then nobody answers there.
                let answer = UnixStream::connect(&path).map_err(|error| error.kind());
                if answer.err() != Some(ErrorKind::ConnectionRefused) {
                    return Err(error);
                }
                std::fs::remove_file(&path)?;
                UnixListener::bind(&path)?
            }
            bound => bound?,
        };
        listener.set_nonblocking(true)?;
        let (closed, other) = UnixStream::pair()?;
        notice::post(&opening(name));
        let door = Self {
            listener,
            path,
            closed,
        };
        Ok((door, Closer { _other: other }))
    }

    /// Waits for a call. `None` once the [`Closer`] is dropped, or if the system refuses.
    pub fn wait(&mut self) -> Option<Line> {
        loop {
            let mut fds = [
                PollFd::new(&self.closed, PollFlags::IN),
                PollFd::new(&self.listener, PollFlags::IN),
            ];
            wait(&mut fds, None).ok()?;
            let [closed, _] = fds;
            if !closed.revents().is_empty() {
                return None;
            }
            match self.listener.accept() {
                Ok((stream, _)) => return Stream::over(stream).ok().map(Line::over),
                // Somebody has called and gone again.
                Err(error)
                    if matches!(
                        error.kind(),
                        ErrorKind::WouldBlock
                            | ErrorKind::Interrupted
                            | ErrorKind::ConnectionAborted
                    ) => {}
                Err(_) => return None,
            }
        }
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Hears when a [`Door`] is opened.
#[derive(Debug)]
pub struct Opening {
    _notice: Notice,
    opened: Receiver<()>,
}

impl Opening {
    /// Listens for the door of this name.
    pub fn watch(name: &str) -> io::Result<Self> {
        let (tell, opened) = sync_channel(1);
        let notice = Notice::of(&opening(name), move || {
            let _ = tell.try_send(());
        })?;
        Ok(Self {
            _notice: notice,
            opened,
        })
    }

    /// Forgets a door that was opened before.
    pub fn forget(&mut self) {
        while self.opened.try_recv().is_ok() {}
    }

    /// Waits until one is opened, or was since [`Opening::forget`], for at most this long.
    pub fn wait(&mut self, within: Duration) {
        let _ = self.opened.recv_timeout(within);
    }
}
