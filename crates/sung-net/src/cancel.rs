//! Ending work from another thread.

use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::{Condvar, Mutex};

/// A switch that can be turned on once, from any thread. Clones are the same switch.
#[derive(Clone, Debug, Default)]
pub struct Cancel(Arc<Shared>);

#[derive(Debug, Default)]
struct Shared {
    on: Mutex<bool>,
    changed: Condvar,
}

impl Cancel {
    /// A switch that is off.
    pub fn new() -> Self {
        Self::default()
    }

    /// Turns it on. Turning it on twice is fine.
    pub fn cancel(&self) {
        *self.0.on.lock() = true;
        self.0.changed.notify_all();
    }

    /// Whether it is on.
    pub fn is_cancelled(&self) -> bool {
        *self.0.on.lock()
    }

    /// Waits for `time` or until cancelled, and returns whether it was cancelled.
    pub fn wait(&self, time: Duration) -> bool {
        let until = Instant::now() + time;
        let mut on = self.0.on.lock();
        while !*on {
            if self.0.changed.wait_until(&mut on, until).timed_out() {
                break;
            }
        }
        *on
    }

    /// A guard that cancels when it is dropped, for a job whose owner may replace it.
    pub fn on_drop(&self) -> CancelOnDrop {
        CancelOnDrop(self.clone())
    }
}

/// Cancels its [`Cancel`] when dropped.
#[derive(Debug)]
#[must_use = "dropping this at once cancels the work"]
pub struct CancelOnDrop(Cancel);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.cancel();
    }
}
