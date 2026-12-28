//! From the list of everything that runs, and from the process itself.

use std::io;
use std::os::windows::io::OwnedHandle;

use windows::Win32::Foundation::{ERROR_INVALID_PARAMETER, HLOCAL, LocalFree, WAIT_OBJECT_0};
use windows::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
};
use windows::Win32::System::Threading::{
    GetProcessHandleCount, GetThreadDescription, OpenProcess, OpenThread,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, SuspendThread,
    THREAD_QUERY_LIMITED_INFORMATION, THREAD_SUSPEND_RESUME, WaitForSingleObject,
};
use windows::core::Result;

use crate::windows::handle::{own, raw};
use crate::windows::list::{self, size};

fn open(process: u32) -> Result<OwnedHandle> {
    #[expect(unsafe_code, reason = "a call of the system without pointers")]
    // SAFETY: it has no conditions.
    Ok(own(unsafe {
        OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process)
    }?))
}

/// The names of the threads that run now.
pub fn threads(process: u32) -> io::Result<Vec<String>> {
    let threads = list::threads(process)?.into_iter();
    Ok(threads
        .map(|thread| name(thread).unwrap_or_default())
        .collect())
}

fn name(thread: u32) -> Result<String> {
    #[expect(unsafe_code, reason = "calls of the system")]
    // SAFETY: the text ends with a zero, is read once and is then given back as it has to be.
    unsafe {
        let thread = own(OpenThread(THREAD_QUERY_LIMITED_INFORMATION, false, thread)?);
        let text = GetThreadDescription(raw(&thread))?;
        let name = text.to_string();
        LocalFree(Some(HLOCAL(text.as_ptr().cast())));
        Ok(name?)
    }
}

/// How many files, pipes, threads and other things of the system it has a handle to.
pub fn files(process: u32) -> io::Result<usize> {
    let process = open(process)?;
    let mut count = 0;
    #[expect(unsafe_code, reason = "a call of the system")]
    // SAFETY: the number outlives the call.
    unsafe { GetProcessHandleCount(raw(&process), &raw mut count) }?;
    Ok(count as usize)
}

/// The programs it started that still run, by number and name without the ending.
pub fn children(process: u32) -> io::Result<Vec<(u32, String)>> {
    let mut children = Vec::new();
    for (child, name) in list::children(process)? {
        if !has_ended(child)? {
            children.push((child, name));
        }
    }
    Ok(children)
}

/// Whether it has ended, which it may have and still be on the list for a moment.
fn has_ended(process: u32) -> Result<bool> {
    #[expect(unsafe_code, reason = "a call of the system without pointers")]
    // SAFETY: it has no conditions.
    let process = match unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, process) } {
        Ok(process) => own(process),
        // What the system says of a number that no process has any more.
        Err(error) if error.code() == ERROR_INVALID_PARAMETER.to_hresult() => return Ok(true),
        Err(error) => return Err(error),
    };
    #[expect(unsafe_code, reason = "a call of the system without pointers")]
    // SAFETY: the handle is open.
    let state = unsafe { WaitForSingleObject(raw(&process), 0) };
    Ok(state == WAIT_OBJECT_0)
}

/// Its memory in bytes, as the Task Manager shows it as committed: also what was swapped out, and
/// without what is backed by files.
pub fn memory(process: u32) -> io::Result<u64> {
    let process = open(process)?;
    let mut usage = PROCESS_MEMORY_COUNTERS_EX::default();
    #[expect(unsafe_code, reason = "a call of the system")]
    // SAFETY: it takes the longer form too, and is told by the size that it is that one.
    unsafe {
        let usage = (&raw mut usage).cast::<PROCESS_MEMORY_COUNTERS>();
        GetProcessMemoryInfo(raw(&process), usage, size::<PROCESS_MEMORY_COUNTERS_EX>())
    }?;
    Ok(usage.PrivateUsage as u64)
}

/// Makes it stand still.
pub fn stop(process: u32) -> io::Result<()> {
    for thread in list::threads(process)? {
        #[expect(unsafe_code, reason = "a call of the system without pointers")]
        // SAFETY: it has no conditions.
        let thread = unsafe { OpenThread(THREAD_SUSPEND_RESUME, false, thread) };
        // One that has ended since they were listed stands still anyway.
        let Ok(thread) = thread.map(own) else {
            continue;
        };
        #[expect(unsafe_code, reason = "a call of the system without pointers")]
        // SAFETY: the handle is open. Nobody here waits for a thread of another process.
        if unsafe { SuspendThread(raw(&thread)) } == u32::MAX {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}
