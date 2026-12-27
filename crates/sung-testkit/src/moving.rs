//! Sound for the visualiser, a cover that moves and the video of a song, all made up.

use std::time::Duration;

use sung_model::{BANDS, Bands, Frame, Showing};

/// How large the frames are, in pixels.
const SIDE: u16 = 160;
/// How many frames there are before they repeat.
const FRAMES: u16 = 48;
/// How large the pictures of the video are, in pixels.
const SCREEN: [u16; 2] = [480, 270];
/// How long each of them is on.
const ON: Duration = Duration::from_millis(40);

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

/// What the video of a made up song shows at a moment: hills that go by under an evening sky, 25
/// pictures a second.
pub fn showing(at: Duration) -> Showing {
    let number = u64::try_from(at.as_nanos() / ON.as_nanos()).unwrap_or_default();
    let starts = ON * u32::try_from(number).unwrap_or(u32::MAX);
    let gone = starts.as_secs_f32();
    let [width, height] = SCREEN;
    let mut pixels = Vec::with_capacity(usize::from(width) * usize::from(height) * 4);
    let hill = |x: f32, far: f32| {
        let along = x * 5.0 * far + gone * 0.4 * far;
        0.86 - 0.24 / far + 0.06 * along.sin() + 0.035 * (along * 2.3 + far).sin()
    };
    for y in 0..height {
        let down = f32::from(y) / f32::from(height);
        for x in 0..width {
            let x = f32::from(x) / f32::from(width);
            let sun = ((x - 0.68) * 16.0 / 9.0).hypot(down - 0.42);
            let colour = if down > hill(x, 2.4) {
                [22.0, 26.0, 48.0]
            } else if down > hill(x, 1.5) {
                [52.0, 44.0, 82.0]
            } else if down > hill(x, 1.0) {
                [104.0, 66.0, 108.0]
            } else if sun < 0.1 {
                [255.0, 226.0, 168.0]
            } else {
                let glow = (1.0 - sun).clamp(0.0, 1.0);
                [70.0 + 165.0 * glow, 70.0 + 70.0 * glow, 130.0 - 10.0 * glow]
            };
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "colours are from 0 to 255"
            )]
            pixels.extend(colour.map(|part: f32| part as u8));
            pixels.push(255);
        }
    }
    Showing {
        frame: Frame {
            number,
            width: width.into(),
            height: height.into(),
            pixels: pixels.into(),
        },
        at: starts,
        is_right: true,
        next: Some(starts + ON),
    }
}
