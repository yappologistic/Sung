//! How two songs change places while both sound.

use std::f32::consts::FRAC_PI_2;

use crate::CHANNELS;
use crate::effects::{Coefs, Filter};

/// Where the bass is taken away from one of the songs. What is felt as the beat lies below, and a
/// voice above.
const BASS: f64 = 150.0;

/// How two songs change places while both sound: when the one comes, the other goes, and the bass
/// is handed over. Each from and to a part of their overlap, 0 to 1, along a quarter of a sine, so
/// that the power stays even where both happen at once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blend {
    /// When the next song comes in.
    pub comes: (f32, f32),
    /// When the one before goes away.
    pub goes: (f32, f32),
    /// When the bass of the next song takes the place of the other's. Without it both keep theirs.
    pub bass: Option<(f32, f32)>,
}

impl Default for Blend {
    /// Both all the time.
    fn default() -> Self {
        Self {
            comes: (0.0, 1.0),
            goes: (0.0, 1.0),
            bass: None,
        }
    }
}

/// How far `part` is on the way from the first to the second.
fn way((from, to): (f32, f32), part: f32) -> f32 {
    if to > from {
        ((part - from) / (to - from)).clamp(0.0, 1.0)
    } else {
        f32::from(part >= to)
    }
}

impl Blend {
    /// The factors for the song that goes and the one that comes. The squares of a sine and a
    /// cosine add up to one, so the power stays the same, which is what the ear hears as equally
    /// loud when two songs have nothing to do with each other.
    pub(crate) fn factors(&self, part: f32) -> (f32, f32) {
        let goes = (way(self.goes, part) * FRAC_PI_2).cos();
        let comes = (way(self.comes, part) * FRAC_PI_2).sin();
        (goes, comes)
    }

    /// The same for what lies below [`BASS`].
    fn bass(&self, part: f32) -> Option<(f32, f32)> {
        let (comes, goes) = (way(self.bass?, part) * FRAC_PI_2).sin_cos();
        Some((goes, comes))
    }
}

/// Takes the bass of one song away while the other has it.
#[derive(Debug)]
pub(crate) struct Swap {
    old: Filter,
    new: Filter,
}

impl Swap {
    pub(crate) fn new() -> Self {
        let filter = Filter::new(Coefs::above(BASS));
        Self {
            old: filter,
            new: filter,
        }
    }

    /// Before another overlap.
    pub(crate) fn clear(&mut self) {
        self.old.clear();
        self.new.clear();
    }

    /// Does it to a frame of each song. A song that has all of its bass is not changed by a bit.
    #[inline]
    pub(crate) fn work(
        &mut self,
        blend: &Blend,
        part: f32,
        old: &mut [f32; CHANNELS],
        new: &mut [f32; CHANNELS],
    ) {
        let Some((goes, comes)) = blend.bass(part) else {
            return;
        };
        take(&mut self.old, old, goes);
        take(&mut self.new, new, comes);
    }
}

#[expect(clippy::cast_possible_truncation, reason = "a sample, as it came")]
fn take(filter: &mut Filter, frame: &mut [f32; CHANNELS], bass: f32) {
    let rest = filter.next(frame.map(f64::from));
    for (sample, rest) in frame.iter_mut().zip(rest) {
        let rest = rest as f32;
        if bass < 1.0 {
            *sample = rest + (*sample - rest) * bass;
        }
    }
}
