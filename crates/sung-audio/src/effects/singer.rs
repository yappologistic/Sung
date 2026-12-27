//! Lowers what both channels have in common between the bass and the air, which is where a singer
//! is mixed: the bass and the cymbals stay, and so does all that is heard at one side.
//!
//! Two Linkwitz-Riley crossovers take the middle apart, so the bands add up to what there was, and
//! the sides go through filters of the same phase. Whatever else stands in the middle goes with the
//! singer; a song in mono is nothing but middle, so it is left as it is, and that is told.

use super::biquad::{Coefs, Filter, Pair};
use crate::RATE;

/// Between these the singer is, in hertz: under the lowest note of a bass voice and the drums, and
/// over what makes words clear.
const FROM: f64 = 140.0;
const TO: f64 = 8_000.0;
/// The sides of a song in mono are this much weaker than its middle, as a share of the power:
/// -40 dB. Opus was measured to add up to -50 dB to one.
const NOTHING: f64 = 1e-4;
/// Frames of sound after which a song without sides is one in mono. One that begins with a voice
/// alone has them before that, as nearly any song has.
const SURE: u32 = 3 * RATE;
/// Frames of sound without sides after which nothing is lowered any more, until there are some.
const DOUBT: u32 = RATE / 4;
/// Weaker than this is a pause, and says nothing.
const PAUSE: f64 = 1e-7;
/// Sides weaker than this, -75 dB of full scale, are what a coder leaves of none.
const DUST: f64 = 3e-8;

#[derive(Debug)]
pub(super) struct Singer {
    low: [Filter; 2],
    rest: [Filter; 2],
    band: [Filter; 2],
    high: [Filter; 2],
    /// Gives the lowest band the phase of the upper crossover.
    lag: Filter,
    sides: [Filter; 2],
    /// Power of the middle and of the sides, over some 20 ms.
    power: Pair,
    /// Frames without sides since the song began. [`SURE`] is a song in mono.
    alone: u32,
    /// It has had sides, so it is no song in mono whatever comes.
    has_sides: bool,
}

impl Singer {
    pub(super) fn new() -> Self {
        let two = |coefs| [Filter::new(coefs); 2];
        Self {
            low: two(Coefs::below(FROM)),
            rest: two(Coefs::above(FROM)),
            band: two(Coefs::below(TO)),
            high: two(Coefs::above(TO)),
            lag: Filter::new(Coefs::around(TO)),
            sides: [Coefs::around(FROM), Coefs::around(TO)].map(Filter::new),
            power: [0.0; 2],
            alone: 0,
            has_sides: false,
        }
    }

    pub(super) fn clear(&mut self) {
        let Self {
            low,
            rest,
            band,
            high,
            lag,
            sides,
            ..
        } = self;
        let pairs = [low, rest, band, high, sides];
        let filters = pairs.into_iter().flatten().chain([lag]);
        filters.for_each(Filter::clear);
    }

    /// Another song begins.
    pub(super) fn begin(&mut self) {
        self.alone = 0;
        self.has_sides = false;
        self.power = [0.0; 2];
    }

    /// Whether the song is one in mono, as far as it was heard.
    pub(super) fn is_mono(&self) -> bool {
        self.alone >= SURE
    }

    /// Whether there is something to lower: `None` while that is not known. Until then all the
    /// middle of a song in mono would be missing.
    pub(super) fn has_middle(&self) -> Option<bool> {
        if self.has_sides {
            return Some(true);
        }
        (self.alone >= DOUBT).then_some(false)
    }

    /// Looks at a frame. It costs four products, so it is always done.
    fn look(&mut self, middle: f64, side: f64) {
        let part = 1.0 / 1_000.0;
        self.power = [
            self.power[0] + (middle * middle - self.power[0]) * part,
            self.power[1] + (side * side - self.power[1]) * part,
        ];
        let [middle, side] = self.power;
        if side > middle * NOTHING && side > DUST {
            self.has_sides = true;
            self.alone = 0;
        } else if middle > PAUSE && !self.has_sides {
            self.alone = (self.alone + 1).min(SURE);
        }
    }

