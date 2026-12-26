//! The first moments of a song, decoded before anybody asks for it.
//!
//! A decoder needs some 50 ms from its start to its first sample, longer on a busy machine, and it
//! is a process of 40 MB, so none is kept waiting for a song that may be next. What it makes first
//! is kept instead: [`HELD`] of samples, 0.8 MB. A song that has them sounds at once, and its
//! decoder catches up meanwhile.
//!
//! The decoder that follows starts at the same place and leaves out as many samples as were held.
//! Both are the same program with the same words on the same file, one thread each, and so make the
//! same samples: the seam is exact. That is only so for a file that is whole, hence the path.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use sung_process::{Program, Stop};

use crate::{CHANNELS, Error, Input, Pace, RATE, Song, decoder};

/// How much is held: ten times what a decoder needs to be there, and more than the mixer waits for
/// after it ran dry.
const HELD: usize = 2 * RATE as usize * CHANNELS;
const STACK: usize = 256 * 1024;

/// The decoded start of a file. Clones are the same.
#[derive(Clone)]
pub struct Beginning(Arc<Held>);

struct Held {
    path: PathBuf,
    start: Duration,
    pace: Pace,
    samples: Box<[f32]>,
}

impl fmt::Debug for Beginning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Beginning")
            .field("start", &self.0.start)
            .field("samples", &self.0.samples.len())
            .finish_non_exhaustive()
    }
}

impl Beginning {
    /// The samples, if they are those a song begins with.
    pub(crate) fn of(&self, song: &Song) -> Option<&[f32]> {
        let path = match &song.input {
            Input::File(path) => Some(path.clone()),
            Input::Feed(feed) => feed.whole(),
        };
        let held = &self.0;
        let fits =
            path.as_ref() == Some(&held.path) && held.start == song.start && held.pace == song.pace;
        fits.then_some(&held.samples)
    }
}

/// A beginning that is being decoded. Dropping it gives up.
pub struct Opening {
    stop: Stop,
    thread: Option<JoinHandle<()>>,
}

impl fmt::Debug for Opening {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Opening").finish_non_exhaustive()
    }
}

impl Opening {
    /// Decodes the first moments of the file at `path` from `start` on, which has to be whole.
    /// `done` gets them on a thread of this crate, unless this was dropped before.
    pub fn start(
        path: &Path,
        start: Duration,
        pace: Pace,
        done: impl FnOnce(Result<Beginning, Error>) + Send + 'static,
    ) -> io::Result<Self> {
        let path = path.to_owned();
        let stop = Stop::new();
        let told = stop.clone();
        let thread = std::thread::Builder::new()
            .name("beginning".into())
            .stack_size(STACK)
            .spawn(move || {
                let program = decoder::program(Some(&path), start, pace);
                let held = decode(program, &told).map(|samples| {
                    Beginning(Arc::new(Held {
                        path,
                        start,
                        pace,
                        samples,
                    }))
                });
                if !told.is_stopped() {
                    done(held);
                }
            })?;
        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for Opening {
    fn drop(&mut self) {
        self.stop.stop();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Runs a decoder until there is enough. A file that ends before that is held whole.
fn decode(program: Program, stop: &Stop) -> Result<Box<[f32]>, Error> {
    let most = HELD * size_of::<f32>();
    let made = program.finish(most, stop)?;
    if !made.well && made.output.len() <= most {
        let line = made.words.lines().last().unwrap_or("the decoder stopped");
        return Err(Error::Decode(line.to_owned()));
    }
    let samples = made.output.as_chunks::<4>().0.iter().take(HELD);
    Ok(samples.map(|sample| f32::from_le_bytes(*sample)).collect())
}
