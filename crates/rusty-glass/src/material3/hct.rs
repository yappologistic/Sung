// Follows material-color-utilities
// (https://github.com/material-foundation/material-color-utilities), Copyright 2021-2023 Google
// LLC, under the Apache License, Version 2.0: LICENSES/Apache-2.0.txt. Changed: written anew in
// Rust, and cut down to what a scheme here needs. THIRD_PARTY_NOTICES.md has the details.
// SPDX-License-Identifier: MIT AND Apache-2.0

//! Material's colour space: CAM16 hue and chroma over CIE L* tone.
//!
//! Tone is L*, so a difference in tone is a contrast, whatever the hue. The formulas are those of
//! CAM16 (Li et al., "Comprehensive color solutions: CAM16, CAT16, and CAM16-UCS", 2017) under the
//! viewing conditions Material measures in, and the results are checked against
//! material-color-utilities (<https://github.com/material-foundation/material-color-utilities>).
//!
//! That library passes every colour through eight bits a channel, also half way through a
//! calculation, and some of its tones follow from the rounding. So it is done here as well.

#![expect(
    clippy::many_single_char_names,
    reason = "the letters are the ones CAM16 and CIE L*a*b* are published with"
)]

use std::f64::consts::PI;
use std::sync::LazyLock;

use rune::Color;
use rune::color::srgb_encode;

/// Red, green and blue as encoded sRGB in eight bits.
pub(crate) type Rgb = [u8; 3];

/// A colour as hue, chroma and tone.
///
/// ```
/// use rune::Color;
/// use rusty_glass::material3::Hct;
///
/// let violet = Hct::of(Color::srgb(0x0067_50a4));
/// assert!((violet.tone - 40.0).abs() < 0.5);
/// // The same hue, much lighter. White on black is a tone of 100 on one of 0.
/// let pale = Hct { tone: 90.0, ..violet }.color();
/// assert!((Hct::of(pale).tone - 90.0).abs() < 0.5);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hct {
    /// CAM16 hue in degrees, from 0 up to 360.
    pub hue: f64,
    /// CAM16 chroma. sRGB reaches about 113, in red.
    pub chroma: f64,
    /// CIE L*, from 0 for black to 100 for white.
    pub tone: f64,
}

impl Hct {
    /// Measures a colour, rounded to eight bits a channel. Its opacity is not looked at.
    pub fn of(color: Color) -> Self {
        measure(eight_bits(color))
    }

    /// The colour with this hue and tone whose chroma comes closest without passing it. Few hues
    /// have a high chroma at tones near black and white, and sRGB cannot show what it does not
    /// hold: the chroma of the result can be much lower.
    pub fn color(self) -> Color {
        paint(solve(self.hue, self.chroma, self.tone))
    }
}

/// One hue and chroma at any tone, the ramp that Material takes the colours of a role from.
///
/// ```
/// use rune::Color;
/// use rusty_glass::material3::TonalPalette;
///
/// let violet = TonalPalette::of(Color::srgb(0x0067_50a4));
/// let (fill, ink) = (violet.tone(90.0), violet.tone(10.0));
/// assert!(fill.g > ink.g);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TonalPalette {
    /// CAM16 hue in degrees.
    pub hue: f64,
    /// CAM16 chroma.
    pub chroma: f64,
}

impl TonalPalette {
    /// The palette with the hue and chroma of `color`.
    pub fn of(color: Color) -> Self {
        let Hct { hue, chroma, .. } = Hct::of(color);
        Self { hue, chroma }
    }

    /// Its colour at `tone`, from 0 for black to 100 for white.
    pub fn tone(self, tone: f64) -> Color {
        paint(self.at(tone))
    }

    pub(crate) const fn new(hue: f64, chroma: f64) -> Self {
        Self { hue, chroma }
    }

    pub(crate) fn at(self, tone: f64) -> Rgb {
        solve(self.hue, self.chroma, tone)
    }
}

/// A colour as the renderer takes it.
pub(crate) fn paint([r, g, b]: Rgb) -> Color {
    Color::srgb_u8(r, g, b)
}

/// Channels outside of 0 to 1 are cut off, and what is no number is 0.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a rounded channel is between 0 and 255"
)]
pub(crate) fn eight_bits(color: Color) -> Rgb {
    [color.r, color.g, color.b].map(|v| (srgb_encode(v.clamp(0.0, 1.0)) * 255.0).round() as u8)
}

