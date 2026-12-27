//! Second order filters: the formulas of the *Audio EQ Cookbook* (R. Bristow-Johnson, W3C note,
//! <https://www.w3.org/TR/audio-eq-cookbook/>), for two channels at once.
//!
//! In double precision: at 48 kHz the poles of a filter at 32 Hz lie so close to the circle that
//! single precision moves them.

use std::f64::consts::{FRAC_1_SQRT_2, LN_2, TAU};

use crate::RATE;

/// Both channels of a frame.
pub(crate) type Pair = [f64; 2];

/// What a filter does, divided by `a0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Coefs {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
}

impl Coefs {
    fn new([b0, b1, b2]: [f64; 3], [a0, a1, a2]: [f64; 3]) -> Self {
        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
        }
    }

    /// The cosine of the frequency and the `alpha` of the cookbook, for Butterworth's `Q`.
    fn place(pitch: f64) -> (f64, f64) {
        let (sin, cos) = (TAU * pitch / f64::from(RATE)).sin_cos();
        (cos, sin / (2.0 * FRAC_1_SQRT_2))
    }

    /// Raises or lowers what is around a pitch by so many decibels, and half as many at the ends of
    /// a band that many octaves wide. Near the top of what the rate holds, the band is widened by
    /// what the digital filter would lose.
    pub(crate) fn peak(pitch: f64, decibels: f64, octaves: f64) -> Self {
        let angle = TAU * pitch / f64::from(RATE);
        let (sin, cos) = angle.sin_cos();
        let alpha = sin * (LN_2 / 2.0 * octaves * angle / sin).sinh();
        let a = 10_f64.powf(decibels / 40.0);
        Self::new(
            [1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a],
            [1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a],
        )
    }

    /// Butterworth: half the power at `pitch`, 12 dB an octave above it. Two in a row are the
    /// low side of a Linkwitz-Riley crossover.
    pub(crate) fn below(pitch: f64) -> Self {
        let (cos, alpha) = Self::place(pitch);
        let b = (1.0 - cos) / 2.0;
        Self::new([b, 2.0 * b, b], [1.0 + alpha, -2.0 * cos, 1.0 - alpha])
    }

    /// The high side of the same.
    pub(crate) fn above(pitch: f64) -> Self {
        let (cos, alpha) = Self::place(pitch);
        let b = f64::midpoint(1.0, cos);
        Self::new([b, -2.0 * b, b], [1.0 + alpha, -2.0 * cos, 1.0 - alpha])
    }

    /// The phase of both sides of that crossover together, and no other level: the two add up to
    /// this.
    pub(crate) fn around(pitch: f64) -> Self {
        let (cos, alpha) = Self::place(pitch);
        Self::new(
            [1.0 - alpha, -2.0 * cos, 1.0 + alpha],
            [1.0 + alpha, -2.0 * cos, 1.0 - alpha],
        )
    }

    /// What it makes of a tone, in decibels.
    pub(crate) fn decibels(&self, pitch: f64) -> f64 {
        // |H|² at the angle w is a quotient of two polynomials in sin²(w / 2), which keeps its
        // digits at low pitches where the plain one loses them.
        let s = (TAU * pitch / f64::from(RATE) / 2.0).sin().powi(2);
        let power = |a: f64, b: f64, c: f64| {
            let sum = a + b + c;
            sum * sum - 4.0 * (a * b + 4.0 * a * c + b * c) * s + 16.0 * a * c * s * s
        };
        let above = power(self.b0, self.b1, self.b2);
        let below = power(1.0, self.a1, self.a2);
        10.0 * (above.max(1e-30) / below.max(1e-30)).log10()
    }

    /// The filter a part of the way to another. The filters that ring on without end lie outside
    /// a triangle of `a1` and `a2`, so on the straight line between two that do not there is none.
    pub(crate) fn toward(&self, to: &Self, part: f64) -> Self {
        let mix = |from: f64, to: f64| from + (to - from) * part;
        Self {
            b0: mix(self.b0, to.b0),
            b1: mix(self.b1, to.b1),
            b2: mix(self.b2, to.b2),
            a1: mix(self.a1, to.a1),
            a2: mix(self.a2, to.a2),
        }
    }
}

