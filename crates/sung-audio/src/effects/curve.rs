//! Ten filters in a row that together go through ten values.
//!
//! A filter also moves its neighbours, so ten set to 6 dB each make 10 dB. What a person asks for
//! is what the curve is at the middle of each band, and the filters are chosen for that: the
//! matter is nearly linear in decibels, so taking the rest that is missing again and again comes to
//! it quickly.

use super::biquad::{Coefs, Filter, Pair};
use super::{PITCHES, TONES};

/// The width of a filter in octaves: a little more than from one band to the next, which leaves no
/// waves on a level line.
const WIDTH: f64 = 1.3;
/// Rounds until the curve meets its values.
const ROUNDS: usize = 40;
/// The farthest one filter goes for that, in decibels.
const MOST: f64 = 36.0;
/// Places on the curve that are looked at for its highest point: 24 in an octave.
const LOOKS: u16 = 240;

/// The curve through ten values.
#[derive(Clone, Copy, Debug)]
pub struct Curve {
    pub(crate) filters: [Coefs; TONES],
}

impl Curve {
    /// The curve that has these decibels at [`PITCHES`]. Takes a tenth of a millisecond.
    pub fn new(tone: &[f32; TONES]) -> Self {
        let wanted = tone.map(f64::from);
        let mut set = [0.0; TONES];
        let mut curve = Self {
            filters: PITCHES.map(|pitch| Coefs::peak(f64::from(pitch), 0.0, WIDTH)),
        };
        if wanted.iter().all(|band| *band == 0.0) {
            return curve;
        }
        for _ in 0..ROUNDS {
            let is = PITCHES.map(|pitch| curve.exactly(f64::from(pitch)));
            for ((set, wanted), is) in set.iter_mut().zip(wanted).zip(is) {
                *set = (*set + (wanted - is) * 0.8).clamp(-MOST, MOST);
            }
            for ((filter, pitch), set) in curve.filters.iter_mut().zip(PITCHES).zip(set) {
                *filter = Coefs::peak(f64::from(pitch), set, WIDTH);
            }
        }
        curve
    }

    /// How much louder a tone of this pitch gets, in decibels.
    #[expect(clippy::cast_possible_truncation, reason = "a few decibels")]
    pub fn at(&self, pitch: f32) -> f32 {
        self.exactly(f64::from(pitch)) as f32
    }

    fn exactly(&self, pitch: f64) -> f64 {
        let filters = self.filters.iter();
        filters.map(|filter| filter.decibels(pitch)).sum()
    }

    /// The most that any tone is raised, in decibels, 0 if none is.
    pub fn highest(&self) -> f32 {
        let place = |look: u16| 20.0 * 1024_f32.powf(f32::from(look) / f32::from(LOOKS));
        let looks = (0..=LOOKS).map(|look| self.at(place(look)));
        looks.fold(0.0, f32::max)
    }
}

/// How long the filters ring on once the curve is level, in frames: 0.2 s, when the slowest of
/// them, with a time constant of 11 ms, is down by more than 150 dB.
const RINGS: u32 = 9_600;

/// The ten filters at work, and what keeps them from clipping.
#[derive(Debug)]
pub(super) struct Tone {
    filters: [Filter; TONES],
    /// Where they come from and where they go to.
    from: [Coefs; TONES],
    to: [Coefs; TONES],
    /// The factor before them, the same way.
    before: [f64; 2],
    /// Frames since they set out, and how many the way takes.
    gone: u32,
    way: u32,
    /// The curve they go to is level.
    levels: bool,
    /// They are there, and ring no more.
    is_flat: bool,
}

impl Tone {
    pub(super) fn new() -> Self {
        let Curve { filters } = Curve::new(&[0.0; TONES]);
        Self {
            filters: filters.map(Filter::new),
            from: filters,
            to: filters,
            before: [1.0; 2],
            gone: 0,
            way: 0,
            levels: true,
            is_flat: true,
        }
    }

    /// Goes to another curve in so many frames, from wherever it is.
    pub(super) fn go(&mut self, tone: &[f32; TONES], curve: &Curve, frames: u32) {
        let before = 10_f64.powf(f64::from(-curve.highest()) / 20.0);
        self.before = [self.factor(), before];
        self.from = self.filters.map(|filter| filter.coefs);
        self.to = curve.filters;
        self.levels = tone.iter().all(|band| *band == 0.0);
        self.is_flat &= self.levels;
        (self.gone, self.way) = (0, frames.max(1));
    }

    fn factor(&self) -> f64 {
        let [from, to] = self.before;
        from + (to - from) * self.part()
    }

    /// How much of the way is gone.
    fn part(&self) -> f64 {
        if self.gone >= self.way {
            1.0
        } else {
            f64::from(self.gone) / f64::from(self.way)
        }
    }