/// `degrees` brought into 0 up to 360.
pub(crate) fn turn(degrees: f64) -> f64 {
    degrees.rem_euclid(360.0)
}

fn linearized(v: u8) -> f64 {
    let v = f64::from(v) / 255.0;
    100.0
        * if v <= 0.040_449_936 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a rounded channel is between 0 and 255"
)]
fn delinearized(component: f64) -> u8 {
    let v = (component / 100.0).clamp(0.0, 1.0);
    let v = if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    };
    (v * 255.0).round() as u8
}

const LAB_E: f64 = 216.0 / 24389.0;
const LAB_K: f64 = 24389.0 / 27.0;

fn lab_f(t: f64) -> f64 {
    if t > LAB_E {
        t.cbrt()
    } else {
        (LAB_K * t + 16.0) / 116.0
    }
}

/// Relative luminance, 0 to 100, of a tone.
pub(crate) fn luminance_of(tone: f64) -> f64 {
    let f = (tone + 16.0) / 116.0;
    let cubed = f * f * f;
    100.0
        * if cubed > LAB_E {
            cubed
        } else {
            (116.0 * f - 16.0) / LAB_K
        }
}

/// The tone of a relative luminance from 0 to 100.
pub(crate) fn tone_from(luminance: f64) -> f64 {
    116.0 * lab_f(luminance / 100.0) - 16.0
}

/// What CAM16 needs to know of the surroundings: a D65 white point, a background of tone 50 and
/// an average surround (`viewing_conditions.ts`).
struct Viewing {
    white: f64,
    nbb: f64,
    n: f64,
    fl: f64,
    z: f64,
    discount: [f64; 3],
}

/// Impact of an average surround.
const SURROUND: f64 = 0.69;

const WHITE: [f64; 3] = [95.047, 100.0, 108.883];

static VIEWING: LazyLock<Viewing> = LazyLock::new(|| {
    let white = to_cam(WHITE);
    let background = luminance_of(50.0);
    let adapting = (200.0 / PI) * background / 100.0;
    let d = (1.0 - (1.0 / 3.6) * ((-adapting - 42.0) / 92.0).exp()).clamp(0.0, 1.0);
    let k = 1.0 / (5.0 * adapting + 1.0);
    let k4 = k.powi(4);
    let fl = k4 * adapting + 0.1 * (1.0 - k4) * (1.0 - k4) * (5.0 * adapting).cbrt();
    let n = background / 100.0;
    let nbb = 0.725 / n.powf(0.2);
    let discount = white.map(|w| d * (100.0 / w) + 1.0 - d);
    let [r, g, b] = white.map(|w| {
        let factor = (fl * (d * 100.0 + (1.0 - d) * w) / 100.0).powf(0.42);
        400.0 * factor / (factor + 27.13)
    });
    Viewing {
        white: (2.0 * r + g + 0.05 * b) * nbb,
        nbb,
        n,
        fl,
        z: 1.48 + n.sqrt(),
        discount,
    }
});

fn to_cam([x, y, z]: [f64; 3]) -> [f64; 3] {
    [
        0.401_288 * x + 0.650_173 * y - 0.051_461 * z,
        -0.250_268 * x + 1.204_414 * y + 0.045_854 * z,
        -0.002_079 * x + 0.048_952 * y + 0.953_127 * z,
    ]
}

/// What red, green and blue give to the luminance.
const LUMINANCE: [f64; 3] = [0.2126, 0.7152, 0.0722];

fn to_xyz([r, g, b]: [f64; 3]) -> [f64; 3] {
    let [red, green, blue] = LUMINANCE;
    [
        0.412_338_95 * r + 0.357_620_64 * g + 0.180_510_42 * b,
        red * r + green * g + blue * b,
        0.019_321_41 * r + 0.119_163_82 * g + 0.950_344_78 * b,
    ]
}

fn unadapt(adapted: f64) -> f64 {
    let magnitude = adapted.abs();
    let base = (27.13 * magnitude / (400.0 - magnitude)).max(0.0);
    base.powf(1.0 / 0.42).copysign(adapted)
}