/// A filter at work on two channels (transposed direct form II).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Filter {
    pub(crate) coefs: Coefs,
    first: Pair,
    second: Pair,
}

impl Filter {
    pub(crate) fn new(coefs: Coefs) -> Self {
        Self {
            coefs,
            first: [0.0; 2],
            second: [0.0; 2],
        }
    }

    #[inline]
    pub(crate) fn next(&mut self, x: Pair) -> Pair {
        let Coefs { b0, b1, b2, a1, a2 } = self.coefs;
        let y = [b0 * x[0] + self.first[0], b0 * x[1] + self.first[1]];
        self.first = [
            b1 * x[0] - a1 * y[0] + self.second[0],
            b1 * x[1] - a1 * y[1] + self.second[1],
        ];
        self.second = [b2 * x[0] - a2 * y[0], b2 * x[1] - a2 * y[1]];
        y
    }

    /// Forgets what it has heard.
    pub(crate) fn clear(&mut self) {
        self.first = [0.0; 2];
        self.second = [0.0; 2];
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// How much louder a tone comes out of `sound` than it went in, in decibels, once the
    /// beginning is over.
    pub(crate) fn gain_of(pitch: f64, mut sound: impl FnMut(Pair) -> Pair) -> f64 {
        let step = TAU * pitch / f64::from(RATE);
        let (from, to) = (24_000_u32, 72_000_u32);
        let (mut sin, mut cos) = (0.0, 0.0);
        for n in 0..to {
            let (s, c) = (step * f64::from(n)).sin_cos();
            let [y, _] = sound([s, s]);
            if n >= from {
                sin += y * s;
                cos += y * c;
            }
        }
        let size = 2.0 * (sin * sin + cos * cos).sqrt() / f64::from(to - from);
        20.0 * size.max(1e-12).log10()
    }

    #[test]
    fn a_tone_comes_out_as_the_formula_says() {
        let all = [
            Coefs::peak(31.5, 12.0, 1.2),
            Coefs::peak(1_000.0, -9.0, 1.2),
            Coefs::peak(16_000.0, 6.0, 1.2),
            Coefs::below(150.0),
            Coefs::above(150.0),
            Coefs::around(7_000.0),
        ];
        for coefs in all {
            for pitch in [20.0, 31.5, 100.0, 150.0, 440.0, 1_000.0, 7_000.0, 15_000.0] {
                let mut filter = Filter::new(coefs);
                let heard = gain_of(pitch, |x| filter.next(x));
                let said = coefs.decibels(pitch);
                assert!((heard - said).abs() < 0.05, "{pitch}: {heard}, {said}");
            }
        }
        assert!((Coefs::peak(1_000.0, -9.0, 1.2).decibels(1_000.0) + 9.0).abs() < 1e-9);
        assert!((Coefs::below(150.0).decibels(150.0) + 3.0103).abs() < 1e-3);
        assert!((Coefs::above(150.0).decibels(150.0) + 3.0103).abs() < 1e-3);
    }

    /// The two sides of a crossover add up to a sound of the same level.
    #[test]
    fn both_sides_of_a_crossover_are_the_whole() {
        for pitch in [40.0, 150.0, 151.0, 700.0, 9_000.0] {
            let mut low = [Filter::new(Coefs::below(150.0)); 2];
            let mut high = [Filter::new(Coefs::above(150.0)); 2];
            let mut whole = Filter::new(Coefs::around(150.0));
            let mut apart = 0.0_f64;
            gain_of(pitch, |x| {
                let l = low.iter_mut().fold(x, |x, filter| filter.next(x));
                let h = high.iter_mut().fold(x, |x, filter| filter.next(x));
                let w = whole.next(x);
                apart = apart.max((l[0] + h[0] - w[0]).abs());
                w
            });
            assert!(apart < 1e-6, "{pitch}: {apart}");
        }
    }
}
