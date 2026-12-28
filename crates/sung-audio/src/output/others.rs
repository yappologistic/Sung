//! Windows and macOS, whose outputs differ only below [`sound`].

use std::io;

use sung_native::sound;

use super::{Device, Lost, Stream};
use crate::{Error, RATE, Render};

pub(super) fn devices() -> Vec<Device> {
    let outputs = sound::outputs().unwrap_or_default();
    let device = |output: sound::Output| Device {
        id: output.id,
        name: output.name,
    };
    outputs.into_iter().map(device).collect()
}

pub(super) fn open(device: Option<&str>, render: &Render, lost: Lost) -> Result<Open, Error> {
    let render = render.clone();
    let fill = move |out: &mut [f32], delay| render.fill(out, delay);
    let stream = sound::Stream::open(device, RATE, fill, lost);
    Ok(Open(stream.map_err(|error| refused(device, &error))?))
}

/// Why there is none. The system only has a number for what is most often the reason.
fn refused(device: Option<&str>, error: &io::Error) -> Error {
    let there = devices();
    match device {
        _ if there.is_empty() => Error::Output("there is no device".to_owned()),
        Some(id) if there.iter().all(|device| *device.id != *id) => {
            Error::Output("the chosen device is not there".to_owned())
        }
        _ => failed(error),
    }
}

fn failed(error: &io::Error) -> Error {
    Error::Output(error.to_string())
}

#[derive(Debug)]
pub(super) struct Open(sound::Stream);

impl Stream for Open {
    fn play(&self) -> Result<(), Error> {
        self.0.play().map_err(|error| failed(&error))
    }

    fn pause(&self) -> Result<(), Error> {
        self.0.pause();
        Ok(())
    }
}
