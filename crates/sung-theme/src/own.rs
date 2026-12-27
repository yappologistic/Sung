//! A theme in surfaces and text of the person's own.
//!
//! They name one surface and one ink. The other surfaces lie as far from it, in tone, as the plain
//! ones do from theirs, and have its hue. Whatever is written down, text can be read: a surface
//! that is to be dark is dark, and an ink that is too near to it is moved away until it is 4.5:1 on
//! the least favourable ground there is, the background of the now playing page included.

use rune::Color;
use rune::color::srgb_encode;

use crate::hct::{Hct, Rgb, measure, solve, tone_of};
use crate::scheme::{Theme, colour};
use crate::{contrast, wash};

/// The lightest a pane can be in the dark, and the darkest it can be in the light.
const DARKEST: [f64; 2] = [86.0, 22.0];

fn encoded(c: Color) -> Rgb {
    let [r, g, b] = [c.r, c.g, c.b].map(|part| f64::from(srgb_encode(part)));
    Rgb { r, g, b }
}

/// `ink`, or the nearest to it that has `least` against every one of `grounds`.
fn told(ink: Hct, grounds: &[Color], dark: bool, least: f32) -> Color {
    let step = if dark { 1.0 } else { -1.0 };
    let mut tone = ink.tone;
    loop {
        let shade = colour(solve(ink.hue, ink.chroma, tone));
        let enough = |ground: &Color| contrast::ratio(shade, *ground) >= least;
        if grounds.iter().all(enough) || !(0.0..=100.0).contains(&(tone + step)) {
            return shade;
        }
        tone += step;
    }
}

impl Theme {
    /// Takes the panes' colour and the ink on them from what the person wrote down. With high
    /// contrast both stay as they are, because that is what it is for.
    #[must_use]
    pub fn with_own(self, surface: Option<Rgb>, text: Option<Rgb>) -> Self {
        if self.high_contrast || (surface.is_none() && text.is_none()) {
            return self;
        }
        let dark = self.dark;
        let mut theme = self;
        if let Some(surface) = surface {
            let to = measure(surface);
            let [light, black] = DARKEST;
            let tone = if dark {
                to.tone.min(black)
            } else {
                to.tone.max(light)
            };
            let from = tone_of(encoded(self.surface));
            let moved = |role: Color| {
                let tone = tone + tone_of(encoded(role)) - from;
                colour(solve(to.hue, to.chroma, tone.clamp(0.0, 100.0)))
            };
            for role in [
                &mut theme.canvas,
                &mut theme.surface,
                &mut theme.surface_dim,
                &mut theme.surface_bright,
                &mut theme.surface_container_lowest,
                &mut theme.surface_container_low,
                &mut theme.surface_container,
                &mut theme.surface_container_high,
                &mut theme.surface_container_highest,
                &mut theme.primary_container,
                &mut theme.secondary_container,
                &mut theme.outline_variant,
            ] {
                *role = moved(*role);
            }
        }
        let grounds = [
            theme.surface,
            theme.surface_container_highest,
            theme.canvas,
            wash::limit(dark),
        ];
        let usual = |role: Color| measure(encoded(role));
        let ink = text.map_or_else(|| usual(self.on_surface), measure);
        // The second ink has the hue of the first and the tone it has by itself.
        let quiet = Hct {
            tone: usual(self.on_surface_variant).tone,
            ..ink
        };
        theme.on_surface = told(ink, &grounds, dark, contrast::TEXT);
        theme.on_surface_variant = told(quiet, &grounds, dark, contrast::TEXT);
        let edge = Hct {
            tone: usual(self.outline).tone,
            ..ink
        };
        theme.outline = told(edge, &grounds[..2], dark, contrast::LARGE);
        for (role, on) in [
            (&mut theme.on_primary_container, theme.primary_container),
            (&mut theme.on_secondary_container, theme.secondary_container),
        ] {
            *role = told(ink, &[on], dark, contrast::TEXT);
        }
        theme
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All that anybody could write, sensible or not.
    fn wild() -> impl Iterator<Item = (bool, Option<Rgb>, Option<Rgb>)> {
        let shades = (0..6)
            .flat_map(|r| (0..6).flat_map(move |b| [0, 90, 255].map(|g| [r * 51, g, b * 51])));
        let all: Vec<_> = shades
            .map(|[r, g, b]| Rgb::from_u32(r << 16 | g << 8 | b))
            .collect();
        let other = |at: usize| all.get((at * 37 + 11) % all.len()).copied();
        let pairs: Vec<_> = (0..all.len())
            .flat_map(|at| {
                let (one, two) = (all.get(at).copied(), other(at));
                [(one, two), (one, None), (None, two)]
            })
            .collect();
        [true, false]
            .into_iter()
            .flat_map(move |dark| pairs.clone().into_iter().map(move |(s, t)| (dark, s, t)))
    }

    #[test]
    fn text_is_read_in_whatever_colours_are_written_down() {
        for (dark, surface, text) in wild() {
            let t = Theme::neutral(dark, false).with_own(surface, text);
            let grounds = [
                t.canvas,
                t.surface,
                t.surface_container,
                t.surface_container_high,
                t.surface_container_highest,
                wash::limit(dark),
            ];
            for ground in grounds {
                for ink in [t.on_surface, t.on_surface_variant] {
                    let ratio = contrast::ratio(ink, ground);
                    assert!(
                        ratio >= contrast::TEXT,
                        "{ratio:.2} in {surface:?} {text:?}"
                    );
                }
            }
            for (ink, on) in [
                (t.on_primary_container, t.primary_container),
                (t.on_secondary_container, t.secondary_container),
            ] {
                assert!(
                    contrast::ratio(ink, on) >= contrast::TEXT,
                    "{surface:?} {text:?}"
                );
            }
        }
    }

    #[test]
    fn a_sensible_colour_is_taken_as_it_is_written() {
        let (surface, text) = (0x1b_1d23, 0xf2_ecdf);
        let t = Theme::neutral(true, false)
            .with_own(Some(Rgb::from_u32(surface)), Some(Rgb::from_u32(text)));
        let near = |a: Color, b: u32| {
            let b = Color::srgb(b);
            (a.r - b.r).abs() + (a.g - b.g).abs() + (a.b - b.b).abs() < 0.02
        };
        assert!(near(t.surface, surface), "{:?}", t.surface);
        assert!(near(t.on_surface, text), "{:?}", t.on_surface);
        // What lies on it is lighter, what is behind it darker.
        let light = contrast::luminance;
        assert!(light(t.surface_container_high) > light(t.surface));
        assert!(light(t.canvas) < light(t.surface));
    }

    #[test]
    fn nothing_written_changes_nothing_and_high_contrast_stays() {
        for dark in [true, false] {
            let plain = Theme::neutral(dark, false);
            assert_eq!(plain.with_own(None, None), plain);
            let loud = Theme::neutral(dark, true);
            let red = Some(Rgb::from_u32(0xff_0000));
            assert_eq!(loud.with_own(red, red), loud);
        }
    }
}
