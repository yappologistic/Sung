//! They share a job.

use std::os::windows::process::CommandExt as _;
use std::process::{Child, Command};

use sung_native::job::Job;

/// No black window opens for a program that writes on a terminal.
/// <https://learn.microsoft.com/windows/win32/procthread/process-creation-flags>
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub(crate) struct Group {
    child: Child,
    job: Job,
}

impl Group {
    pub(crate) fn start(command: &mut Command) -> std::io::Result<Self> {
        let mut child = command.creation_flags(CREATE_NO_WINDOW).spawn()?;
        match Job::around(&child) {
            Ok(job) => Ok(Self { child, job }),
            Err(error) => {
                // It would outlive whoever started it.
                let _ = child.kill();
                let _ = child.wait();
                Err(error)
            }
        }
    }

    pub(crate) fn child(&mut self) -> &mut Child {
        &mut self.child
    }

    pub(crate) fn kill(&self) {
        self.job.end();
    }

    /// Whether the program ended, and well. If so the ones it left behind are ended too.
    pub(crate) fn look(&mut self) -> Option<bool> {
        let ended = match self.child.try_wait() {
            Ok(None) => return None,
            Ok(Some(status)) => status.success(),
            Err(_) => false,
        };
        self.job.end();
        Some(ended)
    }

    /// Waits until it has ended.
    pub(crate) fn wait(&mut self) {
        let _ = self.child.wait();
        self.job.end();
    }
}
