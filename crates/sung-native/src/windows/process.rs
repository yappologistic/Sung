//! Another program of this computer.

use std::io;
use std::os::windows::io::OwnedHandle;
use std::time::Duration;

use windows::Win32::Foundation::WAIT_OBJECT_0;
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};

use super::handle::{own, raw};

/// One that runs, or did when this was made: no other takes its place.
#[derive(Debug)]
pub struct Process(OwnedHandle);

impl Process {
    pub(crate) fn open(number: u32) -> io::Result<Self> {
        #[expect(unsafe_code, reason = "a call of the system without pointers")]
        // SAFETY: the call has no conditions.
        let process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, number) }?;
        Ok(Self(own(process)))
    }

    /// Waits at most this long until it has ended. Returns whether it has. Its files can be written
    /// then.
    pub fn ends(&self, within: Duration) -> bool {
        // The longest that is no "for ever".
        let within = u32::try_from(within.as_millis()).unwrap_or(u32::MAX - 1);
        #[expect(unsafe_code, reason = "a call of the system without pointers")]
        // SAFETY: the handle is open.
        let ended = unsafe { WaitForSingleObject(raw(&self.0), within) };
        ended == WAIT_OBJECT_0
    }
}
