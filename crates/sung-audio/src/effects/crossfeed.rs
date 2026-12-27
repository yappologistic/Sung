//! Each ear hears a little of what the other one hears, as from two loudspeakers: later, and only
//! the low tones of it, for the head is in the way of the others.
//!
//! The circuit is B. Bauer's (*Stereophonic Earphones and Binaural Loudspeakers*, JAES 1961) as
//! S. Linkwitz simplified it, with the two first order filters and the values of
//! [bs2b](https://bs2b.sourceforge.net/): a low pass for the other ear, and its counterpart for
//! the own one, so that a voice in the middle keeps its colour.

use std::f64::consts::TAU;

use super::Crossfeed as Much;
use super::biquad::Pair;
use crate::RATE;

/// Above this the head keeps the sound from the other ear, in hertz.
const CUT: f64 = 700.0;

#[derive(Debug)]
pub(super) struct Crossfeed {
    /// For the other ear: the factor for what comes in, and for what was there.
    low: [f64; 2],
    /// For the own ear: for what comes in, for what came in before, and for what was there.
    high: [f64; 3],
    lows: Pair,
    highs: Pair,
    before: Pair,
    /// So that a voice in the middle is as loud as it was.
    all: f64,
}

/// How much quieter the other loudspeaker is at low tones, in decibels.
fn level(much: Much) -> f64 {
    match much {
        Much::Off | Much::Light => 9.5,
        Much::Wide => 4.5,
    }
}

impl Crossfeed {
    pub(super) fn new(much: Much) -> Self {
        let level = level(much);
        let low = 10_f64.powf((-level * 5.0 / 6.0 - 3.0) / 20.0);
        let high = 1.0 - 10_f64.powf((level / 6.0 - 3.0) / 20.0);
        // Where the second filter has to begin for the two to meet.
        let steps = ((-level * 5.0 / 6.0 - 3.0) - 20.0 * high.log10()) / 12.0;
        let keeps = |pitch: f64| (-TAU * pitch / f64::from(RATE)).exp();
        let (x, y) = (keeps(CUT), keeps(CUT * 2_f64.powf(steps)));
        Self {
            low: [low * (1.0 - x), x],
            high: [1.0 - high * (1.0 - y), -y, y],
            lows: [0.0; 2],
            highs: [0.0; 2],
            before: [0.0; 2],
            all: 1.0 / (1.0 - high + low),
        }
    }

    #[inline]
    pub(super) fn next(&mut self, x: Pair) -> Pair {
        let [in_low, keep_low] = self.low;
        let [in_high, before, keep_high] = self.high;
        self.lows = [
            in_low * x[0] + keep_low * self.lows[0],
            in_low * x[1] + keep_low * self.lows[1],
        ];
        self.highs = [
            in_high * x[0] + before * self.before[0] + keep_high * self.highs[0],
            in_high * x[1] + before * self.before[1] + keep_high * self.highs[1],
        ];
        self.before = x;
        [
            (self.highs[0] + self.lows[1]) * self.all,
            (self.highs[1] + self.lows[0]) * self.all,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::super::biquad::tests::gain_of;
    use super::*;

    /// How much of the left channel comes to each ear.
    fn heard(much: Much, pitch: f64) -> [f64; 2] {
        [0, 1].map(|ear| {
            let mut crossfeed = Crossfeed::new(much);
            gain_of(pitch, |x| {
                let y = crossfeed.next([x[0], 0.0]);
                [y[ear], 0.0]
            })
        })
    }

    #[test]
    fn the_other_ear_hears_the_low_tones_only() {
        for (much, apart) in [(Much::Light, 9.5), (Much::Wide, 4.5)] {
            let [own, other] = heard(much, 40.0);
            assert!((own - other - apart).abs() < 0.5, "{much:?}: {own} {other}");
            let [own, other] = heard(much, 10_000.0);
            assert!(own - other > 20.0, "{much:?}: {own} {other}");
        }
        let much = |much| heard(much, 200.0)[1];
        assert!(much(Much::Wide) > much(Much::Light) + 3.0);
    }

    #[test]
    fn a_voice_in_the_middle_keeps_its_colour() {
        for much in [Much::Light, Much::Wide] {
            for pitch in [40.0, 200.0, 700.0, 2_000.0, 10_000.0] {
                let mut crossfeed = Crossfeed::new(much);
                let heard = gain_of(pitch, |x| crossfeed.next(x));
                assert!(heard.abs() < 2.0, "{much:?} at {pitch}: {heard}");
            }
        }
    }
}
