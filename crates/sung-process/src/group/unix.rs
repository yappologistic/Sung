//! They share a process group.

use std::os::unix::process::CommandExt as _;
use std::process::{Child, Command};

use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, kill_process_group, waitid};

pub(crate) struct Group {
    child: Child,
    /// Whether it ended well. Set once the system has forgotten it, after which its number may
    /// belong to somebody else.
    ended: Option<bool>,
}

impl Group {
    /// Starts it in a group of its own: what it starts can be ended with it, and Ctrl+C in a
    /// terminal goes to Sung, which ends its programs itself.
    pub(crate) fn start(command: &mut Command) -> std::io::Result<Self> {
        let child = command.process_group(0).spawn()?;
        Ok(Self { child, ended: None })
    }

    pub(crate) fn child(&mut self) -> &mut Child {
        &mut self.child
    }

    pub(crate) fn kill(&self) {
        if self.ended.is_none() {
            // Fails only when none of them is left.
            let _ = kill_process_group(Pid::from_child(&self.child), Signal::KILL);
        }
    }

    /// Whether the program ended, and well. If so the ones it left behind are ended too.
    pub(crate) fn look(&mut self) -> Option<bool> {
        self.look_with(WaitIdOptions::NOHANG)
    }

    /// The same once it has ended.
    pub(crate) fn wait(&mut self) {
        self.look_with(WaitIdOptions::empty());
    }

    fn look_with(&mut self, options: WaitIdOptions) -> Option<bool> {
        if self.ended.is_none() {
            // Left in place while its number is needed to reach the others.
            let left = options | WaitIdOptions::EXITED | WaitIdOptions::NOWAIT;
            let status = waitid(WaitId::Pid(Pid::from_child(&self.child)), left);
            // macOS also names one that only stands still.
            let runs = status.is_ok_and(|status| {
                status.is_none_or(|it| !it.exited() && !it.killed() && !it.dumped())
            });
            if runs && options.contains(WaitIdOptions::NOHANG) {
                return None;
            }
            self.kill();
            self.ended = Some(self.child.wait().is_ok_and(|status| status.success()));
        }
        self.ended
    }
}
