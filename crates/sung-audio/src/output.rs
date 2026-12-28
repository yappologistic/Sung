//! Where the sound goes.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(not(target_os = "linux"))]
mod others;

use std::sync::Arc;

#[cfg(target_os = "linux")]
use self::linux as system;
#[cfg(not(target_os = "linux"))]
use self::others as system;
use crate::watch::{Change, Watch};
use crate::{Error, Render};

/// An output the sound can go to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// What to name in [`Audio::device`](crate::Audio::device). Stays the same across restarts.
    pub id: Arc<str>,
    /// What to show.
    pub name: Arc<str>,
}

/// Called when an open stream has lost its device and will not play any more. Runs on any thread.
pub type Lost = Box<dyn Fn() + Send>;

/// Opens streams. Used on one thread.
pub trait Output: Send {
    /// The outputs there are, without the one that follows the system.
    fn devices(&mut self) -> Vec<Device>;

    /// Calls `changed`, on any thread, when something happened to an output, until the watch is
    /// dropped. `None` where nothing tells.
    fn watch(&mut self, changed: Box<dyn Fn(Change) + Send>) -> Option<Watch>;

    /// Opens a stream that asks `render` for samples while it plays. `None` follows the system's
    /// choice, also when that changes. It does not play yet.
    fn open(
        &mut self,
        device: Option<&str>,
        render: Render,
        lost: Lost,
    ) -> Result<Box<dyn Stream>, Error>;
}

/// An open connection to a device. Dropping it closes it.
pub trait Stream {
    /// Begins to ask for samples, or goes on.
    fn play(&self) -> Result<(), Error>;
    /// Stops asking, so that nothing wakes the process.
    fn pause(&self) -> Result<(), Error>;
}

/// The computer's own outputs. On Linux those of `PipeWire`, or of ALSA where that is not running.
#[derive(Clone, Copy, Debug, Default)]
pub struct Speakers;

impl Output for Speakers {
    fn devices(&mut self) -> Vec<Device> {
        system::devices()
    }

    fn watch(&mut self, changed: Box<dyn Fn(Change) + Send>) -> Option<Watch> {
        Watch::system(changed)
    }

    fn open(
        &mut self,
        device: Option<&str>,
        render: Render,
        lost: Lost,
    ) -> Result<Box<dyn Stream>, Error> {
        Ok(Box::new(system::open(device, &render, lost)?))
    }
}