/// How strongly CAM16 sees the hue, `hue` in radians.
fn eccentricity(hue: f64) -> f64 {
    0.25 * ((hue + 2.0).cos() + 3.8) * (50000.0 / 13.0) * VIEWING.nbb
}

/// The colour with this hue, in radians, and chroma whose luminance is `y`, or nothing when sRGB
/// cannot hold it. Newton's method on lightness.
fn at_luminance(hue: f64, chroma: f64, y: f64) -> Option<Rgb> {
    let view = &*VIEWING;
    let mut j = y.sqrt() * 11.0;
    let inner = 1.0 / (1.64 - 0.29_f64.powf(view.n)).powf(0.73);
    let p1 = eccentricity(hue);
    let (sin, cos) = hue.sin_cos();
    for round in 0..5 {
        let lightness = j / 100.0;
        let alpha = if j > 0.0 {
            chroma / lightness.sqrt()
        } else {
            0.0
        };
        let t = (alpha * inner).powf(1.0 / 0.9);
        let p2 = view.white * lightness.powf(1.0 / SURROUND / view.z) / view.nbb;
        let gamma = 23.0 * (p2 + 0.305) * t / (23.0 * p1 + 11.0 * t * cos + 108.0 * t * sin);
        let (a, b) = (gamma * cos, gamma * sin);
        let r = unadapt((460.0 * p2 + 451.0 * a + 288.0 * b) / 1403.0);
        let g = unadapt((460.0 * p2 - 891.0 * a - 261.0 * b) / 1403.0);
        let bl = unadapt((460.0 * p2 - 220.0 * a - 6300.0 * b) / 1403.0);
        // The response, still with the light of the surroundings in it, to linear sRGB at once.
        let red = 1_373.219_870_959_423 * r - 1_100.425_119_075_482 * g - 7.278_681_089_101 * bl;
        let green = -271.815_969_077_903 * r + 559.658_046_594_073 * g - 32.460_474_827_912 * bl;
        let blue = 1.962_289_959_967 * r - 57.173_814_538_844 * g + 308.723_319_781_239 * bl;
        if red < 0.0 || green < 0.0 || blue < 0.0 {
            return None;
        }
        let [_, reached, _] = to_xyz([red, green, blue]);
        if reached <= 0.0 {
            return None;
        }
        if round == 4 || (reached - y).abs() < 0.002 {
            let fits = red <= 100.01 && green <= 100.01 && blue <= 100.01;
            return fits.then(|| [red, green, blue].map(delinearized));
        }
        j -= (reached - y) * j / (2.0 * reached);
    }
    None
}

/// CIE L* of a colour, on the scale of tone.
pub(crate) fn tone_of(rgb: Rgb) -> f64 {
    let [_, y, _] = to_xyz(rgb.map(linearized));
    tone_from(y)
}

/// How the eye answers to a linear colour, in red, green and blue.
fn response(linear: [f64; 3]) -> [f64; 3] {
    let view = &*VIEWING;
    let [x, y, z] = to_cam(to_xyz(linear));
    let [dx, dy, dz] = view.discount;
    [x * dx, y * dy, z * dz].map(|component: f64| {
        let af = (view.fl * component.abs() / 100.0).powf(0.42);
        (400.0 * af / (af + 27.13)).copysign(component)
    })
}

/// How far a response is from grey toward red and toward yellow.
fn opponents([r, g, b]: [f64; 3]) -> [f64; 2] {
    [(11.0 * r - 12.0 * g + b) / 11.0, (r + g - 2.0 * b) / 9.0]
}

/// CAM16 hue of a linear colour, in radians.
fn hue_of(linear: [f64; 3]) -> f64 {
    let [a, b] = opponents(response(linear));
    b.atan2(a)
}

pub(crate) fn measure(rgb: Rgb) -> Hct {
    let view = &*VIEWING;
    let [r, g, b] = response(rgb.map(linearized));
    let [a, bb] = opponents([r, g, b]);
    let u = (20.0 * r + 20.0 * g + 21.0 * b) / 20.0;
    let p2 = (40.0 * r + 20.0 * g + b) / 20.0;
    let hue = turn(bb.atan2(a).to_degrees());
    let j = 100.0 * (p2 * view.nbb / view.white).powf(SURROUND * view.z);
    let prime = if hue < 20.14 { hue + 360.0 } else { hue };
    let t = eccentricity(prime.to_radians()) * a.hypot(bb) / (u + 0.305);
    let alpha = t.powf(0.9) * (1.64 - 0.29_f64.powf(view.n)).powf(0.73);
    Hct {
        hue,
        chroma: alpha * (j / 100.0).sqrt(),
        tone: tone_of(rgb),
    }
}

