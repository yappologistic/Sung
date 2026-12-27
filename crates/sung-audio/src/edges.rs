//! How a song begins and how it ends, for joining two of them by ear.
//!
//! `ffmpeg` decodes the first and the last [`LOOK`] seconds at a low rate, which is a fifth of a
//! second of work, and the level of each twentieth of a second is all that is looked at. A song is
//! as loud there as a listener would say: where it becomes as loud as it is going to be, where it
//! begins to fade, and where nothing is left of it.

use std::fmt;
use std::io;
use std::path::Path;
use std::thread::JoinHandle;
use std::time::Duration;

use sung_process::{Program, Stop};

use crate::Error;

/// How much of each end is looked at, in seconds. The mixer keeps 12 seconds of an ending.
const LOOK: u32 = 20;
/// The rate for it. A level needs no more, and the bass is all there.
const RATE: usize = 8_000;
/// Samples of one level: a twentieth of a second.
const PIECE: usize = RATE / 20;
/// The time of one level.
const TIME: Duration = Duration::from_millis(50);
/// A song this far under its own level, in decibels, is no longer as loud as it is.
const LESS: f32 = 8.0;
/// This far under it, it is over; so it is under [`NOTHING`], whatever its own level.
const GONE: f32 = 40.0;
const NOTHING: f32 = -60.0;
const STACK: usize = 128 * 1024;

/// How a song begins and ends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Edges {
    /// The silence before its first sound.
    pub before: Duration,
    /// How long from there until it is as loud as it is.
    pub rises: Duration,
    /// How long it takes from its last loud moment to its last sound.
    pub fades: Duration,
    /// The silence after that.
    pub after: Duration,
}

impl Edges {
    /// Reads them off the levels of the first and the last part of a song, in decibels.
    fn of(first: &[f32], last: &[f32]) -> Self {
        // As loud as the loudest quarter of it. A single drum is no measure, and neither is the
        // mean with a fade in it.
        let level = |levels: &[f32]| {
            let mut sorted = levels.to_vec();
            sorted.sort_by(f32::total_cmp);
            sorted.get(sorted.len() * 3 / 4).copied()
        };
        let own = level(first).into_iter().chain(level(last));
        let own = own.fold(NOTHING, f32::max);
        let sounds = |level: &&f32| **level > (own - GONE).max(NOTHING);
        let is_loud = |level: &&f32| **level > (own - LESS).max(NOTHING);
        let time = |pieces: usize| TIME * u32::try_from(pieces).unwrap_or(u32::MAX);
        let ahead = |levels: &mut dyn Iterator<Item = &f32>| {
            let levels: Vec<&f32> = levels.collect();
            let silent = levels.iter().position(sounds)?;
            // One that never gets there is quiet as long as it was looked at.
            let loud = levels.iter().position(is_loud).unwrap_or(levels.len());
            Some((time(silent), time(loud.saturating_sub(silent))))
        };
        // Nothing but silence says nothing.
        let (before, rises) = ahead(&mut first.iter()).unwrap_or_default();
        let (after, fades) = ahead(&mut last.iter().rev()).unwrap_or_default();
        Self {
            before,
            rises,
            fades,
            after,
        }
    }
}

/// The levels of a part of a song, in decibels of full scale.
fn levels(bytes: &[u8]) -> Vec<f32> {
    let samples: Vec<f32> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|sample| f32::from_le_bytes(*sample))
        .collect();
    let pieces = samples.as_chunks::<PIECE>().0;
    pieces
        .iter()
        .map(|piece| {
            let sum: f32 = piece.iter().map(|x| x * x).sum();
            #[expect(clippy::cast_precision_loss, reason = "a few hundred")]
            let power = sum / PIECE as f32;
            10.0 * power.max(1e-12).log10()
        })
        .collect()
}

/// The two ends of one song being looked at. Dropping it gives up.
pub struct Look {
    stop: Stop,
    thread: Option<JoinHandle<()>>,
}

impl fmt::Debug for Look {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Look").finish_non_exhaustive()
    }
}

