//! The soft light behind the cover of the song, in the cover's colour.
//!
//! It is a shadow that shines: as wide as the cover, blurred, with nothing that moves. Words stand
//! beside it and under it, so how far it reaches is part of what it is.

use rune::Color;

use crate::hct::{Rgb, measure, solve};
use crate::scheme::colour;
use crate::space;
#[cfg(doc)]
use crate::wash;

/// How soft its edge is, in points: a blur as CSS counts it, twice the deviation. No wider than what
/// is free around the cover, so the words stand past the end of it.
pub const BLUR: f32 = space::HUGE - space::M;

/// How far above the lower edge of the cover it ends. The title stands closer to the cover than
/// the words beside it do, and with this it is as far from the light as they are.
pub const LIFT: f32 = space::HUGE - space::XL;

/// How strong it is right behind the cover.
const STRENGTH: f32 = 0.6;

/// The light of a cover whose colour is `seed`. The same hue with at least enough of it to be told
/// from a grey, at a tone that shines in the dark and one that is not a stain in the light.
pub fn glow(seed: Rgb, dark: bool) -> Color {
    let cover = measure(seed);
    let tone = if dark { 62.0 } else { 72.0 };
    colour(solve(cover.hue, cover.chroma.max(36.0), tone)).alpha(STRENGTH)
}

/// How soft the light behind words is at its edge, in points: a blur as CSS counts it.
pub const AROUND: f32 = space::XXL;

/// The same for small words. The line before has to be read through what reaches it, and small
/// words take more contrast (WCAG 2.2, 1.4.3).
pub const AROUND_SMALL: f32 = space::M;

/// How far under the upper edge of the words their light begins, so that it keeps clear of the line
/// before, which is drawn first.
pub const UNDER: f32 = space::S;

/// The light behind words that are sung, for a cover whose colour is `seed`. It is opaque: how
/// strong it is may change with the sound.
///
/// Words are read on it whatever that is, because it never passes [`wash::limit`]: it goes as far
/// from the canvas as the brightest background of a page may in dark, and as far as the darkest one
/// in light, and only the hue is more. What lies between it and such a ground reads as well.
pub fn behind_words(seed: Option<Rgb>, dark: bool) -> Color {
    let tone = if dark { 25.0 } else { 87.0 };
    let (hue, chroma) = seed.map_or((0.0, 0.0), |seed| {
        let cover = measure(seed);
        (cover.hue, cover.chroma.max(36.0))
    });
    colour(solve(hue, chroma, tone))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Theme, contrast, wash};

    /// What is left of a blurred edge this far outside of it, for the deviation `sigma`: the tail
    /// of the normal distribution (Abramowitz and Stegun, 26.2.17).
    fn left(far: f32, sigma: f32) -> f32 {
        let x = far / sigma;
        let t = 1.0 / (1.0 + 0.231_641_9 * x);
        let series = [
            0.319_381_53,
            -0.356_563_78,
            1.781_477_9,
            -1.821_255_9,
            1.330_274_4,
        ];
        let sum = series.iter().rev().fold(0.0, |sum, part| (sum + part) * t);
        (-x * x * 0.5).exp() / std::f32::consts::TAU.sqrt() * sum
    }

    #[test]
    fn words_beside_the_cover_are_read_in_its_light() {
        for hue in 0..36 {
            for dark in [true, false] {
                let cover = solve(f64::from(hue) * 10.0, 120.0, 50.0);
                let light = glow(cover, dark);
                let here = light.alpha(light.a * left(space::HUGE, BLUR * 0.5));
                // On the brightest background a page can have.
                let ground = contrast::over(here, wash::limit(dark));
                let ink = Theme::neutral(dark, false).on_surface_variant;
                let ratio = contrast::ratio(ink, ground);
                assert!(ratio >= contrast::TEXT, "{ratio:.2} at hue {hue}0");
            }
        }
    }

    /// On the canvas, on a pane and on the brightest background, however strong the light is and
    /// whatever hue it has.
    #[test]
    fn words_are_read_in_their_own_light() {
        for dark in [true, false] {
            let t = Theme::neutral(dark, false);
            for hue in 0..=36 {
                let cover = (hue > 0).then(|| solve(f64::from(hue) * 10.0, 120.0, 50.0));
                let light = behind_words(cover, dark);
                for strength in 0..=10_u8 {
                    let light = light.alpha(f32::from(strength) * 0.1);
                    for ground in [t.canvas, t.surface, wash::limit(dark)] {
                        let ground = contrast::over(light, ground);
                        for ink in [t.on_surface, t.on_surface_variant] {
                            let ratio = contrast::ratio(ink, ground);
                            assert!(ratio >= contrast::TEXT, "{ratio:.2} at {hue}0, {strength}");
                        }
                    }
                }
            }
        }
    }

    /// The light ends softly and so reaches the line before, and is drawn over it. Lines stand no
    /// closer than this in the pane, and twice as far apart on the page.
    #[test]
    fn the_line_before_is_read_through_the_light() {
        for dark in [true, false] {
            let t = Theme::neutral(dark, false);
            let ways = [
                (t.surface, space::S, AROUND, contrast::TEXT),
                (wash::limit(dark), space::L, AROUND, contrast::LARGE),
                (wash::limit(dark), space::L, AROUND_SMALL, contrast::TEXT),
            ];
            for hue in 0..36 {
                let light = behind_words(Some(solve(f64::from(hue) * 10.0, 120.0, 50.0)), dark);
                for (ground, far, soft, least) in ways {
                    let here = light.alpha(left(far + UNDER, soft * 0.5));
                    let ground = contrast::over(here, ground);
                    let ink = contrast::over(here, t.on_surface_variant);
                    let ratio = contrast::ratio(ink, ground);
                    assert!(ratio >= least, "{ratio:.2} at hue {hue}0, {far} away");
                }
            }
        }
    }

    #[test]
    fn the_light_behind_words_can_be_seen() {
        for dark in [true, false] {
            let light = behind_words(Some(Rgb::from_u32(0x00b3_261e)), dark);
            let page = Theme::neutral(dark, false).surface;
            let ratio = contrast::ratio(contrast::over(light.alpha(0.6), page), page);
            assert!(ratio > 1.15, "{ratio:.2} is no light");
            assert!(light.r > light.g && light.r > light.b);
        }
    }

    #[test]
    fn it_can_be_seen_and_has_the_hue_of_the_cover() {
        for dark in [true, false] {
            let light = glow(Rgb::from_u32(0x00b3_261e), dark);
            let page = Theme::neutral(dark, false).surface;
            let ratio = contrast::ratio(contrast::over(light, page), page);
            assert!(ratio > 1.25, "{ratio:.2} is no light");
            assert!(light.r > light.g && light.r > light.b);
        }
    }
}
