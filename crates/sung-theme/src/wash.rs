//! The background of the now playing page: the cover, blurred until only its colours are left,
//! and held to a band of tones that text can be read on.
//!
//! The blur runs once per song over a few thousand pixels. The renderer
//! stretches the result over the window, so an unchanged page costs nothing per frame.

#![expect(
    clippy::unreadable_literal,
    reason = "a colour reads as its six hex digits"
)]

use rune::Color;
use rune::color::{srgb_decode, srgb_encode};

use crate::contrast::{self, luminance};
use crate::hct::{Rgb, measure};
use crate::{Theme, state};

/// The side of the square the background is worked out at. After a blur this wide nothing finer
/// survives.
const WORKED: usize = 48;

/// The side of the square it is handed out as. Large enough that the grain that stands in for the
/// colours between two bytes is finer than anybody sees when a renderer stretches it over a window.
pub const SIDE: usize = 384;

/// The blur's reach in those pixels. Three box passes of this radius come to a deviation of
/// about 7, which is 90 px on a cover 640 px wide.
const RADIUS: usize = 7;

/// The grain comes round after this many pixels of a row, where nobody could find the place.
const GRAINS: usize = 64;

/// How far colours are pushed apart, so a blurred cover does not turn to mud.
const DARK_SATURATION: f32 = 1.3;
const LIGHT_SATURATION: f32 = 1.4;

/// The tone nothing on the background may be brighter than in dark, or darker than in light.
/// `on_surface_variant` is 4.5:1 there, `on_surface` more.
pub fn limit(dark: bool) -> Color {
    Color::srgb(if dark { 0x3d3d3d } else { 0xd4d4d4 })
}

/// How much of the surface a pane has where it stands on [`veil`].
pub const PANE: f32 = 0.4;

/// How much of the canvas has to lie over the colours of a cover, as a share, where whole pages
/// stand on them: the smallest veil with which every ink there reads, under a hand as well, however
/// strong the colours are. `None` where nothing less than the surface itself will do, or where
/// contrast comes before colour.
pub fn veil(t: &Theme) -> Option<f32> {
    /// Under this the pages would be as loud as the one of what plays.
    const LEAST: u8 = 6;
    /// Over this nobody would see what is behind it.
    const MOST: u8 = 17;
    if t.high_contrast {
        return None;
    }
    let reads = |ink: Color, ground: Color| contrast::ratio(ink, ground) >= contrast::TEXT;
    (LEAST..=MOST)
        .map(|step| f32::from(step) / 20.0)
        .find(|share| {
            let between = contrast::over(t.canvas.alpha(*share), limit(t.dark));
            let pane = contrast::over(t.surface.alpha(PANE), between);
            // The rows of a list, which are on a pane, have a hand over them. What went wrong is
            // never said in one.
            let held = state::hovered(pane, t.on_surface);
            let inks = [t.on_surface, t.on_surface_variant];
            let on_rows = inks.into_iter().all(|ink| reads(ink, held));
            on_rows && reads(t.on_surface_variant, between) && reads(t.error, pane)
        })
}

/// How near a colour is taken to that: one byte short of it, which is what the grain between two
/// bytes may add.
fn near(dark: bool) -> Color {
    Color::srgb(if dark { 0x3c3c3c } else { 0xd5d5d5 })
}

/// The other end of the band: a black cover still reads as a page in dark, and a white one is
/// not a sheet of paper in light.
fn far(dark: bool) -> Color {
    Color::srgb(if dark { 0x111111 } else { 0xf7f7f7 })
}

/// The background for a cover, as [`SIDE`] by [`SIDE`] opaque RGBA.
///
/// `cover` is straight RGBA, `width` pixels to a row. Returns `None` if the numbers do not
/// describe a picture.
pub fn wash(cover: &[u8], width: usize, height: usize, dark: bool) -> Option<Vec<u8>> {
    let mut field = shrink_to(cover, width, height, WORKED)?;
    for _ in 0..6 {
        field = blur(&field, WORKED, RADIUS);
    }
    Some(spread(&field, WORKED, dark, Strength::USUAL))
}

