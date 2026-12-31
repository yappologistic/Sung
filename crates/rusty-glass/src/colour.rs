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

/// `clamp` lets through what is no number, and `max` makes it 0.
fn channel(v: f32) -> f32 {
    v.clamp(0.0, 1.0).max(0.0)
}

fn encode_channel(v: f32) -> f32 {
    let v = channel(v);
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

fn decode_channel(v: f32) -> f32 {
    let v = channel(v);
    if v <= 0.040_45 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// Every value of eight bits, decoded.
pub(crate) fn decoded() -> [f32; 256] {
    let mut value = 0_u16;
    [(); 256].map(|()| {
        let light = decode_channel(f32::from(value) / 255.0);
        value += 1;
        light
    })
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

#[cfg(test)]
mod tests {
    use super::*;

    /// All of the eight bits come back, in their order, and what is no colour is one of the ends.
    #[test]
    fn every_value_comes_back() {
        let light = decoded();
        assert!(light.is_sorted_by(|a, b| a < b));
        for (value, light) in (0_u8..=255).zip(light) {
            let back = encode_channel(light) * 255.0;
            assert!((back - f32::from(value)).abs() < 1e-2, "{value} is {back}");
        }
        for turn in [encode_channel, decode_channel] {
            let ends = [f32::NAN, f32::NEG_INFINITY, -1.0, 7.0, f32::INFINITY].map(turn);
            assert_eq!(ends.map(f32::round), [0.0, 0.0, 0.0, 1.0, 1.0]);
            assert!(ends.iter().all(|v| (0.0..=1.0).contains(v)), "{ends:?}");
        }
    }
}
