//! How strong each part of the sound is, for a picture of it.
//!
//! The mixer writes what it plays into a ring of the last moments, but only while somebody looks.
//! Whoever looks finds the piece that is heard at that moment, which was written a little earlier
//! by the delay of the output, and takes it apart. So nothing of this runs in the output's
//! callback but two stores for each frame, and nothing at all while nobody looks.
//!
//! The levels are those of the app before this one: 36 bands evenly in pitch from 40 Hz to
//! 16 kHz, each by its strongest tone, from -60 dB at the bottom to -6 dB at the top. Recorded
//! music loses 3 dB with each octave, which is given back around 1 kHz, or the upper bands would
//! never move.

use std::array;
use std::f32::consts::TAU;
use std::fmt;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use parking_lot::Mutex;

use crate::{CHANNELS, RATE, frames, time};

/// How many bands there are.
pub const BANDS: usize = 36;

/// Frames that are looked at together, a power of two. 43 ms: long enough to tell the lowest
/// bands from each other, short enough for a drum.
const SIZE: usize = 2048;
/// Frames that are kept, a power of two: 0.68 s, so that an output with a delay of half a second,
/// as over Bluetooth, is still seen as it is heard.
const KEPT: usize = 32_768;
/// So long after somebody looked the last time the mixer goes on writing.
const LINGER: Duration = Duration::from_millis(500);
/// How fast a band rises and falls: the time for two thirds of the way.
const RISE: f32 = 0.015;
const FALL: f32 = 0.12;
/// Less than this cannot be seen, and ends the fall.
const NOTHING: f32 = 0.002;

const LOWEST: f32 = 40.0;
const HIGHEST: f32 = 16_000.0;

/// What the mixer and the one who looks share. None of it waits for the other.
pub(crate) struct Scope {
    /// Times are counted from here.
    base: Instant,
    /// When somebody looked last, in nanoseconds. 0 is never.
    looked: AtomicU64,
    /// A sample in each, as its bits. It is made by whoever looks first: the mixer may not
    /// allocate, and most people never look.
    ring: OnceLock<Box<[AtomicU32]>>,
    /// How many frames were ever written.
    written: AtomicU64,
    /// The first frame since somebody looks again. What is older belongs to another moment.
    since: AtomicU64,
    /// When the frame with number 0 would have been heard, if all had been written without a
    /// pause, in nanoseconds and [`Self::AHEAD`] more.
    origin: AtomicU64,
}

impl fmt::Debug for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Scope").finish_non_exhaustive()
    }
}

impl Scope {
    /// Keeps [`Self::origin`] above zero, which many frames before `base` would not be.
    const AHEAD: u64 = 1 << 62;

    pub(crate) fn new() -> Self {
        Self {
            base: Instant::now(),
            looked: AtomicU64::new(0),
            ring: OnceLock::new(),
            written: AtomicU64::new(0),
            since: AtomicU64::new(0),
            origin: AtomicU64::new(0),
        }
    }

    fn nanos(&self, at: Instant) -> u64 {
        let since = at.saturating_duration_since(self.base).as_nanos();
        u64::try_from(since).unwrap_or(u64::MAX)
    }

    /// Whether somebody looks at what is written now.
    pub(crate) fn is_watched(&self, now: Instant) -> bool {
        let looked = self.looked.load(Ordering::Relaxed);
        looked != 0 && Duration::from_nanos(self.nanos(now).saturating_sub(looked)) < LINGER
    }

    fn look(&self, now: Instant) {
        self.ring
            .get_or_init(|| (0..KEPT * CHANNELS).map(|_| AtomicU32::new(0)).collect());
        self.looked.store(self.nanos(now).max(1), Ordering::Relaxed);
    }

    /// Two neighbours in the ring that belong to a frame.
    fn cells(&self, frame: u64) -> Option<&[AtomicU32]> {
        let at = usize::try_from(frame % KEPT as u64).ok()? * CHANNELS;
        self.ring.get()?.get(at..at + CHANNELS)
    }

    /// The frame that is heard at `now`, whether or not it was written.
    fn heard_at(&self, now: Instant) -> Option<u64> {
        let origin = self.origin.load(Ordering::Relaxed);
        if origin == 0 {
            return None;
        }
        let since = (self.nanos(now) + Self::AHEAD).checked_sub(origin)?;
        Some(frames(Duration::from_nanos(since)))
    }

