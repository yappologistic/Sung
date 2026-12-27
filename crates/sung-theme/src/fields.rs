//! What the page of what plays can have behind it beside [`wash`]: a few colours of
//! the cover, the cover itself very soft, and how dark a picture has to be made for words.
//!
//! Everything a cover gives is held to the band of [`wash`] first. What is drawn is a
//! mean of such colours in linear light, and the luminance of a mean lies between those it is made
//! of, so words that can be read on the band can be read on whatever comes out.

use rune::Color;
use rune::color::{srgb_decode, srgb_encode};

use crate::contrast::{self, luminance};
use crate::wash::{self, Strength};

/// How many colours a cover gives.
pub const FIELDS: usize = 5;

/// The side of the square the soft picture of a cover is worked out at: enough to know the cover again across a window.
const SOFT: usize = 64;

/// How often the colours are gathered anew around their means. They no longer move after that.
const ROUNDS: usize = 8;

/// The colours that make up most of a cover, the most common first, held to the band words can be
/// read on. A cover with fewer gives some of them twice. `None` if the numbers do not describe a
/// picture.
///
/// The means are found by Lloyd's method over the cover at 24 by 24, and begin at the colours
/// farthest from one another, so a small red boat on a grey sea is one of them.
pub fn fields(
    cover: &[u8],
    width: usize,
    height: usize,
    dark: bool,
    strength: Strength,
) -> Option<[Color; FIELDS]> {
    let seen = wash::shrink_to(cover, width, height, 24)?;
    let far = |a: &[f32; 3], b: &[f32; 3]| -> f32 {
        // As the eye tells them apart: the dark half is no smaller than the light one.
        let each = a.iter().zip(b);
        each.map(|(a, b)| (srgb_encode(*a) - srgb_encode(*b)).powi(2))
            .sum()
    };
    let mut means = vec![*seen.first()?];
    while means.len() < FIELDS {
        let nearest = |one: &&[f32; 3]| {
            let all = means.iter().map(|mean| far(mean, one));
            all.fold(f32::INFINITY, f32::min)
        };
        let next = seen
            .iter()
            .max_by(|a, b| nearest(a).total_cmp(&nearest(b)))?;
        means.push(*next);
    }
    let mut found = vec![(0.0_f32, [0.0_f32; 3]); FIELDS];
    for _ in 0..ROUNDS {
        found.fill((0.0, [0.0; 3]));
        for one in &seen {
            let mean = (0..means.len()).min_by(|a, b| {
                let to = |at: &usize| means.get(*at).map_or(f32::INFINITY, |mean| far(mean, one));
                to(a).total_cmp(&to(b))
            });
            if let Some((count, sum)) = mean.and_then(|at| found.get_mut(at)) {
                *count += 1.0;
                for (sum, part) in sum.iter_mut().zip(one) {
                    *sum += part;
                }
            }
        }
        for (mean, (count, sum)) in means.iter_mut().zip(&found) {
            if *count > 0.0 {
                *mean = sum.map(|part| part / count);
            }
        }
    }
    let mut all: Vec<_> = found.iter().map(|(count, _)| *count).zip(means).collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    let held = all.into_iter().map(|(_, mean)| {
        let [r, g, b] = wash::hold(mean, dark, strength);
        Color { r, g, b, a: 1.0 }
    });
    held.collect::<Vec<_>>().try_into().ok()
}

/// The cover, very soft, as [`wash::SIDE`] by [`wash::SIDE`] opaque RGBA held to the band words can be read on.
/// `None` if the numbers do not describe a picture.
pub fn soft(
    cover: &[u8],
    width: usize,
    height: usize,
    dark: bool,
    strength: Strength,
) -> Option<Vec<u8>> {
    let mut field = wash::shrink_to(cover, width, height, SOFT)?;
    // Three passes of radius 2 both ways: a deviation of 2.4 of these pixels, so that nothing is
    // left that a stretched pixel could be told by.
    for _ in 0..6 {
        field = wash::blur(&field, SOFT, 2);
    }
    Some(wash::spread(&field, SOFT, dark, strength))
}

/// The softest picture has an eighteenth of its shorter side as its deviation: one sees where it is
/// light and what colour that is, and no thing in it.
const SOFTEST: f32 = 1.0 / 18.0;