/// The colour a cover is remembered by: the mean of the hue that has the most colour in it.
/// `None` for a cover without one, which leaves everything neutral.
///
/// Hues are gathered in twelve bins and weighed by chroma, so a small red boat on a grey sea
/// gives red and not a warm grey.
pub fn seed(cover: &[u8]) -> Option<Rgb> {
    /// Under this a pixel is a grey (Material's neutral palettes stop at 8).
    const LEAST: f64 = 10.0;
    /// Enough pixels to know, however large the cover is.
    const LOOKED_AT: usize = 2048;
    let pixels = cover.as_chunks::<4>().0;
    let step = (pixels.len() / LOOKED_AT).max(1);
    let mut bins = [[0.0_f64; 4]; 12];
    for [r, g, b, _] in pixels.iter().step_by(step) {
        let colour = Rgb::from_u32(u32::from_be_bytes([0, *r, *g, *b]));
        let measured = measure(colour);
        if measured.chroma < LEAST {
            continue;
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a hue is from 0 to 360"
        )]
        let bin = (measured.hue / 30.0) as usize;
        if let Some(bin) = bins.get_mut(bin) {
            let weights = [f64::from(*r), f64::from(*g), f64::from(*b), 1.0];
            for (sum, part) in bin.iter_mut().zip(weights) {
                *sum += part * measured.chroma;
            }
        }
    }
    let [red, green, blue, weight] = bins.into_iter().max_by(|a, b| a[3].total_cmp(&b[3]))?;
    if weight <= 0.0 {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a mean of bytes"
    )]
    let [red, green, blue] = [red, green, blue].map(|sum| (sum / weight).round() as u8);
    Some(Rgb::from_u32(u32::from_be_bytes([0, red, green, blue])))
}

/// How bright a part of a cover is, as a luminance from 0 to 1. `part` is its left, top, right
/// and bottom edge as shares of the cover. `None` if the numbers do not describe a picture.
pub fn brightness(cover: &[u8], width: usize, height: usize, part: [f32; 4]) -> Option<f32> {
    if width == 0 || height == 0 || cover.len() < width * height * 4 {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "shares of a picture's side"
    )]
    let along = |from: f32, to: f32, side: usize| {
        let at = move |share: f32| ((share.clamp(0.0, 1.0) * side as f32) as usize).min(side - 1);
        (0..16_u8).map(move |i| at(from + (to - from) * f32::from(i) / 15.0))
    };
    let [left, top, right, bottom] = part;
    let (mut sum, mut count) = (0.0, 0.0_f32);
    for y in along(top, bottom, height) {
        for x in along(left, right, width) {
            let at = (y * width + x) * 4;
            let Some([r, g, b, _]) = cover.get(at..at + 4) else {
                continue;
            };
            let [r, g, b] = [r, g, b].map(|v| srgb_decode(f32::from(*v) / 255.0));
            sum += luminance(Color { r, g, b, a: 1.0 });
            count += 1.0;
        }
    }
    Some(sum / count.max(1.0))
}

/// How much of a cover is left in what lies behind a page: its light and its colour together, from
/// soft at 0 to vivid at 1. Whatever it is, words can be read on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strength(f32);

impl Strength {
    /// What the page has on its own.
    pub const USUAL: Self = Self(0.5);

    /// A share, brought to 0 to 1.
    pub fn new(share: f32) -> Self {
        Self(if share.is_finite() {
            share.clamp(0.0, 1.0)
        } else {
            0.5
        })
    }

    /// From `soft` over `usual` to `vivid`.
    fn between(self, soft: f32, usual: f32, vivid: f32) -> f32 {
        if self.0 < 0.5 {
            soft + (usual - soft) * self.0 * 2.0
        } else {
            usual + (vivid - usual) * (self.0 * 2.0 - 1.0)
        }
    }
}

