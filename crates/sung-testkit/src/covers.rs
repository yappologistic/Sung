//! Covers, drawn by code.
//!
//! An address `cover:7` names the seventh design. The answer is a whole BMP file, because the
//! interface decodes what the engine hands it and that path is worth exercising.

use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

use parking_lot::Mutex;
use sung_model::Art;

/// How many designs there are before they repeat.
pub const DESIGNS: usize = 12;

/// The address of design `n`.
pub fn art(n: usize) -> Art {
    Art(format!("cover:{n}").into())
}

/// The picture behind an address made by [`art`], `side` pixels square, or `None` for any other
/// address.
pub fn bytes(art: &Art, side: u16) -> Option<Arc<[u8]>> {
    let n: usize = art.0.strip_prefix("cover:")?.parse().ok()?;
    let drawn = Arc::clone(DRAWN.lock().entry((n % DESIGNS, side)).or_default());
    // Whoever wants the same one waits for it, and the others are drawn meanwhile.
    let bytes = drawn.get_or_init(|| bitmap(side, |x, y| pixel(n, x, y)).into());
    Some(Arc::clone(bytes))
}

type Drawn = BTreeMap<(usize, u16), Arc<OnceLock<Arc<[u8]>>>>;

/// What was drawn already: a test opens a hundred windows with the same covers, and in a debug
/// build one takes longer to draw than the window.
static DRAWN: Mutex<Drawn> = Mutex::new(BTreeMap::new());

type Colour = [f32; 3];

/// The ground, its shade and the figure of each design.
const INKS: [[Colour; 3]; DESIGNS] = [
    [[0.13, 0.27, 0.36], [0.05, 0.12, 0.2], [0.93, 0.74, 0.42]],
    [[0.86, 0.45, 0.33], [0.62, 0.22, 0.24], [0.98, 0.9, 0.8]],
    [[0.2, 0.22, 0.2], [0.09, 0.1, 0.1], [0.62, 0.76, 0.6]],
    [[0.56, 0.71, 0.83], [0.27, 0.42, 0.6], [0.97, 0.97, 0.95]],
    [[0.44, 0.24, 0.45], [0.2, 0.1, 0.27], [0.95, 0.56, 0.5]],
    [[0.9, 0.8, 0.6], [0.78, 0.6, 0.36], [0.24, 0.2, 0.2]],
    [[0.1, 0.1, 0.12], [0.03, 0.03, 0.05], [0.82, 0.2, 0.22]],
    [[0.32, 0.5, 0.36], [0.13, 0.28, 0.22], [0.95, 0.88, 0.62]],
    [[0.93, 0.93, 0.9], [0.8, 0.8, 0.78], [0.12, 0.3, 0.66]],
    [[0.18, 0.16, 0.42], [0.07, 0.05, 0.2], [0.42, 0.8, 0.86]],
    [[0.78, 0.33, 0.45], [0.5, 0.15, 0.32], [0.98, 0.8, 0.52]],
    [[0.4, 0.42, 0.46], [0.2, 0.22, 0.26], [0.9, 0.9, 0.92]],
];

/// The colour of design `n` at a point of the unit square.
fn pixel(n: usize, x: f32, y: f32) -> Colour {
    let [ground, shade, figure] = INKS.get(n % DESIGNS).copied().unwrap_or_default();
    let ground = mix(ground, shade, (x * 0.35 + y * 0.75).min(1.0));
    let (dx, dy) = (x - 0.5, y - 0.5);
    let far = dx.hypot(dy);
    let edge = |distance: f32| (0.5 - distance * 220.0).clamp(0.0, 1.0);
    let cover = match n % DESIGNS {
        // A low sun over water, broken into bars.
        0 => {
            let sun = edge((x - 0.62).hypot(y - 0.42) - 0.2);
            let gap = if y > 0.44 {
                edge(0.018 - (y * 14.0).fract() / 14.0)
            } else {
                0.0
            };
            sun * (1.0 - gap)
        }
        // A folded sheet.
        1 => edge(dx.abs() + dy.abs() - 0.3) * if dx < dy { 1.0 } else { 0.72 },
        // Rings.
        2 => edge((far - 0.3).abs() - 0.012)
            .max(edge((far - 0.2).abs() - 0.012))
            .max(edge(far - 0.08)),
        // Hills.
        3 => edge(0.62 + 0.09 * (x * 7.0).sin() - y),
        // Two discs, one behind the other.
        4 => edge((x - 0.38).hypot(y - 0.56) - 0.2)
            .max(0.45 * edge((x - 0.62).hypot(y - 0.44) - 0.24)),
        // A tower.
        5 => edge((x - 0.52).abs() - 0.07 - (y - 0.3) * 0.12).min(edge(0.22 - y)),
        // A slash.
        6 => edge((x + y - 1.0).abs() - 0.09),
        // A leaf.
        7 => edge((x - 0.3).hypot(y - 0.5) - 0.38).min(edge((x - 0.7).hypot(y - 0.5) - 0.38)),
        // A square in a corner.
        8 => edge((x - 0.36).abs().max((y - 0.64).abs()) - 0.18),
        // Waves.
        9 => edge(((y + 0.05 * (x * 12.0).sin()) * 9.0 % 1.0 - 0.5).abs() / 9.0 - 0.014),
        // Petals.
        10 => edge(far - 0.2 - 0.12 * (5.0 * dy.atan2(dx)).cos()),
        // Steps.
        _ => edge((1.0 - y) - ((x * 5.0).floor() + 1.0) * 0.14),
    };
    mix(ground, figure, cover)
}

fn mix(ground: Colour, figure: Colour, cover: f32) -> Colour {
    let mut out = ground;
    for (channel, to) in out.iter_mut().zip(figure) {
        *channel += (to - *channel) * cover;
    }
    out
}

/// A 24-bit BMP file. Its rows run from the bottom up and are padded to four bytes.
fn bitmap(side: u16, colour: impl Fn(f32, f32) -> Colour) -> Vec<u8> {
    let row = (usize::from(side) * 3).next_multiple_of(4);
    let size = u32::from(side) * u32::try_from(row).unwrap_or(0) + 54;
    let mut out = Vec::with_capacity(row * usize::from(side) + 54);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&54_u32.to_le_bytes());
    out.extend_from_slice(&40_u32.to_le_bytes());
    out.extend_from_slice(&u32::from(side).to_le_bytes());
    out.extend_from_slice(&u32::from(side).to_le_bytes());
    // One plane, 24 bits a pixel, uncompressed; the rest of the header may stay zero.
    out.extend_from_slice(&[1, 0, 24, 0]);
    out.extend_from_slice(&[0; 24]);
    let at = |i: u16| (f32::from(i) + 0.5) / f32::from(side.max(1));
    for y in (0..side).rev() {
        for x in 0..side {
            let [r, g, b] = colour(at(x), at(y));
            out.extend([b, g, r].map(byte));
        }
        out.resize(54 + row * usize::from(side - y), 0);
    }
    out
}

fn byte(v: f32) -> u8 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to a byte"
    )]
    let byte = (v * 255.0).round().clamp(0.0, 255.0) as u8;
    byte
}
