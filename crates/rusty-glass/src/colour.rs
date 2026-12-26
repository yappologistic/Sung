//! Encoded sRGB arithmetic.
//!
//! Glass mixes its tone in encoded values, not in linear light. A mix of encoded values with
//! weight `d` always lands between `d * tone` and `d * tone + 1 - d`, whatever is behind it, so
//! the darkest and lightest outcome are known before anything is drawn. `rune::Color` is linear.

use rune::Color;

/// Red, green and blue as encoded sRGB, 0 to 1.
pub(crate) type Encoded = [f32; 3];

/// Relative luminance at which black and white ink have the same contrast, 4.58 to 1:
/// `sqrt(1.05 * 0.05) - 0.05`, from the contrast formula in WCAG 2.2.
pub(crate) const EVEN: f32 = 0.179;

fn encode_channel(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

fn decode_channel(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.040_45 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

pub(crate) fn encode(colour: Color) -> Encoded {
    [colour.r, colour.g, colour.b].map(encode_channel)
}

pub(crate) fn decode(encoded: Encoded) -> Color {
    let [r, g, b] = encoded.map(decode_channel);
    Color { r, g, b, a: 1.0 }
}

/// WCAG relative luminance.
pub(crate) fn luminance(encoded: Encoded) -> f32 {
    let [r, g, b] = encoded.map(decode_channel);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// WCAG contrast ratio of two opaque colours, 1 to 21.
pub(crate) fn contrast(a: Encoded, b: Encoded) -> f32 {
    let (a, b) = (luminance(a) + 0.05, luminance(b) + 0.05);
    a.max(b) / a.min(b)
}

pub(crate) fn mix(a: Encoded, b: Encoded, t: f32) -> Encoded {
    let [ar, ag, ab] = a;
    let [br, bg, bb] = b;
    [ar + (br - ar) * t, ag + (bg - ag) * t, ab + (bb - ab) * t]
}

/// Black or white, whichever reads better on `ground`.
pub(crate) fn pole(ground: Encoded) -> Encoded {
    if luminance(ground) > EVEN {
        [0.0; 3]
    } else {
        [1.0; 3]
    }
}