/// One pixel brought inside the band, keeping its hue. Linear light in, linear light out.
pub(crate) fn hold([r, g, b]: [f32; 3], dark: bool, strength: Strength) -> [f32; 3] {
    let tone = luminance(Color { r, g, b, a: 1.0 }).clamp(0.0, 1.0);
    let (near, far) = (luminance(near(dark)), luminance(far(dark)));
    let (low, high) = if dark { (far, near) } else { (near, far) };
    // The square root spreads the dark half, where most covers live. More strength takes a colour
    // nearer to the end of the band that has the most room for it, less keeps it at the other.
    let bend = if dark {
        strength.between(1.4, 0.5, 0.2)
    } else {
        strength.between(0.2, 0.5, 1.4)
    };
    let wanted = low + (high - low) * tone.powf(bend);
    let more = strength.between(0.35, 1.0, 2.2);
    // What makes the colour a colour is its distance from a grey of the same luminance. That
    // difference has no luminance of its own, so it can be scaled freely and the tone holds.
    let gain = if dark {
        more * DARK_SATURATION * wanted / tone.max(0.001)
    } else {
        more * LIGHT_SATURATION * (1.0 - wanted) / (1.0 - tone).max(0.1)
    };
    let away = [r, g, b].map(|v| (v - tone) * gain);
    let room = away
        .iter()
        .map(|&d| {
            if d > 0.0 {
                (1.0 - wanted) / d
            } else if d < 0.0 {
                wanted / -d
            } else {
                1.0
            }
        })
        .fold(1.0_f32, f32::min);
    away.map(|d| wanted + d * room)
}

/// Averages the picture down to `side` squares either way, in linear light. `None` if the numbers
/// do not describe a picture.
pub(crate) fn shrink_to(
    cover: &[u8],
    width: usize,
    height: usize,
    side: usize,
) -> Option<Vec<[f32; 3]>> {
    if width == 0 || height == 0 || cover.len() < width * height * 4 {
        return None;
    }
    let span = |i: usize, length: usize| {
        let start = i * length / side;
        start..((i + 1) * length / side).max(start + 1)
    };
    let mut out = Vec::with_capacity(side * side);
    for y in 0..side {
        for x in 0..side {
            let mut sum = [0.0_f32; 3];
            let mut count = 0.0_f32;
            for row in span(y, height) {
                for column in span(x, width) {
                    let at = (row * width + column) * 4;
                    if let Some([r, g, b, _]) = cover.get(at..at + 4) {
                        for (total, value) in sum.iter_mut().zip([r, g, b]) {
                            *total += srgb_decode(f32::from(*value) / 255.0);
                        }
                        count += 1.0;
                    }
                }
            }
            out.push(sum.map(|v| v / count.max(1.0)));
        }
    }
    Some(out)
}

/// One box pass along the rows of a field that is `side` wide, written out turned on its side, so
/// two of them blur both ways.
pub(crate) fn blur(field: &[[f32; 3]], side: usize, radius: usize) -> Vec<[f32; 3]> {
    let high = field.len() / side.max(1);
    let mut out = vec![[0.0_f32; 3]; side * high];
    for (y, row) in field.chunks_exact(side).enumerate() {
        for x in 0..side {
            let window = row.get(x.saturating_sub(radius)..(x + radius + 1).min(side));
            let window = window.unwrap_or_default();
            let mut sum = [0.0_f32; 3];
            let mut count = 0.0_f32;
            for pixel in window {
                for (total, value) in sum.iter_mut().zip(pixel) {
                    *total += value;
                }
                count += 1.0;
            }
            if let Some(slot) = out.get_mut(x * high + y) {
                *slot = sum.map(|v| v / count.max(1.0));
            }
        }
    }
    out
}

