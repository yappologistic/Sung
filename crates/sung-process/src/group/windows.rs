//! They share a job.

use std::process::{Child, Command};

use sung_native::job::Job;

pub(crate) struct Group {
    child: Child,
    job: Job,
}

impl Group {
    pub(crate) fn start(command: &mut Command) -> std::io::Result<Self> {
        let (child, job) = Job::start(command)?;
        Ok(Self { child, job })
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
