//! The wave of the seek bar as high as the music is loud, for who chose that.
//!
//! By itself the wave stands still and has one height, and a song that plays costs nothing between
//! one second and the next. This is the other way: the height follows the sound on a spring. It is
//! worked out while a song plays, the wave is seen and nobody asked for less movement.

use std::cell::Cell;

use rune::{Tx, WakeKey};
use sung_model::{BANDS, Status};
use sung_theme::motion;
use sung_ui::Swell;

use crate::App;
use crate::ring::Pose;

/// The height of the wave where next to nothing is heard, and where it is as loud as it gets, in
/// points. In between is the height Material gives it, 3.
const HEIGHTS: [f32; 2] = [0.8, 7.0];
/// What all bands have in common in a song that is loud: they are never all full at once.
const FULL: f32 = 0.55;
/// Between two pictures of the wave.
const STEP: f64 = 1.0 / 60.0;
/// A longer wait than this was no pause between two pictures, and nothing is made up for it.
const LONGEST: f64 = 0.1;

/// The wave, as it is now.
#[derive(Debug, Default)]
pub(crate) struct Swelling {
    swell: Swell,
    pose: Pose,
    /// Whether a seek bar has it, as last drawn.
    pub(crate) seen: Cell<bool>,
    /// When it was moved on last, while it moves.
    last: Option<f64>,
}

/// How loud this sound is, from 0 to 1.
pub(crate) fn loudness(bands: &[f32; BANDS]) -> f32 {
    #[expect(clippy::cast_precision_loss, reason = "36 of them")]
    let mean = bands.iter().sum::<f32>() / BANDS as f32;
    if mean.is_finite() {
        (mean / FULL).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// How high the wave is to be for this sound.
fn height(bands: &[f32; BANDS]) -> f32 {
    HEIGHTS[0] + (HEIGHTS[1] - HEIGHTS[0]) * loudness(bands)
}

impl App {
    /// The height a seek bar's wave is to follow, if it is to follow any.
    pub(crate) fn swell(&self) -> Option<&Swell> {
        let on = self.now.settings.stage.lively_wave && !self.rests();
        self.swelling.seen.set(on || self.swelling.seen.get());
        on.then_some(&self.swelling.swell)
    }

    /// Moves the wave on.
    pub(crate) fn wave(&mut self, clock: f64, key: WakeKey, tx: &mut Tx) {
        let on = self.now.settings.stage.lively_wave && !self.rests();
        if !on || !self.swelling.seen.get() || !tx.window_visible() {
            self.swelling.last = None;
            return;
        }
        let plays = self.now.player.status == Status::Playing;
        let to = if plays {
            height(&self.engine.bands())
        } else {
            0.0
        };
        let wave = &mut self.swelling;
        let passed = wave.last.map_or(0.0, |last| clock - last);
        #[expect(clippy::cast_possible_truncation, reason = "a tenth at most")]
        let passed = passed.clamp(0.0, LONGEST) as f32;
        let moves = wave.pose.go(motion::DEFAULT_SPATIAL, to, passed);
        wave.swell.set(wave.pose.at);
        if plays || moves {
            wave.last = Some(clock);
            tx.wake_after_key(key, std::time::Duration::from_secs_f64(STEP));
        } else {
            wave.last = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wave_is_flat_without_sound_and_never_leaves_its_room() {
        assert!(height(&[0.0; BANDS]) < 1.0);
        assert!(
            height(&[0.3; BANDS]) > 3.0,
            "music is as high as the wave at rest"
        );
        for bands in [[1.0; BANDS], [f32::INFINITY; BANDS], [f32::NAN; BANDS]] {
            let height = height(&bands);
            assert!((HEIGHTS[0]..=HEIGHTS[1]).contains(&height), "{height}");
        }
    }
}
