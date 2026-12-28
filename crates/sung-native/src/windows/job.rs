//! Ending a program together with those it started.

use std::io;
use std::os::windows::io::{AsRawHandle as _, OwnedHandle};
use std::os::windows::process::CommandExt as _;
use std::process::{Child, Command};

use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject,
};
use windows::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_SUSPENDED, OpenThread, ResumeThread, THREAD_SUSPEND_RESUME,
};

use super::handle::{own, raw};
use super::list::{self, size};

/// A program and all it starts. They end when this is dropped, also when Sung itself is ended,
/// because Windows then closes what it had open.
#[derive(Debug)]
pub struct Job(OwnedHandle);

impl Job {
    /// Starts a program in a job of its own. It opens no black window, even if it is one that writes
    /// on a terminal.
    /// <https://learn.microsoft.com/windows/win32/procthread/process-creation-flags>
    pub fn start(command: &mut Command) -> io::Result<(Child, Self)> {
        let job = Self::new()?;
        // It runs only once it is in the job. Otherwise what it starts at once could be outside.
        let flags = CREATE_NO_WINDOW | CREATE_SUSPENDED;
        let mut child = command.creation_flags(flags.0).spawn()?;
        match job.take(&child) {
            Ok(()) => Ok((child, job)),
            Err(error) => {
                // It would wait for ever.
                let _ = child.kill();
                let _ = child.wait();
                Err(error)
            }
        }
    }

    /// Puts a program into the job and lets it run.
    fn take(&self, child: &Child) -> io::Result<()> {
        #[expect(unsafe_code, reason = "a call of the system without pointers")]
        // SAFETY: both handles are open, the child's as long as `child` is there.
        unsafe { AssignProcessToJobObject(raw(&self.0), HANDLE(child.as_raw_handle())) }?;
        // The first one, which is the only one a program begins with.
        for thread in list::threads(child.id())? {
            #[expect(unsafe_code, reason = "a call of the system without pointers")]
            // SAFETY: it has no conditions.
            let thread = own(unsafe { OpenThread(THREAD_SUSPEND_RESUME, false, thread) }?);
            #[expect(unsafe_code, reason = "a call of the system without pointers")]
            // SAFETY: the handle is open.
            if unsafe { ResumeThread(raw(&thread)) } == u32::MAX {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(())
    }

    fn new() -> io::Result<Self> {
        #[expect(unsafe_code, reason = "a call of the system without pointers")]
        // SAFETY: neither argument is given, which the function allows.
        let job = Self(own(unsafe { CreateJobObjectW(None, None) }?));
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        #[expect(unsafe_code, reason = "a call of the system")]
        // SAFETY: `limits` is what this kind of information is, comes with its size, and outlives
        // the call.
        unsafe {
            SetInformationJobObject(
                raw(&job.0),
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>(),
            )
        }?;
        Ok(job)
    }

    /// Ends all of them at once. Does nothing if none is left.
    pub fn end(&self) {
        #[expect(unsafe_code, reason = "a call of the system without pointers")]
        // SAFETY: the handle is open as long as `self` is there.
        let _ = unsafe { TerminateJobObject(raw(&self.0), 1) };
    }
}