/// A picture made softer, as opaque RGBA of the same size: `share` of the softest, and at least by a
/// pixel. No part of it is brighter than the brightest there was, so [`shade`] holds for both. `None`
/// if the numbers do not describe a picture.
pub fn soften(picture: &[u8], width: usize, height: usize, share: f32) -> Option<Vec<u8>> {
    if width == 0 || height == 0 || picture.len() != width.checked_mul(height)?.checked_mul(4)? {
        return None;
    }
    // In linear light, as out of focus, so that lamps stay lamps.
    let mut field: Vec<[f32; 3]> = picture
        .as_chunks::<4>()
        .0
        .iter()
        .map(|[r, g, b, _]| [r, g, b].map(|part| srgb_decode(f32::from(*part) / 255.0)))
        .collect();
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a side of a few thousand"
    )]
    // Three passes with this radius have it as their deviation, nearly.
    let radius = (width.min(height) as f32 * SOFTEST * share.clamp(0.0, 1.0)).round() as usize;
    let mut side = width;
    for _ in 0..6 {
        field = wash::blur(&field, side, radius.max(1));
        side = width + height - side;
    }
    // With a grain of a step either way: made dark, as it is, a soft picture has few values, and
    // each would be a patch with an edge.
    let pixels = field.into_iter().enumerate().flat_map(|(at, rgb)| {
        let grain = 2.0 * wash::grain(at % width, at / width) - 1.0;
        let [r, g, b] = rgb.map(|part| {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "from 0 to 255"
            )]
            let byte = (srgb_encode(part) * 255.0 + grain)
                .round()
                .clamp(0.0, 255.0) as u8;
            byte
        });
        [r, g, b, 255]
    });
    Some(pixels.collect())
}

/// How bright the brightest part of a picture is, as a luminance from 0 to 1: of the 256 squares it
/// is looked at in, the brightest. `None` if the numbers do not describe a picture.
pub fn brightest(picture: &[u8], width: usize, height: usize) -> Option<f32> {
    let seen = wash::shrink_to(picture, width, height, 16)?;
    let bright = seen.iter().map(|[r, g, b]| {
        luminance(Color {
            r: *r,
            g: *g,
            b: *b,
            a: 1.0,
        })
    });
    Some(bright.fold(0.0, f32::max))
}

/// How much black has to lie over something as bright as `bright` for `ink` to be read on it, as an
/// opacity from 0 to 1, and no less than `wanted`. Blended in encoded sRGB, as the renderer does.
pub fn shade(bright: f32, ink: Color, wanted: f32) -> f32 {
    // (ink + 0.05) / (ground + 0.05) = 4.5, with a little room for what is brighter than the square
    // it lies in.
    let most = ((luminance(ink) + 0.05) / (contrast::TEXT * ROOM) - 0.05).max(0.0);
    let bright = bright.clamp(0.0, 1.0);
    let needed = if bright <= most {
        0.0
    } else {
        1.0 - srgb_encode(most) / srgb_encode(bright)
    };
    needed.max(wanted).clamp(0.0, 1.0)
}

/// What is asked for beyond the ratio, for detail finer than what was measured.
const ROOM: f32 = 1.25;