    /// `leaves` is how much of the singer stays, as a factor.
    #[inline]
    pub(super) fn next(&mut self, x: Pair, leaves: f64) -> Pair {
        let middle = f64::midpoint(x[0], x[1]);
        let side = (x[0] - x[1]) / 2.0;
        self.look(middle, side);
        let through = |filters: &mut [Filter; 2], x: Pair| {
            let [first, second] = filters;
            second.next(first.next(x))
        };
        // Both crossovers work on one signal; the second lane of each is spare.
        let low = through(&mut self.low, [middle, 0.0]);
        let low = self.lag.next(low)[0];
        let rest = through(&mut self.rest, [middle, 0.0]);
        let band = through(&mut self.band, rest)[0];
        let high = through(&mut self.high, rest)[0];
        let side = through(&mut self.sides, [side, 0.0])[0];
        let middle = low + band * leaves + high;
        [middle + side, middle - side]
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use super::super::biquad::tests::gain_of;
    use super::*;

    fn middle(pitch: f64, leaves: f64) -> f64 {
        let mut singer = Singer::new();
        gain_of(pitch, |x| singer.next(x, leaves))
    }

    #[test]
    fn only_the_middle_between_the_bass_and_the_air_goes() {
        assert!(middle(1_000.0, 0.0) < -40.0);
        assert!((middle(1_000.0, 0.25) + 12.04).abs() < 0.2);
        for pitch in [50.0, 15_000.0] {
            assert!(middle(pitch, 0.0).abs() < 1.5, "{}", middle(pitch, 0.0));
        }
        for pitch in [50.0, 1_000.0, 15_000.0] {
            let mut singer = Singer::new();
            let side = gain_of(pitch, |x| singer.next([x[0], -x[0]], 0.0));
            assert!(side.abs() < 0.05, "{side}");
        }
    }

    /// All of it, taken apart and put together, is as loud as before at every pitch.
    #[test]
    fn the_bands_add_up() {
        for pitch in [30.0, 140.0, 500.0, 3_000.0, 8_000.0, 12_000.0] {
            assert!(middle(pitch, 1.0).abs() < 0.05, "{pitch}");
        }
    }

    /// The sides are in step with the middle, or what is heard at one side would get to the other.
    #[test]
    fn what_is_at_one_side_stays_there() {
        for pitch in [60.0, 140.0, 1_000.0, 8_000.0, 14_000.0] {
            let mut singer = Singer::new();
            let other = gain_of(pitch, |x| {
                let [_, right] = singer.next([x[0], 0.0], 1.0);
                [right, right]
            });
            assert!(other < -60.0, "{pitch}: {other}");
        }
    }

    #[test]
    fn a_song_in_mono_is_known_after_a_moment_and_one_with_sides_never() {
        let play = |singer: &mut Singer, frames: u32, side: f64| {
            for n in 0..frames {
                let x = 0.3 * (TAU * 440.0 * f64::from(n) / 48_000.0).sin();
                singer.next([x, x * (1.0 - side)], 0.2);
            }
        };
        let mut singer = Singer::new();
        play(&mut singer, SURE - 5_000, 0.0);
        assert!(!singer.is_mono());
        play(&mut singer, 10_000, 0.0);
        assert!(singer.is_mono());
        singer.begin();
        assert_eq!(singer.has_middle(), None);
        play(&mut singer, DOUBT + 5_000, 0.0);
        assert_eq!(singer.has_middle(), Some(false));
        play(&mut singer, 5_000, 0.1);
        assert_eq!(singer.has_middle(), Some(true));
        // A voice alone, for a long while.
        play(&mut singer, 2 * SURE, 0.0);
        assert!(!singer.is_mono());
        // A pause is neither.
        singer.begin();
        for _ in 0..2 * SURE {
            singer.next([0.0; 2], 0.2);
        }
        assert!(!singer.is_mono());
    }
}
