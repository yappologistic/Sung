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

use crate::contrast::luminance;
use crate::hct::{Rgb, measure};

/// The side of the square the background is worked out at. After a blur this wide nothing finer
/// survives, and the renderer's bilinear stretch hides the steps.
pub const SIDE: usize = 48;

/// The blur's reach in those pixels. Three box passes of this radius come to a deviation of
/// about 7, which is 90 px on a cover 640 px wide.
const RADIUS: usize = 7;

/// How far colours are pushed apart, so a blurred cover does not turn to mud.
const DARK_SATURATION: f32 = 1.3;
const LIGHT_SATURATION: f32 = 1.4;

/// The tone nothing on the background may be brighter than in dark, or darker than in light.
/// `on_surface_variant` is 4.5:1 there, `on_surface` more.
pub fn limit(dark: bool) -> Color {
    Color::srgb(if dark { 0x3d3d3d } else { 0xd4d4d4 })
}

/// The other end of the band: a black cover still reads as a page in dark, and a white one is
/// not a sheet of paper in light.
fn far(dark: bool) -> Color {
    Color::srgb(if dark { 0x111111 } else { 0xf7f7f7 })
}

/// The background for a cover, as `SIDE` by `SIDE` opaque RGBA.
///
/// `cover` is straight RGBA, `width` pixels to a row. Returns `None` if the numbers do not
/// describe a picture.
pub fn wash(cover: &[u8], width: usize, height: usize, dark: bool) -> Option<Vec<u8>> {
    if width == 0 || height == 0 || cover.len() < width * height * 4 {
        return None;
    }
    let mut field = shrink(cover, width, height);
    for _ in 0..3 {
        field = blur_rows(&field);
        field = blur_rows(&field);
    }
    let out = field.into_iter().flat_map(|pixel| {
        let [r, g, b] = hold(pixel, dark);
        [byte(r), byte(g), byte(b), u8::MAX]
    });
    Some(out.collect())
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

/// One pixel brought inside the band, keeping its hue. Linear light in, linear light out.
fn hold([r, g, b]: [f32; 3], dark: bool) -> [f32; 3] {
    let tone = luminance(Color { r, g, b, a: 1.0 });
    let (near, far) = (luminance(limit(dark)), luminance(far(dark)));
    let (low, high) = if dark { (far, near) } else { (near, far) };
    // The square root spreads the dark half, where most covers live.
    let wanted = low + (high - low) * tone.sqrt();
    // What makes the colour a colour is its distance from a grey of the same luminance. That
    // difference has no luminance of its own, so it can be scaled freely and the tone holds.
    let gain = if dark {
        DARK_SATURATION * wanted / tone.max(0.001)
    } else {
        LIGHT_SATURATION * (1.0 - wanted) / (1.0 - tone).max(0.1)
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

/// Averages the picture down to `SIDE` squares.
fn shrink(cover: &[u8], width: usize, height: usize) -> Vec<[f32; 3]> {
    let span = |i: usize, length: usize| {
        let start = i * length / SIDE;
        start..((i + 1) * length / SIDE).max(start + 1)
    };
    let mut out = Vec::with_capacity(SIDE * SIDE);
    for y in 0..SIDE {
        for x in 0..SIDE {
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
    out
}

/// One box pass along the rows, written out turned on its side, so two of them blur both ways.
fn blur_rows(field: &[[f32; 3]]) -> Vec<[f32; 3]> {
    let mut out = vec![[0.0_f32; 3]; SIDE * SIDE];
    for (y, row) in field.as_chunks::<SIDE>().0.iter().enumerate() {
        for x in 0..SIDE {
            let window = row.get(x.saturating_sub(RADIUS)..(x + RADIUS + 1).min(SIDE));
            let window = window.unwrap_or_default();
            let mut sum = [0.0_f32; 3];
            let mut count = 0.0_f32;
            for pixel in window {
                for (total, value) in sum.iter_mut().zip(pixel) {
                    *total += value;
                }
                count += 1.0;
            }
            if let Some(slot) = out.get_mut(x * SIDE + y) {
                *slot = sum.map(|v| v / count.max(1.0));
            }
        }
    }
    out
}

/// A linear channel as an encoded byte.
fn byte(v: f32) -> u8 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to a byte"
    )]
    let byte = (srgb_encode(v) * 255.0).round().clamp(0.0, 255.0) as u8;
    byte
}
