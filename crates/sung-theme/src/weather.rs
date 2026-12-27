//! The colours of a little weather in the window. They are those of the things themselves and not of
//! a scheme: a leaf that took the colour of the cover would be a shape and no leaf.
//!
//! What falls is pale and stands behind words, so it is held near the surface: on a dark window it
//! is no lighter, and on a light one no darker, than leaves 4.5:1 to the quietest ink. Snow on a
//! dark window may be lighter, up to 3:1 to the ink of words, for it would be soot otherwise: a
//! flake is no larger than a full stop and never covers a letter. The tests hold them to that.

/// A colour as encoded sRGB.
pub type Shade = [u8; 3];

/// Snow on a dark window and on a light one, where white would not be seen.
pub const SNOW: [Shade; 2] = [[127, 134, 145], [206, 217, 230]];

/// Petals of blossom, two shades of them.
pub const PETALS: [[Shade; 2]; 2] = [
    [[85, 51, 62], [248, 208, 219]],
    [[76, 55, 65], [243, 222, 229]],
];

/// Leaves, from yellow to red.
pub const LEAVES: [[Shade; 2]; 3] = [
    [[79, 56, 21], [244, 214, 148]],
    [[91, 50, 23], [246, 205, 172]],
    [[98, 45, 34], [243, 204, 194]],
];

/// The light of a firefly.
pub const FIREFLY: [Shade; 2] = [[196, 208, 92], [214, 206, 122]];

/// How much of [`FIREFLY`] there is at its brightest. A light may shine through a letter, but only so
/// much that the letter is still read.
pub const GLOW: [f32; 2] = [0.23, 0.75];

/// How much of that light there is right around it, where it is no longer a point but a glow as
/// large as a letter.
pub const HALO: f32 = 0.28;

#[cfg(test)]
mod tests {
    use rune::Color;

    use super::*;
    use crate::{Theme, contrast};

    fn colour([r, g, b]: Shade) -> Color {
        Color::srgb_u8(r, g, b)
    }

    /// Whatever falls behind the quietest words, they are read.
    #[test]
    fn words_are_read_over_what_falls() {
        let all = PETALS.into_iter().chain(LEAVES);
        let all = all.flat_map(|one| one.into_iter().enumerate());
        for (of, shades) in all.chain([(1, SNOW[1])]) {
            let t = Theme::neutral(of == 0, false);
            let ratio = contrast::ratio(t.on_surface_variant, colour(shades));
            assert!(ratio >= contrast::TEXT, "{ratio:.2} on {shades:?}");
        }
    }

    /// Snow in the dark is seen as snow, and words are read over it.
    #[test]
    fn snow_is_light_in_the_dark() {
        let t = Theme::neutral(true, false);
        let snow = colour(SNOW[0]);
        for (what, other, least) in [
            ("words", t.on_surface, contrast::LARGE),
            ("the window", t.surface, contrast::TEXT),
        ] {
            let ratio = contrast::ratio(snow, other);
            assert!(ratio >= least, "{ratio:.2} to {what}");
        }
    }

    /// The light of a firefly lies on the surface and is no more than its share of it.
    #[test]
    fn words_are_read_over_a_firefly() {
        for (of, (shade, glow)) in FIREFLY.into_iter().zip(GLOW).enumerate() {
            let t = Theme::neutral(of == 0, false);
            let (light, under) = (colour(shade), t.surface);
            for (ink, share) in [(t.on_surface, glow), (t.on_surface_variant, glow * HALO)] {
                let mix = |a: f32, b: f32| a + (b - a) * share;
                let lit = Color {
                    r: mix(under.r, light.r),
                    g: mix(under.g, light.g),
                    b: mix(under.b, light.b),
                    a: 1.0,
                };
                let ratio = contrast::ratio(ink, lit);
                assert!(ratio >= contrast::TEXT, "{ratio:.2} over a firefly");
            }
        }
    }
}