/// `under` with black laid over it. For checking [`shade`].
pub fn shaded(under: Color, black: f32) -> Color {
    let dim = |v: f32| srgb_decode(srgb_encode(v) * (1.0 - black));
    Color {
        r: dim(under.r),
        g: dim(under.g),
        b: dim(under.b),
        a: 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Theme;

    /// Numbers that look like any, and are the same each time.
    fn dice(seed: u32) -> impl FnMut() -> f32 {
        let mut state = seed.wrapping_mul(747_796_405).wrapping_add(1);
        move || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            f32::from(u16::try_from(state >> 16).unwrap()) / 65535.0
        }
    }

    fn cover(seed: u32) -> Vec<u8> {
        let mut dice = dice(seed);
        let inks: Vec<[f32; 3]> = (0..4).map(|_| [dice(), dice(), dice()]).collect();
        let step = 1 + usize::try_from(seed % 7).unwrap();
        (0..32 * 32)
            .flat_map(|at| {
                let ink = inks[(at / step + at / 32 / step) % inks.len()];
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "from 0 to 1"
                )]
                let [r, g, b] = ink.map(|v| (v * 255.0) as u8);
                [r, g, b, 255]
            })
            .collect()
    }

    /// Whatever the weights are, in every moment of the movement: words can be read.
    #[test]
    fn words_can_be_read_on_every_mean_of_the_fields() {
        for dark in [false, true] {
            let t = Theme::neutral(dark, false);
            for seed in 1..120 {
                let strength = Strength::new(f32::from(u8::try_from(seed % 5).unwrap()) / 4.0);
                let fields = fields(&cover(seed), 32, 32, dark, strength).unwrap();
                let mut dice = dice(seed + 1000);
                for _ in 0..200 {
                    let weights: [f32; FIELDS] = std::array::from_fn(|_| dice().powi(3));
                    let all: f32 = weights.iter().sum::<f32>().max(1e-6);
                    let mix = |channel: fn(&Color) -> f32| {
                        let each = fields.iter().zip(weights);
                        each.map(|(c, w)| channel(c) * w).sum::<f32>() / all
                    };
                    let ground = Color {
                        r: mix(|c| c.r),
                        g: mix(|c| c.g),
                        b: mix(|c| c.b),
                        a: 1.0,
                    };
                    for ink in [t.on_surface, t.on_surface_variant] {
                        let ratio = contrast::ratio(ink, ground);
                        assert!(ratio >= contrast::TEXT, "{ratio} in {seed}, dark {dark}");
                    }
                }
            }
        }
    }

    #[test]
    fn words_can_be_read_on_a_soft_cover() {
        for dark in [false, true] {
            let t = Theme::neutral(dark, false);
            for seed in 1..20 {
                let strength = Strength::new(f32::from(u8::try_from(seed % 5).unwrap()) / 4.0);
                let soft = soft(&cover(seed), 32, 32, dark, strength).unwrap();
                assert_eq!(soft.len(), wash::SIDE * wash::SIDE * 4);
                for [r, g, b, a] in soft.as_chunks::<4>().0 {
                    assert_eq!(*a, 255);
                    let ratio = contrast::ratio(t.on_surface_variant, Color::srgb_u8(*r, *g, *b));
                    assert!(ratio >= contrast::TEXT - 0.02, "{ratio}, dark {dark}");
                }
            }
        }
    }

    /// From soft to vivid a cover has more and more colour, and it does not matter how it was read
    /// from a file.
    #[test]
    fn more_strength_is_more_colour() {
        for dark in [true, false] {
            let colour = |share: f32| {
                let fields = fields(&cover(12), 32, 32, dark, Strength::new(share)).unwrap();
                let apart = |Color { r, g, b, .. }: &Color| r.max(*g).max(*b) - r.min(*g).min(*b);
                fields.iter().map(apart).sum::<f32>()
            };
            let all = [-1.0, 0.25, 0.5, 0.75, 9.0].map(colour);
            assert!(all.windows(2).all(|two| two[1] > two[0] * 1.1), "{all:?}");
            assert_eq!(colour(f32::NAN).to_bits(), colour(0.5).to_bits());
        }
    }

    /// Any picture, white ones too, is made as dark as words need and no darker than was asked.
    #[test]
    fn a_picture_is_made_as_dark_as_words_need() {
        let ink = Theme::neutral(true, false).on_surface_variant;
        let mut dice = dice(7);
        for _ in 0..2_000 {
            let under = Color {
                r: dice(),
                g: dice(),
                b: dice(),
                a: 1.0,
            };
            let wanted = dice();
            let black = shade(luminance(under), ink, wanted);
            assert!(black >= wanted);
            let ratio = contrast::ratio(ink, shaded(under, black));
            assert!(ratio >= contrast::TEXT, "{ratio} on {under:?}");
            if black > wanted {
                assert!(
                    ratio < contrast::TEXT * ROOM * 1.6,
                    "{ratio}: darker than needed"
                );
            }
        }
        assert_eq!(shade(0.0, ink, 0.0).to_bits(), 0.0_f32.to_bits());
    }

    #[test]
    fn a_small_part_of_a_cover_is_one_of_its_colours() {
        let sea: Vec<u8> = (0..32 * 32)
            .flat_map(|at| {
                let boat = at % 32 > 27 && at / 32 > 27;
                if boat {
                    [220, 30, 30, 255]
                } else {
                    [120, 124, 130, 255]
                }
            })
            .collect();
        let fields = fields(&sea, 32, 32, true, Strength::USUAL).unwrap();
        assert!(
            fields.iter().any(|c| c.r > 3.0 * c.b.max(c.g)),
            "{fields:?}"
        );
        assert!((fields[0].r - fields[0].b).abs() < 0.02, "the sea is first");
    }

    #[test]
    fn what_is_no_picture_gives_nothing() {
        assert!(fields(&[0; 12], 32, 32, true, Strength::USUAL).is_none());
        assert!(soft(&[], 0, 0, true, Strength::USUAL).is_none());
        assert!(brightest(&[], 0, 4).is_none());
        let white = vec![255; 32 * 32 * 4];
        assert!(brightest(&white, 32, 32).unwrap() > 0.99);
    }

    /// Softer is less of what is small in it, up to nothing. Nothing in it is brighter than before,
    /// its colours stay as they were, and it is as large.
    #[test]
    fn a_picture_is_made_as_soft_as_was_asked() {
        // A white line in a dark blue one, higher than wide.
        let (wide, high) = (90, 160);
        let night = [20, 30, 90, 255];
        let picture: Vec<u8> = (0..wide * high)
            .flat_map(|at| if at / wide == 80 { [255; 4] } else { night })
            .collect();
        let line = |picture: &[u8]| picture[(80 * wide + 45) * 4];
        let mut last = line(&picture);
        for share in [0.0, 0.3, 0.6, 1.0] {
            let soft = soften(&picture, wide, high, share).unwrap();
            assert_eq!(soft.len(), picture.len());
            let now = line(&soft);
            assert!(now < last, "{share}: {now} after {last}");
            last = now;
            let bright = |picture: &[u8]| brightest(picture, wide, high).unwrap();
            assert!(bright(&soft) <= bright(&picture) + 0.002, "{share}");
            // Far from the line it is the night it was, but for the grain.
            let far = soft.iter().zip(night).take(4);
            let far = far.map(|(is, was)| is.abs_diff(was)).max();
            assert!(far <= Some(1), "{share}: {far:?}");
        }
        assert!(last < 100, "hardly a line: {last}");
        for (wide, high) in [(0, 0), (90, 161), (usize::MAX, 2)] {
            assert_eq!(soften(&picture, wide, high, 1.0), None);
        }
    }
}
