//! `PipeWire`, or ALSA where that is not running, both through cpal.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use cpal::traits::{DeviceTrait as _, HostTrait as _, StreamTrait as _};
use cpal::{BufferSize, ErrorKind, StreamConfig};

use super::{Device, Lost, Stream};
use crate::{Error, RATE, Render};

/// How many frames the device asks for at a time: 43 ms. The process wakes 23 times a second
/// while playing, and a pause is heard within a moment.
const BUFFER: u32 = 2048;

/// [`CHANNELS`](crate::CHANNELS) in the type the device wants.
const STEREO: cpal::ChannelCount = 2;

fn failed(error: &cpal::Error) -> Error {
    Error::Output(error.to_string())
}

pub(super) fn devices() -> Vec<Device> {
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

pub(super) fn open(device: Option<&str>, render: &Render, lost: Lost) -> Result<Open, Error> {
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
    Ok(Open(stream))
}

pub(super) struct Open(cpal::Stream);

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
