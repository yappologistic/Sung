//! Ending a program together with those it started.

use std::io;
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
use std::process::Child;

use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject,
};

/// A program and all it starts. They end when this is dropped, also when Sung itself is ended,
/// because Windows then closes what it had open.
#[derive(Debug)]
pub struct Job(OwnedHandle);

impl Job {
    /// Puts a program that has just begun into a job of its own. What it started before that is
    /// not in it, so this comes right after the start.
    pub fn around(child: &Child) -> io::Result<Self> {
        #[expect(unsafe_code, reason = "a call of the system without pointers")]
        // SAFETY: neither argument is given, which the function allows.
        let job = unsafe { CreateJobObjectW(None, None) }?;
        #[expect(unsafe_code, reason = "the handle gets an owner")]
        // SAFETY: the handle was just made and nobody else has it.
        let job = Self(unsafe { OwnedHandle::from_raw_handle(job.0) });
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let size = u32::try_from(size_of_val(&limits)).map_err(io::Error::other)?;
        #[expect(unsafe_code, reason = "a call of the system")]
        // SAFETY: `limits` is what this kind of information is, `size` is its size, and both
        // outlive the call.
        unsafe {
            SetInformationJobObject(
                job.handle(),
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size,
            )
        }?;
        #[expect(unsafe_code, reason = "a call of the system without pointers")]
        // SAFETY: both handles are open, the child's as long as `child` is there.
        unsafe { AssignProcessToJobObject(job.handle(), HANDLE(child.as_raw_handle())) }?;
        Ok(job)
    }

    /// Ends all of them at once. Does nothing if none is left.
    pub fn end(&self) {
        #[expect(unsafe_code, reason = "a call of the system without pointers")]
        // SAFETY: the handle is open as long as `self` is there.
        let _ = unsafe { TerminateJobObject(self.handle(), 1) };
    }

    fn handle(&self) -> HANDLE {
        HANDLE(self.0.as_raw_handle())
    }
}
