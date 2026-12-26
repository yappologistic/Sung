//! Sound for the visualiser and a cover that moves, both made up.

use std::time::Duration;

use sung_model::{BANDS, Bands, Frame};

/// How large the frames are, in pixels.
const SIDE: u16 = 160;
/// How many frames there are before they repeat.
const FRAMES: u16 = 48;

/// How strong each band is at a moment of a made up song: a beat twice a second in the low ones
/// and slow waves in the others. The same moment is always the same.
pub fn bands(at: Duration) -> Bands {
    let now = at.as_secs_f32();
    let beat = (1.0 - (now * 2.0).fract()).powi(2);
    let mut bands = [0.0; BANDS];
    let mut place = 0.0_f32;
    for band in &mut bands {
        let low = (1.0 - place * 4.0).max(0.0) * beat;
        let wave = (place * 9.0 + now * 1.7).sin() * (place * 23.0 - now * 2.9).sin();
        *band = (0.35 + 0.3 * wave - 0.25 * place + 0.6 * low).clamp(0.0, 1.0);
        place += 1.0 / 36.0;
    }
    bands
}

/// One frame of a cover that moves: two circles that go round each other.
pub fn frame(number: u64) -> Frame {
    let step = u16::try_from(number % u64::from(FRAMES)).unwrap_or_default();
    let turn = f32::from(step) / f32::from(FRAMES) * std::f32::consts::TAU;
    let mut pixels = Vec::with_capacity(usize::from(SIDE) * usize::from(SIDE) * 4);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let (x, y) = (
                f32::from(x) / f32::from(SIDE),
                f32::from(y) / f32::from(SIDE),
            );
            let (across, down) = (turn.cos() * 0.2, turn.sin() * 0.2);
            let is_in = |cx: f32, cy: f32| (x - cx).hypot(y - cy) < 0.2;
            pixels.extend_from_slice(if is_in(0.5 + across, 0.5 + down) {
                &[236, 190, 108, 255]
            } else if is_in(0.5 - across, 0.5 - down) {
                &[214, 106, 92, 255]
            } else {
                &[28, 52, 74, 255]
            });
        }
    }
    Frame {
        number,
        width: SIDE.into(),
        height: SIDE.into(),
        pixels: pixels.into(),
    }
}