    /// The last [`SIZE`] frames that were heard at `now`. The left channel is the real part and
    /// the right one the imaginary. Silence where nothing was written.
    fn piece(&self, now: Instant) -> impl Iterator<Item = [f32; 2]> {
        let end = self.heard_at(now).unwrap_or(0);
        // What was written is seen after the number that says so.
        let written = self.written.load(Ordering::Acquire);
        let since = self.since.load(Ordering::Relaxed);
        let first = end.saturating_sub(SIZE as u64);
        let is_there = move |frame: &u64| (since..written).contains(frame);
        (first..first + SIZE as u64).map(move |frame| {
            let cells = self.cells(frame).filter(|_| is_there(&frame));
            match cells {
                Some([left, right]) => {
                    [left, right].map(|cell| f32::from_bits(cell.load(Ordering::Relaxed)))
                }
                _ => [0.0; 2],
            }
        })
    }
}

/// The side of the mixer.
#[derive(Debug)]
pub(crate) struct Pen {
    scope: Arc<Scope>,
    is_on: bool,
    /// When the last buffer began. While nothing plays there are none.
    last: Option<Instant>,
    written: u64,
}

impl Pen {
    pub(crate) fn new(scope: Arc<Scope>) -> Self {
        Self {
            scope,
            is_on: false,
            last: None,
            written: 0,
        }
    }

    /// Before each buffer.
    pub(crate) fn look_up(&mut self, now: Instant) {
        let is_on = self.scope.is_watched(now);
        let went_on = self.is_on
            && self
                .last
                .is_some_and(|last| now.saturating_duration_since(last) < LINGER);
        self.last = Some(now);
        if is_on && !went_on {
            self.scope.since.store(self.written, Ordering::Relaxed);
        }
        self.is_on = is_on;
    }

    /// Writes a frame, if somebody looks.
    pub(crate) fn write(&mut self, frame: [f32; CHANNELS], factor: f32) {
        if !self.is_on {
            return;
        }
        if let Some(cells) = self.scope.cells(self.written) {
            for (cell, sample) in cells.iter().zip(frame) {
                cell.store((sample * factor).to_bits(), Ordering::Relaxed);
            }
        }
        self.written += 1;
    }

    /// After some frames, which end at this moment for whoever listens.
    pub(crate) fn lift(&self, ends: Instant) {
        if !self.is_on {
            return;
        }
        let length = u64::try_from(time(self.written).as_nanos()).unwrap_or(u64::MAX);
        let origin = (self.scope.nanos(ends) + Scope::AHEAD).saturating_sub(length);
        self.scope.origin.store(origin, Ordering::Relaxed);
        self.scope.written.store(self.written, Ordering::Release);
    }
}

/// Shows how strong each part of the sound is. Clones show the same.
#[derive(Clone)]
pub struct Spectrum {
    scope: Arc<Scope>,
    /// Made by the first look.
    lens: Arc<Mutex<Option<Lens>>>,
}

impl fmt::Debug for Spectrum {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Spectrum").finish_non_exhaustive()
    }
}

impl Spectrum {
    pub(crate) fn new(scope: Arc<Scope>) -> Self {
        Self {
            scope,
            lens: Arc::default(),
        }
    }

    /// How strong each band is now, the lowest first, from 0 to 1. The sound is watched from the
    /// first call on and until half a second after the last one. The volume does not count. Never
    /// waits for the sound; it takes some hundredths of a millisecond.
    pub fn bands(&self) -> [f32; BANDS] {
        self.bands_at(Instant::now())
    }

    fn bands_at(&self, now: Instant) -> [f32; BANDS] {
        self.scope.look(now);
        let mut lens = self.lens.lock();
        lens.get_or_insert_with(Lens::new).look(&self.scope, now)
    }
}

/// Everything that is the same for each look, and the levels of the last one.
struct Lens {
    /// Fades a piece in and out, so that its edges are not heard as tones.
    window: Box<[f32]>,
    /// Half a turn in steps, as points on a circle.
    turns: Box<[[f32; 2]]>,
    /// The first and the last frequency of each band, and what is added to its level.
    ranges: [(usize, usize, f32); BANDS],
    data: Vec<[f32; 2]>,
    shown: [f32; BANDS],
    at: Option<Instant>,
}

