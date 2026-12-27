//! Keeps true peaks under a ceiling without bending the sound.
//!
//! It is 1.5 ms behind, so it knows of a peak before that is heard and turns the sound down in
//! time, in a curve and not at once. A peak can lie between two samples; it is found as
//! ITU-R BS.1770-5, annex 2, says: at four times the rate, with the filter of that annex.

use std::collections::VecDeque;

use super::biquad::Pair;
use crate::RATE;

/// The highest true peak: -1 dB, as EBU R128 has it, for the converters after us.
const CEILING: f32 = 0.891;
/// How far it looks ahead: 1.5 ms.
const AHEAD: usize = RATE as usize * 3 / 2_000;
/// Half of the filter, by which a peak is found late.
const HALF: usize = 6;
/// How fast it lets go: two thirds of the way in 80 ms.
const RELEASE: f32 = 1.0 / (0.08 * 48_000.0);
/// Under this no peak between two samples comes to the ceiling: the filter raises nothing by more
/// than 2.2.
const HARMLESS: f32 = CEILING / 2.3;

/// The filter of BS.1770, annex 2, table 1: a row for each of the four places between two samples.
const FILTER: [[f32; 12]; 4] = [
    [
        0.001_708_984_4,
        0.010_986_328,
        -0.019_653_32,
        0.033_203_125,
        -0.059_448_242,
        0.137_329_1,
        0.972_167_97,
        -0.102_294_92,
        0.047_607_422,
        -0.026_611_328,
        0.014_892_578,
        -0.008_300_781,
    ],
    [
        -0.029_174_805,
        0.029_296_875,
        -0.051_757_812,
        0.089_111_33,
        -0.166_503_9,
        0.465_087_9,
        0.779_785_16,
        -0.200_317_38,
        0.101_562_5,
        -0.058_227_54,
        0.033_081_055,
        -0.018_920_898,
    ],
    [
        -0.018_920_898,
        0.033_081_055,
        -0.058_227_54,
        0.101_562_5,
        -0.200_317_38,
        0.779_785_16,
        0.465_087_9,
        -0.166_503_9,
        0.089_111_33,
        -0.051_757_812,
        0.029_296_875,
        -0.029_174_805,
    ],
    [
        -0.008_300_781,
        0.014_892_578,
        -0.026_611_328,
        0.047_607_422,
        -0.102_294_92,
        0.972_167_97,
        0.137_329_1,
        -0.059_448_242,
        0.033_203_125,
        -0.019_653_32,
        0.010_986_328,
        0.001_708_984_4,
    ],
];

/// The factor that is needed at a frame, and that frame's number.
type Need = (u32, f32);

#[derive(Debug)]
pub(super) struct Limiter {
    /// The frames that are on their way.
    held: Box<[[f32; 2]]>,
    at: usize,
    /// The last twelve frames, for the filter. Each is there twice, so that twelve in a row are
    /// always beside each other.
    recent: [[f32; 24]; 2],
    recent_at: usize,
    /// Frames for which there may still be a peak between the samples.
    loud: usize,
    /// The least factor of those ahead, first in the row, with all that may be the least later.
    needs: VecDeque<Need>,
    now: u32,
    /// The factor that lets go slowly.
    slow: f32,
    /// The last factors, for their mean, which is the curve down to a peak.
    curve: Box<[f32]>,
    curve_at: usize,
    sum: f64,
}

/// Frames over which the factor bends down: so many that it is all the way there when the frame it
/// is for comes out.
const BEND: usize = AHEAD - HALF + 1;
/// [`BEND`] factors of 1 together.
#[expect(clippy::cast_precision_loss, reason = "67")]
const FULL: f64 = BEND as f64;

impl Limiter {
    pub(super) fn new() -> Self {
        Self {
            held: vec![[0.0; 2]; AHEAD].into(),
            at: 0,
            recent: [[0.0; 24]; 2],
            recent_at: 0,
            loud: 0,
            needs: VecDeque::with_capacity(AHEAD + 1),
            now: 0,
            slow: 1.0,
            curve: vec![1.0; BEND].into(),
            curve_at: 0,
            sum: FULL,
        }
    }