/// Holds a square of `side` colours to the band and draws it out to [`SIDE`], as opaque RGBA.
///
/// In the dark a byte has a few dozen values for a whole page, and stretched as it is, such a small
/// picture shows each of them as a patch with an edge. So a cubic B-spline goes through it, which is
/// never lighter or darker than the colours around it, and what lies between two bytes becomes a
/// grain of both.
pub(crate) fn spread(field: &[[f32; 3]], side: usize, dark: bool, strength: Strength) -> Vec<u8> {
    let held = field
        .iter()
        .map(|pixel| hold(*pixel, dark, strength).map(|v| srgb_encode(v) * 255.0))
        .collect::<Vec<_>>();
    let taps: Vec<_> = (0..SIDE).map(|at| tap(at, side)).collect();
    // Along the rows first, which leaves few of them to go down along.
    let mut wide = Vec::with_capacity(side * SIDE * 3);
    for row in held.chunks_exact(side) {
        for (places, weights) in &taps {
            let mut sum = [0.0_f32; 3];
            for (place, weight) in places.iter().zip(weights) {
                let pixel = row.get(*place).copied().unwrap_or_default();
                for (total, value) in sum.iter_mut().zip(pixel) {
                    *total += value * weight;
                }
            }
            wide.extend(sum);
        }
    }
    // Whole rows at a time, which a processor does many numbers of at once.
    let mut line = vec![0.0_f32; SIDE * 3];
    let mut out = vec![u8::MAX; SIDE * SIDE * 4];
    let lines = out.as_chunks_mut::<{ SIDE * 4 }>().0.iter_mut().zip(&taps);
    for (y, (into, (places, weights))) in lines.enumerate() {
        line.fill(0.0);
        for (place, weight) in places.iter().zip(weights) {
            let row = wide.as_chunks::<{ SIDE * 3 }>().0.get(*place);
            for (total, value) in line.iter_mut().zip(row.into_iter().flatten()) {
                *total += value * weight;
            }
        }
        let grains: [f32; GRAINS] = std::array::from_fn(|x| grain(x, y));
        let pixels = into.as_chunks_mut::<{ GRAINS * 4 }>().0.iter_mut();
        for (out, line) in pixels.zip(line.as_chunks::<{ GRAINS * 3 }>().0) {
            let line = line.as_chunks::<3>().0.iter().zip(&grains);
            for (out, (pixel, grain)) in out.as_chunks_mut::<4>().0.iter_mut().zip(line) {
                let [r, g, b] = pixel.map(|value| down(value + grain));
                *out = [r, g, b, u8::MAX];
            }
        }
    }
    out
}

/// The byte below a number.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a cast to a byte ends at its ends"
)]
fn down(value: f32) -> u8 {
    value as u8
}

/// The four colours of a row of `side` that one at `at` of [`SIDE`] is made of, and how much of each:
/// the weights of a uniform cubic B-spline. Beyond an edge the last one goes on.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "places in a small picture"
)]
fn tap(at: usize, side: usize) -> ([usize; 4], [f32; 4]) {
    let place = (at as f32 + 0.5) * side as f32 / SIDE as f32 + 0.5;
    let whole = place.floor();
    let f = place - whole;
    let last = side.saturating_sub(1);
    // `place` is one more than it would be, so that none of these is below zero before it is held.
    let places = [0, 1, 2, 3].map(|step| (whole as usize + step).saturating_sub(2).min(last));
    let back = 1.0 - f;
    let weights = [
        back * back * back,
        (3.0 * f - 6.0) * f * f + 4.0,
        ((-3.0 * f + 3.0) * f + 3.0) * f + 1.0,
        f * f * f,
    ];
    (places, weights.map(|weight| weight / 6.0))
}

