//! Hearing from the system about its outputs.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(not(target_os = "linux"))]
mod others;
#[cfg(any(not(target_os = "linux"), test))]
mod sight;

use std::fmt;
use std::sync::Arc;

#[cfg(target_os = "linux")]
use self::linux as system;
#[cfg(not(target_os = "linux"))]
use self::others as system;

/// What happened to the outputs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// One came or went.
    Outputs,
    /// One cannot be heard any more where it was: it went, or headphones were pulled out of it.
    Pulled {
        /// Its [`Device::id`](crate::Device::id).
        id: Arc<str>,
        /// Whether it was the system's choice.
        system: bool,
    },
    /// Sound goes somewhere else.
    Route(Route),
}

/// Where sound goes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Route {
    /// The [`Device::id`](crate::Device::id) of the output the system chose.
    pub system: Option<Arc<str>>,
    /// Those of the outputs that are heard in headphones now, as far as they say so.
    pub ears: Vec<Arc<str>>,
}

/// Watches until it is dropped.
pub struct Watch {
    stop: Option<Box<dyn FnOnce() + Send>>,
}

impl fmt::Debug for Watch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Watch").finish_non_exhaustive()
    }
}

impl Watch {
    /// A watch that `stop` ends. It runs when this is dropped.
    pub fn new(stop: impl FnOnce() + Send + 'static) -> Self {
        Self {
            stop: Some(Box::new(stop)),
        }
    }

    /// Calls `changed`, on any thread, when something happened to an output. `None` where nothing
    /// tells.
    pub(crate) fn system(changed: impl Fn(Change) + Send + 'static) -> Option<Self> {
        system::start(changed)
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            stop();
        }
    }
}
