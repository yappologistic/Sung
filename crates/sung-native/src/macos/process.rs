//! Another program of this computer.

use std::io;
use std::os::fd::OwnedFd;
use std::ptr::null_mut;
use std::time::Duration;

use rustix::event::kqueue::{Event, EventFilter, EventFlags, ProcessEvents, kevent, kqueue};
use rustix::io::Errno;
use rustix::process::Pid;

/// One that runs, or did when this was made: no other takes its place.
#[derive(Debug)]
pub struct Process {
    /// Hears of its end.
    /// <https://developer.apple.com/library/archive/documentation/System/Conceptual/ManPages_iPhoneOS/man2/kqueue.2.html>
    queue: OwnedFd,
    /// It ended before it could be watched.
    has_ended: bool,
}

impl Process {
    pub(crate) fn open(number: i32) -> io::Result<Self> {
        let pid = Pid::from_raw(number).ok_or(io::ErrorKind::NotFound)?;
        let queue = kqueue()?;
        let filter = EventFilter::Proc {
            pid,
            flags: ProcessEvents::EXIT,
        };
        let end = Event::new(filter, EventFlags::ADD | EventFlags::ONESHOT, null_mut());
        let mut none: [Event; 0] = [];
        #[expect(unsafe_code, reason = "a call of the system")]
        // SAFETY: what is watched is a process and no descriptor that could be closed.
        let begun = unsafe { kevent(&queue, &[end], &mut none, None) };
        let has_ended = match begun {
            Ok(_) => false,
            Err(Errno::SRCH) => true,
            Err(error) => return Err(error.into()),
        };
        Ok(Self { queue, has_ended })
    }

    /// Waits at most this long until it has ended. Returns whether it has.
    pub fn ends(&self, within: Duration) -> bool {
        if self.has_ended {
            return true;
        }
        let mut heard = Vec::with_capacity(1);
        let into = rustix::buffer::spare_capacity(&mut heard);
        #[expect(unsafe_code, reason = "a call of the system")]
        // SAFETY: nothing new is watched.
        let ended = unsafe { kevent(&self.queue, &[], into, Some(within)) };
        ended == Ok(1)
    }
}
