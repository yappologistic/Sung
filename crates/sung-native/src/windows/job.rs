//! Ending a program together with those it started.

use std::io;
use std::os::windows::io::{AsRawHandle as _, OwnedHandle};
use std::os::windows::process::CommandExt as _;
use std::process::{Child, Command};
use std::sync::LazyLock;

use parking_lot::Mutex;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject,
};
use windows::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_SUSPENDED, GetCurrentProcess, OpenThread, ResumeThread,
    THREAD_SUSPEND_RESUME,
};

use super::handle::{own, raw};
use super::list::{self, size};

/// One with Sung itself in it, which so ends when Sung does. What Sung starts is let out of it: a
/// browser is to stay. Without this job a program that Sung had just started when it was killed
/// would stand still for ever, because nobody was left to put it into its own.
static OURS: LazyLock<Option<Mutex<Job>>> = LazyLock::new(|| {
    let job = Job::new(LETS_OUT).ok()?;
    #[expect(unsafe_code, reason = "calls of the system without pointers")]
    // SAFETY: the handle is open, and the other always stands for this process.
    unsafe { AssignProcessToJobObject(raw(&job.0), GetCurrentProcess()) }.ok()?;
    Some(Mutex::new(job))
});

const KEEPS: JOB_OBJECT_LIMIT = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
/// The same, but what one in the job starts is not in it.
const LETS_OUT: JOB_OBJECT_LIMIT =
    JOB_OBJECT_LIMIT(KEEPS.0 | JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK.0);

/// A program and all it starts. They end when this is dropped, also when Sung itself is ended,
/// because Windows then closes what it had open.
#[derive(Debug)]
pub struct Job(OwnedHandle);

impl Job {
    /// Starts a program in a job of its own. It opens no black window, even if it is one that writes
    /// on a terminal.
    /// <https://learn.microsoft.com/windows/win32/procthread/process-creation-flags>
    pub fn start(command: &mut Command) -> io::Result<(Child, Self)> {
        let job = Self::new(KEEPS)?;
        // It runs only once it is in the job. Otherwise what it starts at once could be outside.
        let flags = CREATE_NO_WINDOW | CREATE_SUSPENDED;
        command.creation_flags(flags.0);
        let mut child = kept(|| command.spawn())?;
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
        let threads = list::threads(child.id())?;
        if threads.is_empty() {
            return Err(io::Error::other("it has no thread"));
        }
        for thread in threads {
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

    fn new(limit: JOB_OBJECT_LIMIT) -> io::Result<Self> {
        #[expect(unsafe_code, reason = "a call of the system without pointers")]
        // SAFETY: neither argument is given, which the function allows.
        let job = Self(own(unsafe { CreateJobObjectW(None, None) }?));
        job.limit(limit)?;
        Ok(job)
    }

    fn limit(&self, limit: JOB_OBJECT_LIMIT) -> io::Result<()> {
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = limit;
        #[expect(unsafe_code, reason = "a call of the system")]
        // SAFETY: `limits` is what this kind of information is, comes with its size, and outlives
        // the call.
        unsafe {
            SetInformationJobObject(
                raw(&self.0),
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>(),
            )
        }?;
        Ok(())
    }

    /// Ends all of them at once. Does nothing if none is left.
    pub fn end(&self) {
        #[expect(unsafe_code, reason = "a call of the system without pointers")]
        // SAFETY: the handle is open as long as `self` is there.
        let _ = unsafe { TerminateJobObject(raw(&self.0), 1) };
    }
}

/// Starts a program that is in the job of Sung from its first moment. Anything else that another
/// thread starts in just that moment is, too.
fn kept<T>(start: impl FnOnce() -> T) -> T {
    let Some(ours) = &*OURS else {
        return start();
    };
    let ours = ours.lock();
    // Without them it is as it would be without the job.
    let _ = ours.limit(KEEPS);
    let started = start();
    let _ = ours.limit(LETS_OUT);
    started
}
