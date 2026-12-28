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
    Ok(Open(stream.map_err(|error| failed(&error))?))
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