impl Look {
    /// Looks at a file on this computer. `done` gets the answer on a thread of this crate, unless
    /// this was dropped before.
    pub fn start(
        path: &Path,
        done: impl FnOnce(Result<Edges, Error>) + Send + 'static,
    ) -> io::Result<Self> {
        let [first, last] = [false, true].map(|end| part(path, end));
        let stop = Stop::new();
        let told = stop.clone();
        let thread = std::thread::Builder::new()
            .name("edges".into())
            .stack_size(STACK)
            .spawn(move || {
                let answer = decode(first, &told)
                    .and_then(|first| Ok(Edges::of(&first, &decode(last, &told)?)));
                if !told.is_stopped() {
                    done(answer);
                }
            })?;
        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for Look {
    fn drop(&mut self) {
        self.stop.stop();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Decodes the first seconds, or the last.
fn part(path: &Path, end: bool) -> Program {
    let mut name = std::ffi::OsString::from("file:");
    name.push(path);
    let program = Program::new("ffmpeg")
        .args(["-nostdin", "-hide_banner", "-nostats", "-v", "error"])
        .args(["-protocol_whitelist", "file,pipe"]);
    let program = if end {
        program.args(["-sseof".to_owned(), format!("-{LOOK}")])
    } else {
        program.args(["-t".to_owned(), LOOK.to_string()])
    };
    program
        .args(["-i"])
        .arg(name)
        .args(["-map", "0:a:0", "-threads", "1", "-ac", "1", "-ar"])
        .arg(RATE.to_string())
        .args(["-f", "f32le", "-"])
}

fn decode(program: Program, stop: &Stop) -> Result<Vec<f32>, Error> {
    /// A little more than there can be.
    const MOST: usize = (LOOK as usize + 2) * RATE * 4;
    let done = program.finish(MOST, stop)?;
    if done.well {
        return Ok(levels(&done.output));
    }
    let line = done.words.lines().last().unwrap_or("it was not decoded");
    Err(Error::Decode(line.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const QUIET: f32 = -90.0;

    fn seconds(edges: Edges) -> [f32; 4] {
        [edges.before, edges.rises, edges.fades, edges.after].map(|time| time.as_secs_f32())
    }

    /// 20 seconds at -12 dB, changed.
    fn song(change: impl Fn(f32, f32) -> f32) -> Vec<f32> {
        let at = |i: u16| f32::from(i) / 20.0;
        (0..400).map(|i| change(at(i), -12.0)).collect()
    }

    #[test]
    fn the_ends_are_where_a_listener_puts_them() {
        let steady = song(|_, level| level);
        assert_eq!(Edges::of(&steady, &steady), Edges::default());
        // A second of nothing, then four in which it comes up from -44 dB.
        let slow = song(|at, level| match at {
            0.0..1.0 => QUIET,
            1.0..5.0 => level - 32.0 * (5.0 - at) / 4.0,
            _ => level,
        });
        let [before, rises, fades, after] = seconds(Edges::of(&slow, &steady));
        assert!((before - 1.0).abs() < 0.1 && (rises - 3.0).abs() < 0.2);
        assert!(fades < 0.1 && after < 0.1);
        // It fades by 5 dB a second from its 8th second on: down by 40 after 8 seconds.
        let fading = song(|at, level| level - 5.0 * (at - 8.0).max(0.0));
        let [_, _, fades, after] = seconds(Edges::of(&steady, &fading));
        assert!((fades - 6.4).abs() < 0.2, "{fades}");
        assert!((after - 4.0).abs() < 0.2, "{after}");
    }

    #[test]
    fn silence_and_nothing_at_all_say_nothing() {
        let silence = song(|_, _| QUIET);
        for (first, last) in [(&silence[..], &silence[..]), (&[], &[])] {
            assert_eq!(Edges::of(first, last), Edges::default());
        }
    }

    /// Whatever the levels are, the parts are within what was looked at.
    #[test]
    fn no_song_ends_before_it_was_looked_at() {
        let mut state = 7_u32;
        let mut any = |to: u16| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            u16::try_from(state >> 16).unwrap() % to
        };
        for _ in 0..500 {
            let mut levels = |count: u32| -> Vec<f32> {
                (0..count).map(|_| f32::from(any(1_000)) / -10.0).collect()
            };
            let (first, last) = (levels(400), levels(120));
            let edges = Edges::of(&first, &last);
            assert!(edges.before + edges.rises <= 400 * TIME);
            assert!(edges.after + edges.fades <= 120 * TIME);
        }
    }
}