    /// Whether it does nothing and will not.
    pub(super) fn is_flat(&self) -> bool {
        self.is_flat
    }

    pub(super) fn clear(&mut self) {
        self.filters.iter_mut().for_each(Filter::clear);
        self.is_flat |= self.levels && self.gone >= self.way;
    }

    #[inline]
    pub(super) fn next(&mut self, x: Pair) -> Pair {
        if self.is_flat {
            return x;
        }
        if self.gone < self.way {
            self.gone += 1;
            let part = self.part();
            let ways = self.from.iter().zip(&self.to);
            for (filter, (from, to)) in self.filters.iter_mut().zip(ways) {
                filter.coefs = if self.gone < self.way {
                    from.toward(to, part)
                } else {
                    *to
                };
            }
        } else if self.levels {
            self.gone += 1;
            if self.gone > self.way + RINGS {
                self.clear();
            }
        }
        let factor = self.factor();
        let x = x.map(|x| x * factor);
        let filters = self.filters.iter_mut();
        filters.fold(x, |x, filter| filter.next(x))
    }
}

#[cfg(test)]
mod tests {
    use super::super::FARTHEST;
    use super::super::biquad::tests::gain_of;
    use super::*;

    /// Whatever is asked for is what the curve is at each band, and between two that are the same
    /// it does not go far from them.
    #[test]
    fn the_curve_goes_through_its_values() {
        let mut seed = 7_u32;
        let mut any = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (f32::from((seed >> 16) as u16) / 65_535.0 * 2.0 - 1.0) * FARTHEST
        };
        let mut worst = 0.0_f32;
        for round in 0..200 {
            let tone: [f32; TONES] = match round {
                0 => [FARTHEST; TONES],
                1 => [-FARTHEST; TONES],
                _ => std::array::from_fn(|_| any()),
            };
            let curve = Curve::new(&tone);
            for (pitch, band) in PITCHES.into_iter().zip(tone) {
                worst = worst.max((curve.at(pitch) - band).abs());
            }
        }
        assert!(worst < 0.1, "{worst} dB beside it");
        let level = Curve::new(&[6.0; TONES]);
        for step in 0..=80_u8 {
            let pitch = 40.0 * 2_f32.powf(f32::from(step) / 10.0);
            assert!(
                (level.at(pitch) - 6.0).abs() < 1.0,
                "{pitch}: {}",
                level.at(pitch)
            );
        }
    }

    /// Two that are as far apart as can be, side by side, are the hardest there is.
    #[test]
    fn even_a_saw_is_met() {
        let saw = std::array::from_fn(|at| if at % 2 == 0 { FARTHEST } else { -FARTHEST });
        let curve = Curve::new(&saw);
        for (pitch, band) in PITCHES.into_iter().zip(saw) {
            let is = curve.at(pitch);
            assert!((is - band).abs() < 1.0, "{pitch}: {is} and not {band}");
        }
    }

    #[test]
    fn a_tone_comes_out_at_the_curve_and_never_louder_than_it_went_in() {
        let tone = [12.0, 9.0, 3.0, 0.0, -4.0, -2.0, 1.0, 5.0, 8.0, 12.0];
        let curve = Curve::new(&tone);
        let highest = curve.highest();
        assert!((12.0..14.0).contains(&highest), "{highest}");
        for (pitch, band) in PITCHES.into_iter().zip(tone) {
            let mut at_work = Tone::new();
            at_work.go(&tone, &curve, 0);
            let heard = gain_of(f64::from(pitch), |x| at_work.next(x));
            let wanted = f64::from(band - highest);
            assert!((heard - wanted).abs() < 0.2, "{pitch}: {heard}, {wanted}");
            assert!(heard < 0.05, "{pitch}: {heard}");
        }
    }

    #[test]
    fn a_level_curve_leaves_every_sample_alone_in_the_end() {
        let mut tone = Tone::new();
        assert_eq!(tone.next([0.3, -0.7]), [0.3, -0.7]);
        let up = [6.0; TONES];
        tone.go(&up, &Curve::new(&up), 960);
        (0..5_000).for_each(|_| _ = tone.next([0.3, -0.7]));
        assert!(!tone.is_flat());
        let flat = [0.0; TONES];
        tone.go(&flat, &Curve::new(&flat), 960);
        let mut last = tone.next([0.3, -0.7]);
        for _ in 0..12_000 {
            let now = tone.next([0.3, -0.7]);
            assert!((now[0] - last[0]).abs() < 0.01);
            last = now;
        }
        assert!(tone.is_flat());
        assert_eq!(last, [0.3, -0.7]);
    }
}
