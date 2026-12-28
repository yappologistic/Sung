//! Hearing from the system that something about its outputs changed.

#[expect(
    unsafe_code,
    clippy::ref_as_ptr,
    clippy::inline_always,
    reason = "the macro for interfaces writes it"
)]
mod client;

use std::io;
use std::sync::Arc;

use windows::Win32::Media::Audio::{IMMDeviceEnumerator, IMMNotificationClient};
use windows::core::Result;

use self::client::Client;
use super::{Com, all, endpoints};
use crate::sound::Output;

/// Says when something about the outputs changed, until it is dropped.
pub struct News {
    // In this order: whoever listens goes first, and COM last.
    _listener: Listener,
    endpoints: IMMDeviceEnumerator,
    _com: Com,
}

impl std::fmt::Debug for News {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("News").finish_non_exhaustive()
    }
}

impl News {
    /// Calls `heard` each time, on a thread of the system that it must not hold up.
    pub fn new(heard: impl Fn() + Send + Sync + 'static) -> io::Result<Self> {
        let com = Com::enter()?;
        let endpoints = endpoints(&com)?;
        Ok(Self {
            _listener: Listener::new(&endpoints, Arc::new(move |_| heard()))?,
            endpoints,
            _com: com,
        })
    }

    /// The outputs there are now.
    pub fn outputs(&mut self) -> io::Result<Vec<Output>> {
        Ok(all(&self.endpoints)?)
    }
}

/// What a listener is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Heard {
    /// The system chose another output for music, or has none left.
    Choice,
    Other,
}

type Hear = Arc<dyn Fn(Heard) + Send + Sync>;

/// Calls a function until it is dropped.
pub(super) struct Listener {
    endpoints: IMMDeviceEnumerator,
    client: IMMNotificationClient,
}

impl Listener {
    pub(super) fn new(endpoints: &IMMDeviceEnumerator, hear: Hear) -> Result<Self> {
        let client = IMMNotificationClient::from(Client(hear));
        #[expect(unsafe_code, reason = "a call of the system")]
        // SAFETY: the client is kept until it was taken back, in `drop`.
        unsafe { endpoints.RegisterEndpointNotificationCallback(&client) }?;
        Ok(Self {
            endpoints: endpoints.clone(),
            client,
        })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        #[expect(unsafe_code, reason = "a call of the system")]
        // SAFETY: it was registered with the same one. This waits for a call that is under way, and
        // no such call drops a listener.
        let _ = unsafe {
            self.endpoints
                .UnregisterEndpointNotificationCallback(&self.client)
        };
    }
}
