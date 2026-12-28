//! Another program of this computer.

use std::io;
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
use std::time::Duration;

use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};

/// One that runs, or did when this was made: no other takes its place.
#[derive(Debug)]
pub struct Process(OwnedHandle);

impl Process {
    pub(crate) fn open(number: u32) -> io::Result<Self> {
        #[expect(
            unsafe_code,
            reason = "a call of the system, whose handle gets an owner"
        )]
        // SAFETY: the call has no conditions, and the handle was just made for this.
        let process = unsafe {
            let handle = OpenProcess(PROCESS_SYNCHRONIZE, false, number)?;
            OwnedHandle::from_raw_handle(handle.0)
        };
        Ok(Self(process))
    }

    /// Waits at most this long until it has ended. Returns whether it has. Its files can be written
    /// then.
    pub fn ends(&self, within: Duration) -> bool {
        // The longest that is no "for ever".
        let within = u32::try_from(within.as_millis()).unwrap_or(u32::MAX - 1);
        #[expect(unsafe_code, reason = "a call of the system without pointers")]
        // SAFETY: the handle is open.
        let ended = unsafe { WaitForSingleObject(HANDLE(self.0.as_raw_handle()), within) };
        ended == WAIT_OBJECT_0
    }
}