/// Interleaved gradient noise (Jimenez, "Next generation post processing in Call of Duty", 2014):
/// from 0 to 1, and even over every few pixels, so it has no clumps to be seen.
#[expect(clippy::cast_precision_loss, reason = "places in a small picture")]
pub(crate) fn grain(x: usize, y: usize) -> f32 {
    // A byte holds the whole part of both, and to cut it off so is ten times faster than `fract`.
    let fract = |value: f32| value - f32::from(down(value));
    fract(52.982_918 * fract(0.067_110_56 * x as f32 + 0.005_837_15 * y as f32))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hct::solve;

    /// A cover that is dark on the left and a little less so on the right.
    fn dim() -> Vec<u8> {
        let row = (0..64_u8).flat_map(|x| [10 + x / 4, 12 + x / 3, 20 + x / 2, 255]);
        row.collect::<Vec<_>>().repeat(64)
    }

    #[test]
    fn a_small_picture_becomes_a_large_one_without_steps() {
        for dark in [true, false] {
            let wash = wash(&dim(), 64, 64, dark).unwrap();
            assert_eq!(wash.len(), SIDE * SIDE * 4);
            let row: Vec<_> = wash.as_chunks::<4>().0[..SIDE].to_vec();
            let runs: Vec<_> = row.chunk_by(|a, b| a == b).map(<[_]>::len).collect();
            let edge = runs.windows(2).find(|two| two[0].min(two[1]) > 6);
            assert_eq!(
                edge, None,
                "patches beside each other, dark {dark}: {runs:?}"
            );
            // The grain is of two neighbouring values and no more.
            let near = |two: &[[u8; 4]]| (0..3).all(|at| two[0][at].abs_diff(two[1][at]) <= 1);
            assert!(row.windows(2).all(near));
        }
    }

    /// Text of every ink a page has, on every colour a cover can give, in whatever colour the
    /// window has.
    #[test]
    fn words_can_be_read_on_every_page_over_the_backdrop() {
        let mut seen = 0;
        for dark in [true, false] {
            let usual = Theme::neutral(dark, false);
            let tinted = (0..12).map(|hue| solve(f64::from(hue) * 30.0, 60.0, 50.0));
            let themes = tinted.map(|seed| usual.with_accent(seed)).chain([usual]);
            for t in themes {
                let Some(veil) = veil(&t) else {
                    continue;
                };
                seen += 1;
                for ground in [limit(dark), near(dark), far(dark)] {
                    let between = contrast::over(t.canvas.alpha(veil), ground);
                    let pane = contrast::over(t.surface.alpha(PANE), between);
                    let held = state::hovered(pane, t.on_surface);
                    let [ink, second] = [t.on_surface, t.on_surface_variant];
                    let all = [
                        (second, between),
                        (ink, held),
                        (second, held),
                        (t.error, pane),
                    ];
                    for (ink, under) in all {
                        let ratio = contrast::ratio(ink, under);
                        assert!(ratio >= contrast::TEXT, "{ratio}, dark {dark}");
                    }
                }
            }
        }
        assert_eq!(seen, 26, "it is there in every colour, dark and light");
        assert_eq!(veil(&Theme::neutral(true, true)), None);
    }

    /// Every picture of one colour stays that colour, wherever one looks.
    #[test]
    #[expect(clippy::cast_precision_loss, reason = "places in a small picture")]
    fn the_curve_adds_nothing() {
        for at in 0..SIDE {
            let (places, weights) = tap(at, WORKED);
            assert!((weights.iter().sum::<f32>() - 1.0).abs() < 1e-5);
            assert!(weights.iter().all(|weight| *weight >= 0.0));
            assert!(places.is_sorted() && places[3] < WORKED);
            let middle: f32 = places.iter().zip(weights).map(|(p, w)| *p as f32 * w).sum();
            let wanted = (at as f32 + 0.5) * WORKED as f32 / SIDE as f32 - 0.5;
            let edge = !(2.0..45.0).contains(&wanted);
            assert!(
                edge || (middle - wanted).abs() < 1e-3,
                "{at}: {middle}, {wanted}"
            );
        }
    }
}