/// The sRGB colour of this hue and tone with this chroma, or with the most there is below it. A
/// number that is none counts as 0.
pub(crate) fn solve(hue: f64, chroma: f64, tone: f64) -> Rgb {
    let tone = tone.clamp(0.0, 100.0);
    let y = luminance_of(tone);
    let grey = [delinearized(y); 3];
    if !(hue.is_finite() && chroma >= 0.0001 && (0.0001..=99.9999).contains(&tone)) {
        return grey;
    }
    let hue = turn(hue).to_radians();
    at_luminance(hue, chroma, y).unwrap_or_else(|| at_edge(hue, y).unwrap_or(grey))
}

/// The colour with this hue, in radians, on the edge of what sRGB holds at luminance `y`.
///
/// The colours of one luminance are a slice of the cube of linear red, green and blue, and the
/// hues lie around its edge in order. So the two corners that have the hue between them are looked
/// for, and then the place on the line from one to the other.
fn at_edge(hue: f64, y: f64) -> Option<Rgb> {
    let ahead = |of: f64, from: f64| (of - from).rem_euclid(2.0 * PI);
    let corners = corners(y).map(|corner| Some((corner?, hue_of(corner?))));
    let corners = || corners.iter().flatten().copied();
    let (mut left, _) = corners().min_by(|a, b| ahead(hue, a.1).total_cmp(&ahead(hue, b.1)))?;
    let (mut right, _) = corners().min_by(|a, b| ahead(a.1, hue).total_cmp(&ahead(b.1, hue)))?;
    let (mut left_hue, mut middle) = (hue_of(left), left);
    // After this many halvings what is left is far finer than eight bits.
    for _ in 0..24 {
        middle = between(left, right);
        let middle_hue = hue_of(middle);
        if ahead(hue, left_hue) < ahead(middle_hue, left_hue) {
            right = middle;
        } else {
            (left, left_hue) = (middle, middle_hue);
        }
    }
    Some(middle.map(delinearized))
}

fn between([r, g, b]: [f64; 3], [r2, g2, b2]: [f64; 3]) -> [f64; 3] {
    [
        f64::midpoint(r, r2),
        f64::midpoint(g, g2),
        f64::midpoint(b, b2),
    ]
}

/// Where the plane of luminance `y` cuts the twelve edges of the cube.
fn corners(y: f64) -> [Option<[f64; 3]>; 12] {
    let [red, green, blue] = LUMINANCE;
    let ends = [[0.0, 0.0], [0.0, 100.0], [100.0, 0.0], [100.0, 100.0]];
    let inside = |v: f64| (0.0..=100.0).contains(&v).then_some(v);
    let along = |weight: f64, others: f64| inside((y - others) / weight);
    let [a, b, c, d] = ends.map(|[g, b]| along(red, g * green + b * blue).map(|r| [r, g, b]));
    let [e, f, g, h] = ends.map(|[r, b]| along(green, r * red + b * blue).map(|g| [r, g, b]));
    let [i, j, k, l] = ends.map(|[r, g]| along(blue, r * red + g * green).map(|b| [r, g, b]));
    [a, b, c, d, e, f, g, h, i, j, k, l]
}

/// How warm a colour is, by its hue and chroma in CIE L*a*b*. Only differences between two of them
/// mean anything (`temperature_cache.ts`, after Ou, Woodcock and Wright, 2004).
pub(crate) fn warmth(rgb: Rgb) -> f64 {
    let [x, y, z] = to_xyz(rgb.map(linearized));
    let [white_x, white_y, white_z] = WHITE;
    let a = 500.0 * (lab_f(x / white_x) - lab_f(y / white_y));
    let b = 200.0 * (lab_f(y / white_y) - lab_f(z / white_z));
    let hue = b.atan2(a).to_degrees();
    0.02 * a.hypot(b).powf(1.07) * (hue - 50.0).to_radians().cos()
}