impl Lens {
    fn new() -> Self {
        #[expect(clippy::cast_precision_loss, reason = "it is at most 2048")]
        let part = |at: usize, of: usize| at as f32 / of as f32;
        let width = part(RATE as usize, SIZE);
        let edge = |band: usize| LOWEST * (HIGHEST / LOWEST).powf(part(band, BANDS));
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "it is between 0 and 1024"
        )]
        let ranges = array::from_fn(|band| {
            let (from, to) = (edge(band), edge(band + 1));
            let first = ((from / width).floor() as usize).max(1);
            let last = ((to / width).ceil() as usize).clamp(first, SIZE / 2 - 1);
            (first, last, 3.0 * ((from * to).sqrt() / 1000.0).log2())
        });
        Self {
            window: (0..SIZE)
                .map(|at| 0.5 - 0.5 * (TAU * part(at, SIZE - 1)).cos())
                .collect(),
            turns: (0..SIZE / 2)
                .map(|at| {
                    let (sin, cos) = (TAU * part(at, SIZE)).sin_cos();
                    [cos, -sin]
                })
                .collect(),
            ranges,
            data: Vec::with_capacity(SIZE),
            shown: [0.0; BANDS],
            at: None,
        }
    }

    fn look(&mut self, scope: &Scope, now: Instant) -> [f32; BANDS] {
        let since = self.at.map(|at| now.saturating_duration_since(at));
        self.at = Some(now);
        let since = since.filter(|since| *since < LINGER);
        if since.is_none() {
            self.shown = [0.0; BANDS];
        }
        let since = since.unwrap_or_default().as_secs_f32();
        self.data.clear();
        let piece = scope.piece(now).zip(&self.window);
        self.data
            .extend(piece.map(|(frame, factor)| frame.map(|sample| sample * factor)));
        self.take_apart();
        for (shown, range) in self.shown.iter_mut().zip(&self.ranges) {
            let level = level(&self.data, *range);
            let time = if level > *shown { RISE } else { FALL };
            *shown += (level - *shown) * (1.0 - (-since / time).exp());
            if *shown < NOTHING {
                *shown = 0.0;
            }
        }
        self.shown
    }

    /// Turns the piece into its frequencies: a fast Fourier transform in place.
    fn take_apart(&mut self) {
        let bits = SIZE.trailing_zeros();
        for at in 0..self.data.len() {
            let other = at.reverse_bits() >> (usize::BITS - bits);
            if at < other {
                self.data.swap(at, other);
            }
        }
        let mut length = 2;
        while length <= SIZE {
            let steps = SIZE / length;
            for part in self.data.chunks_exact_mut(length) {
                let (even, odd) = part.split_at_mut(length / 2);
                let turns = self.turns.iter().step_by(steps);
                for ((a, b), [cos, sin]) in even.iter_mut().zip(odd).zip(turns) {
                    let turned = [b[0] * cos - b[1] * sin, b[0] * sin + b[1] * cos];
                    *b = [a[0] - turned[0], a[1] - turned[1]];
                    *a = [a[0] + turned[0], a[1] + turned[1]];
                }
            }
            length *= 2;
        }
    }
}

