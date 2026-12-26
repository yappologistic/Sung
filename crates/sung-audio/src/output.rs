//! Where the sound goes.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use cpal::traits::{DeviceTrait as _, HostTrait as _, StreamTrait as _};
use cpal::{BufferSize, ErrorKind, StreamConfig};

use crate::watch::{Change, Watch};
use crate::{Error, RATE, Render};

/// How many frames the device asks for at a time: 43 ms. The process wakes 23 times a second
/// while playing, and a pause is heard within a moment.
const BUFFER: u32 = 2048;

/// [`CHANNELS`](crate::CHANNELS) in the type the device wants.
const STEREO: cpal::ChannelCount = 2;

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

/// The computer's own outputs: `PipeWire`, or ALSA where that is not running.
#[derive(Clone, Copy, Debug, Default)]
pub struct Speakers;

fn failed(error: &cpal::Error) -> Error {
    Error::Output(error.to_string())
}

impl Output for Speakers {
    fn devices(&mut self) -> Vec<Device> {
        let Ok(devices) = cpal::default_host().output_devices() else {
            return Vec::new();
        };
        devices
            .filter_map(|device| {
                let id = device.id().ok()?;
                // PipeWire's stand-ins for "whatever the system uses" have fixed names.
                if id.id().starts_with("default") || id.id().ends_with("_default") {
                    return None;
                }
                Some(Device {
                    id: id.to_string().into(),
                    name: device.description().ok()?.name().into(),
                })
            })
            .collect()
    }

    /// ALSA has nothing to say about devices that come and go.
    fn watch(&mut self, changed: Box<dyn Fn(Change) + Send>) -> Option<Watch> {
        Watch::pipewire(changed)
    }

    fn open(
        &mut self,
        device: Option<&str>,
        render: Render,
        lost: Lost,
    ) -> Result<Box<dyn Stream>, Error> {
        let host = cpal::default_host();
        let device = match device {
            Some(id) => id
                .parse()
                .ok()
                .and_then(|id| host.device_by_id(&id))
                .ok_or_else(|| Error::Output("the chosen device is not there".to_owned()))?,
            None => host
                .default_output_device()
                .ok_or_else(|| Error::Output("there is no device".to_owned()))?,
        };
        let lost = Arc::new(parking_lot::Mutex::new(lost));
        let build = |buffer_size| {
            let render = render.clone();
            let lost = Arc::clone(&lost);
            device.build_output_stream(
                StreamConfig {
                    channels: STEREO,
                    sample_rate: RATE,
                    buffer_size,
                },
                move |out: &mut [f32], info: &cpal::OutputCallbackInfo| {
                    let stamp = info.timestamp();
                    let delay = stamp
                        .playback
                        .duration_since(stamp.callback)
                        .min(Duration::from_secs(1));
                    render.fill(out, delay);
                },
                move |error: cpal::Error| {
                    if matches!(
                        error.kind(),
                        ErrorKind::DeviceNotAvailable
                            | ErrorKind::StreamInvalidated
                            | ErrorKind::HostUnavailable
                            | ErrorKind::BackendError
                    ) {
                        lost.lock()();
                    }
                },
                None,
            )
        };
        // Some devices only take the size they like.
        let stream = build(BufferSize::Fixed(BUFFER))
            .or_else(|_| build(BufferSize::Default))
            .map_err(|error| failed(&error))?;
        Ok(Box::new(Open(stream)))
    }
}

struct Open(cpal::Stream);

impl fmt::Debug for Open {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Open").finish_non_exhaustive()
    }
}

impl Stream for Open {
    fn play(&self) -> Result<(), Error> {
        self.0.play().map_err(|error| failed(&error))
    }

    fn pause(&self) -> Result<(), Error> {
        self.0.pause().map_err(|error| failed(&error))
    }
}
