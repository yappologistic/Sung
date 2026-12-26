//! Contrast between two colours, by the WCAG 2.2 formula.

use rune::Color;
use rune::color::{srgb_decode, srgb_encode};

/// Text under 24 px, or under 19 px bold, against what it sits on (WCAG 2.2, 1.4.3).
pub const TEXT: f32 = 4.5;

/// Larger text, and the parts of a control that say what it is (WCAG 2.2, 1.4.3 and 1.4.11).
pub const LARGE: f32 = 3.0;

/// Relative luminance from 0 to 1. A [`Color`] is linear light already. Transparency is ignored.
pub fn luminance(c: Color) -> f32 {
    0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b
}

/// The ratio between two opaque colours, from 1 to 21, whichever is lighter.
pub fn ratio(a: Color, b: Color) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// `top` laid over the opaque `under`, blended in encoded sRGB as the renderer does.
pub fn over(top: Color, under: Color) -> Color {
    let mix = |t: f32, u: f32| srgb_decode(srgb_encode(t) * top.a + srgb_encode(u) * (1.0 - top.a));
    Color {
        r: mix(top.r, under.r),
        g: mix(top.g, under.g),
        b: mix(top.b, under.b),
        a: 1.0,
    }
}

/// Black or white, whichever is further from `colour`.
pub fn pole(colour: Color) -> Color {
    if ratio(colour, Color::BLACK) > ratio(colour, Color::WHITE) {
        Color::BLACK
    } else {
        Color::WHITE
    }
}