/// How strong the strongest tone of a band is, from 0 to 1. Both channels were taken apart as one
/// complex signal: at each frequency the mean of their powers is a quarter of the power there and
/// at its mirror image together. Added up as sound, two channels in opposite phase would be silence.
fn level(data: &[[f32; 2]], (first, last, lift): (usize, usize, f32)) -> f32 {
    let power = |at: usize| data.get(at).map_or(0.0, |[re, im]| re * re + im * im);
    // A tone at full strength through the window has a quarter of its frames in one frequency.
    #[expect(clippy::cast_precision_loss, reason = "it is 262144, which is exact")]
    let full = (SIZE * SIZE / 16) as f32;
    let strongest = (first..=last)
        .map(|at| (power(at) + power(SIZE - at)) / 4.0)
        .fold(0.0, f32::max);
    let decibels = 10.0 * (strongest / full).max(1e-12).log10() + lift;
    ((decibels + 60.0) / 54.0).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUFFER: usize = 480;

    /// Plays `sound` for as long as it is, in buffers of 10 ms with this delay, and looks after
    /// each. Returns every look.
    fn watch(delay: Duration, seconds: f32, sound: impl Fn(f32) -> [f32; 2]) -> Vec<[f32; BANDS]> {
        let scope = Arc::new(Scope::new());
        let spectrum = Spectrum::new(Arc::clone(&scope));
        let mut pen = Pen::new(Arc::clone(&scope));
        let begin = Instant::now();
        spectrum.bands_at(begin);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "it is a small number of buffers"
        )]
        let buffers = (seconds * 100.0) as u64;
        let looks = (0..buffers).map(|buffer| {
            let now = begin + time(buffer * BUFFER as u64);
            pen.look_up(now);
            for frame in 0..BUFFER as u64 {
                let at = time(buffer * BUFFER as u64 + frame).as_secs_f32();
                pen.write(sound(at), 1.0);
            }
            pen.lift(now + delay + time(BUFFER as u64));
            spectrum.bands_at(now)
        });
        looks.collect()
    }

    fn tone(pitch: f32, at: f32) -> f32 {
        (TAU * pitch * at).sin()
    }

    /// The middle of a band.
    #[expect(clippy::cast_precision_loss, reason = "it is at most 36")]
    fn pitch(band: usize) -> f32 {
        LOWEST * (HIGHEST / LOWEST).powf((band as f32 + 0.5) / BANDS as f32)
    }

    #[test]
    fn a_tone_is_strongest_in_its_own_band() {
        // Lower ones share a frequency with their neighbours: 43 ms cannot tell them apart.
        for band in 16..BANDS {
            let looks = watch(Duration::ZERO, 0.5, |at| [0.1 * tone(pitch(band), at); 2]);
            let last = looks.last().unwrap();
            let strongest = (0..BANDS).max_by(|a, b| last[*a].total_cmp(&last[*b]));
            assert_eq!(strongest, Some(band), "{last:?}");
        }
    }

    #[test]
    fn a_level_says_how_strong_it_is() {
        // At 1 kHz nothing is given back, so -6 dB is the top and -60 dB the bottom.
        let band = |level: f32| {
            let looks = watch(Duration::ZERO, 0.5, |at| [level * tone(1000.0, at); 2]);
            looks.last().unwrap().iter().copied().fold(0.0, f32::max)
        };
        assert!((band(0.5) - 1.0).abs() < 0.03, "{}", band(0.5));
        assert!((band(0.022_4) - 0.5).abs() < 0.03, "{}", band(0.022_4));
        assert!(band(0.000_7) < 0.03);
    }

    #[test]
    fn channels_in_opposite_phase_are_not_silence() {
        let same = watch(Duration::ZERO, 0.3, |at| [0.2 * tone(440.0, at); 2]);
        let opposite = watch(Duration::ZERO, 0.3, |at| {
            let sample = 0.2 * tone(440.0, at);
            [sample, -sample]
        });
        for (a, b) in same.last().unwrap().iter().zip(opposite.last().unwrap()) {
            assert!((a - b).abs() < 0.01, "{a} {b}");
        }
    }

    #[test]
    fn it_is_seen_when_it_is_heard() {
        // Silence for 0.3 s, then a tone, on an output that is 0.2 s late.
        let sound = |at: f32| {
            let level = if at < 0.3 { 0.0 } else { 0.3 };
            [level * tone(1000.0, at); 2]
        };
        let looks = watch(Duration::from_millis(200), 1.0, sound);
        let seen = looks
            .iter()
            .position(|look| look.iter().any(|band| *band > 0.3));
        let seen = seen.unwrap();
        // In steps of 10 ms. A piece is 43 ms long, and half of it is enough to be seen.
        assert!((50..=54).contains(&seen), "{seen}");
    }

    #[test]
    fn it_falls_to_nothing_and_stays_there() {
        let sound = |at: f32| {
            let level = if at < 0.5 { 0.3 } else { 0.0 };
            [level * tone(1000.0, at); 2]
        };
        let looks = watch(Duration::ZERO, 2.0, sound);
        assert!(looks[45].iter().any(|band| *band > 0.8));
        // Not at once, which would flicker.
        assert!(looks[60].iter().any(|band| *band > 0.1));
        assert_eq!(looks[199], [0.0; BANDS]);
    }

    #[test]
    fn what_was_heard_before_the_last_look_is_forgotten() {
        let scope = Arc::new(Scope::new());
        let spectrum = Spectrum::new(Arc::clone(&scope));
        let mut pen = Pen::new(Arc::clone(&scope));
        let mut play = |from: Instant, level: f32| {
            spectrum.bands_at(from);
            pen.look_up(from);
            for frame in 0..BUFFER as u64 * 2 {
                pen.write([level * tone(1000.0, time(frame).as_secs_f32()); 2], 1.0);
            }
            pen.lift(from + time(BUFFER as u64 * 2));
            let now = from + time(BUFFER as u64 * 2);
            spectrum.bands_at(now).into_iter().fold(0.0, f32::max)
        };
        let begin = Instant::now();
        assert!(play(begin, 0.5) > 0.2);
        assert!(play(begin + LINGER * 9, 0.0) <= 0.0);
    }

    #[test]
    fn nothing_is_written_while_nobody_looks() {
        let scope = Arc::new(Scope::new());
        let spectrum = Spectrum::new(Arc::clone(&scope));
        let mut pen = Pen::new(Arc::clone(&scope));
        let begin = Instant::now();
        let mut write = |at: Instant| {
            pen.look_up(at);
            pen.write([1.0; 2], 1.0);
            pen.lift(at);
            pen.written
        };
        assert_eq!(write(begin), 0);
        assert!(scope.ring.get().is_none());
        spectrum.bands_at(begin);
        assert_eq!(write(begin + LINGER / 2), 1);
        assert_eq!(write(begin + LINGER), 1);
        spectrum.bands_at(begin + LINGER * 3);
        assert_eq!(write(begin + LINGER * 3), 2);
    }
}