    pub(super) fn clear(&mut self) {
        self.held.fill([0.0; 2]);
        self.recent = [[0.0; 24]; 2];
        self.loud = 0;
        self.needs.clear();
        self.slow = 1.0;
        self.curve.fill(1.0);
        self.sum = FULL;
    }

    /// The highest point around the frame that came [`HALF`] frames ago.
    fn peak(&mut self, x: [f32; 2]) -> f32 {
        let at = self.recent_at;
        for (recent, x) in self.recent.iter_mut().zip(x) {
            for place in [at, at + 12] {
                if let Some(held) = recent.get_mut(place) {
                    *held = x;
                }
            }
        }
        self.recent_at = (at + 1) % 12;
        let most = x[0].abs().max(x[1].abs());
        if most > HARMLESS {
            self.loud = 12;
        }
        if self.loud == 0 {
            return 0.0;
        }
        self.loud -= 1;
        let from = self.recent_at;
        let mut peak = 0.0_f32;
        for recent in &self.recent {
            // The oldest first, as the table has its rows the other way round and is the same read
            // from both ends.
            let last: &[f32] = recent.get(from..from + 12).unwrap_or_default();
            // The samples themselves too: the filter is not exact at the highest pitches.
            peak = last
                .iter()
                .skip(5)
                .take(2)
                .fold(peak, |m, x| m.max(x.abs()));
            for row in &FILTER {
                let sum: f32 = row.iter().zip(last).map(|(a, b)| a * b).sum();
                peak = peak.max(sum.abs());
            }
        }
        peak
    }

    /// Takes a frame and gives the one from [`AHEAD`] frames ago.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "sound is in single precision"
    )]
    #[inline]
    pub(super) fn next(&mut self, x: Pair) -> [f32; 2] {
        let x = x.map(|x| x as f32);
        let peak = self.peak(x);
        let need = if peak > CEILING { CEILING / peak } else { 1.0 };
        // The least factor of the frames in the window. What is not less than a later one is never
        // the least again.
        self.now = self.now.wrapping_add(1);
        while self.needs.back().is_some_and(|(_, other)| *other >= need) {
            self.needs.pop_back();
        }
        self.needs.push_back((self.now, need));
        let old = |(when, _): &Need| self.now.wrapping_sub(*when) as usize >= BEND;
        if self.needs.front().is_some_and(old) {
            self.needs.pop_front();
        }
        let least = self.needs.front().map_or(1.0, |(_, need)| *need);
        self.slow = (self.slow + (1.0 - self.slow) * RELEASE).min(least);
        // Closer than this the steps are too small for the numbers, and it would never be there.
        if self.slow > 0.999_7 {
            self.slow = 1.0;
        }
        if let Some(place) = self.curve.get_mut(self.curve_at) {
            self.sum += f64::from(self.slow) - f64::from(*place);
            *place = self.slow;
        }
        self.curve_at = (self.curve_at + 1) % BEND;
        let factor = (self.sum / FULL) as f32;
        let place = self.held.get_mut(self.at);
        let held = place.map_or(x, |place| std::mem::replace(place, x));
        self.at = (self.at + 1) % AHEAD;
        held.map(|x| x * factor)
    }
}

