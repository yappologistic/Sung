//! The colours of a thing that has one of its own, such as a kind of music.
//!
//! A colour from outside knows nothing of the theme: it may be too light for the words on it, or
//! as loud as a warning. Only its hue and a part of its chroma are taken, and the tones are those
//! Material gives a container and what stands on it (M `/styles/color/roles`: 90 and 10 in light,
//! 30 and 90 in dark), so every one of them can be read and all of them belong together.

use rune::Color;

use crate::hct::{Rgb, measure, solve};
use crate::scheme::colour;

/// The colours of one such thing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tint {
    /// What it lies on.
    pub ground: Color,
    /// A shape on that, for the eye only.
    pub figure: Color,
    /// Words on either.
    pub ink: Color,
}

/// The least chroma of a colour that is one: beneath it is a grey, and stays that.
const GREY: f64 = 6.0;

impl Tint {
    /// The tint of `source`, which is `0xRRGGBB`.
    pub fn new(source: u32, dark: bool, high_contrast: bool) -> Self {
        Self::of(Rgb::from_u32(source), dark, high_contrast)
    }

    /// The same for a colour that was measured.
    pub fn of(source: Rgb, dark: bool, high_contrast: bool) -> Self {
        let from = measure(source);
        // Material's `primaryContainer` has 48 of a vivid colour and a figure on it may have more.
        let strength = |most: f64| {
            if from.chroma < GREY {
                from.chroma
            } else {
                from.chroma.clamp(24.0, most)
            }
        };
        let tone = |chroma: f64, tone: f64| colour(solve(from.hue, chroma, tone));
        // The figure goes as far towards the ink as words over both can bear.
        let (ground, figure, ink) = if dark {
            (26.0, 37.0, 92.0)
        } else {
            (90.0, 80.0, 12.0)
        };
        let ink = match (high_contrast, dark) {
            (true, true) => Color::WHITE,
            (true, false) => Color::BLACK,
            _ => tone(strength(32.0), ink),
        };
        Self {
            ground: tone(strength(40.0), ground),
            figure: tone(strength(60.0), figure),
            ink,
        }
    }
}