#[cfg(test)]
mod tests {
    #![expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        clippy::cast_sign_loss,
        reason = "small numbers, and a wrong one fails the test"
    )]

    use std::f32::consts::TAU;

    use super::*;

    fn limited(sound: impl Fn(u32) -> f32, frames: u32) -> Vec<f32> {
        let mut limiter = Limiter::new();
        let heard = (0..frames).map(|n| {
            let x = f64::from(sound(n));
            let [left, right] = limiter.next([x, x]);
            assert_eq!(left.to_bits(), right.to_bits());
            left
        });
        heard.collect()
    }

    /// The highest point at sixteen times the rate, by a filter of our own: a sine over its angle
    /// in a window of 64 samples.
    fn true_peak(sound: &[f32]) -> f32 {
        const REACH: i32 = 32;
        let mut most = 0.0_f32;
        for at in (REACH as usize..sound.len() - REACH as usize).filter(|at| sound[*at].abs() > 0.4)
        {
            for part in 0..16 {
                let part = part as f32 / 16.0;
                let mut sum = 0.0;
                for k in -REACH + 1..REACH {
                    let far = part - k as f32;
                    let angle = TAU / 2.0 * far;
                    let sinc = if far.abs() < 1e-6 {
                        1.0
                    } else {
                        angle.sin() / angle
                    };
                    let window = 0.5 + 0.5 * (TAU / 2.0 * far / REACH as f32).cos();
                    sum += sound[at.wrapping_add_signed(k as isize)] * sinc * window;
                }
                most = most.max(sum.abs());
            }
        }
        most
    }

    fn tone(pitch: f32, phase: f32, size: f32) -> impl Fn(u32) -> f32 {
        move |n| size * (TAU * (pitch * (n % 48_000) as f32 / 48_000.0 + phase)).sin()
    }

    #[test]
    fn what_is_quiet_comes_through_as_it_was() {
        let sound = tone(440.0, 0.0, 0.8);
        let heard = limited(&sound, 9_600);
        let late = AHEAD as u32;
        for n in late..9_600 {
            assert_eq!(
                heard[n as usize].to_bits(),
                sound(n - late).to_bits(),
                "{n}"
            );
        }
    }

    /// A tone of a quarter of the rate has its peaks between the samples: each of those is 3 dB
    /// lower than the sound.
    #[test]
    fn a_peak_between_the_samples_counts() {
        let heard = limited(tone(12_000.0, 0.125, 1.0), 9_600);
        let samples = heard[4_800..].iter().fold(0.0_f32, |m, x| m.max(x.abs()));
        assert!((samples - CEILING / 2_f32.sqrt()).abs() < 0.01, "{samples}");
    }

    /// Whatever comes, it stays under the ceiling, and how it gets there is not heard as a step.
    #[test]
    fn nothing_gets_past_the_ceiling() {
        let mut seed = 5_u32;
        let mut any = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) as f32 / 65_535.0
        };
        for _ in 0..24 {
            let (pitch, phase, size) = (40.0 + any() * 9_000.0, any(), 1.0 + any() * 3.0);
            let (from, over) = ((any() * 5_000.0) as u32, 200 + (any() * 5_000.0) as u32);
            let sound = tone(pitch, phase, size);
            let bursts = |n: u32| {
                if (from..from + over).contains(&n) {
                    sound(n)
                } else {
                    sound(n) * 0.2
                }
            };
            let heard = limited(bursts, 14_400);
            let peak = true_peak(&heard);
            // The filter of the standard is up to 0.4 dB off near the top of what is heard.
            assert!(peak < CEILING * 1.03, "{pitch} Hz at {size}: {peak}");
            assert!(heard.iter().all(|x| x.is_finite()));
        }
    }

    #[test]
    fn it_lets_go_again() {
        let sound = |n: u32| {
            if n < 4_800 {
                tone(300.0, 0.0, 3.0)(n)
            } else {
                tone(300.0, 0.0, 0.5)(n)
            }
        };
        let heard = limited(sound, 72_000);
        // Slowly, or each peak of a loud song would be bent by itself. After 50 ms of the 80 that
        // two thirds take it is on its way from 0.3 to 1.
        let on_its_way = heard[7_200..7_360].iter().fold(0.0_f32, |m, x| m.max(*x)) / 0.5;
        assert!((0.55..0.7).contains(&on_its_way), "{on_its_way}");
        let late = AHEAD as u32;
        assert_eq!(heard[71_000].to_bits(), sound(71_000 - late).to_bits());
    }
}
