//! Every pair of ink and surface the interface uses, in every theme it can be in.

use rune::Color;
use rune::color::srgb_encode;
use sung_theme::contrast::{LARGE, TEXT, ratio};
use sung_theme::hct::{Hct, Rgb, measure};
use sung_theme::{Scheme, Theme, Tint, Variant, state, wash};

/// Neutral at both contrasts, and with the accent of covers and of choices that are difficult.
fn themes() -> Vec<(String, Theme)> {
    let mut out = Vec::new();
    for dark in [false, true] {
        for high in [false, true] {
            let neutral = Theme::neutral(dark, high);
            out.push((format!("neutral dark={dark} high={high}"), neutral));
            for source in [
                0xff_0000, 0xff_ff00, 0x00_ff66, 0x10_1080, 0x80_8080, 0xf8_f0ff,
            ] {
                let theme = neutral.with_cover(Rgb::from_u32(source));
                out.push((format!("cover {source:06x} dark={dark} high={high}"), theme));
                let theme = neutral.with_accent(Rgb::from_u32(source));
                out.push((
                    format!("accent {source:06x} dark={dark} high={high}"),
                    theme,
                ));
            }
        }
    }
    out
}

#[test]
fn text_reads_on_everything_it_sits_on() {
    let mut low = Vec::new();
    for (name, t) in themes() {
        let containers = [
            ("canvas", t.canvas),
            ("surface", t.surface),
            ("container_low", t.surface_container_low),
            ("container", t.surface_container),
            ("container_high", t.surface_container_high),
            ("container_highest", t.surface_container_highest),
        ];
        let mut pairs = vec![
            ("on_primary on primary", t.on_primary, t.primary),
            ("on_accent on accent", t.on_accent, t.accent),
            ("page play", t.on_primary_container, t.primary_container),
            (
                "what is chosen",
                t.on_secondary_container,
                t.secondary_container,
            ),
            ("snackbar", t.inverse_on_surface, t.inverse_surface),
            ("snackbar action", t.inverse_primary, t.inverse_surface),
            ("error", t.error, t.surface),
            (
                "on_error_container",
                t.on_error_container,
                t.error_container,
            ),
            (
                "artist name on its photo",
                Color::WHITE,
                Color::srgb(0x47_4747),
            ),
        ];
        for (surface, fill) in containers {
            pairs.push((surface, t.on_surface, fill));
            pairs.push((surface, t.on_surface_variant, fill));
            // The hovered and pressed fills take the ink's own side, which costs contrast.
            pairs.push((surface, t.on_surface, state::hovered(fill, t.on_surface)));
            pairs.push((surface, t.on_surface, state::pressed(fill, t.on_surface)));
        }
        for (what, ink, under) in pairs {
            let ratio = ratio(ink, under);
            if ratio < TEXT {
                low.push(format!("{name}: {what} {ratio:.2}"));
            }
        }
    }
    assert!(low.is_empty(), "under {TEXT}:1\n{}", low.join("\n"));
}

#[test]
fn outlines_show_on_every_container() {
    for (name, t) in themes() {
        for fill in [t.surface, t.surface_container, t.surface_container_highest] {
            let ratio = ratio(t.outline, fill);
            assert!(ratio >= LARGE, "{name}: outline {ratio:.2}");
        }
    }
}

#[test]
fn a_cover_takes_play_only_when_play_still_shows() {
    let neutral = Theme::neutral(true, false);
    let red = neutral.with_cover(Rgb::from_u32(0xff_0000));
    assert_ne!(red.accent, neutral.accent, "a strong cover colours play");
    for (name, t) in themes() {
        assert!(
            ratio(t.accent, t.surface) >= LARGE,
            "{name}: play is lost in the pane"
        );
        assert!(
            ratio(t.accent, wash::limit(t.dark)) >= LARGE,
            "{name}: play is lost on the page"
        );
    }
}

/// The person's colour is on what can be pressed and on nothing that holds music.
#[test]
fn an_accent_colours_controls_and_no_surface() {
    for dark in [false, true] {
        let neutral = Theme::neutral(dark, false);
        let red = Rgb::from_u32(0xc0_1010);
        let t = neutral.with_accent(red);
        let strength = |c: Color| c.r.max(c.g).max(c.b) - c.r.min(c.g).min(c.b);
        for fill in [t.primary, t.accent, t.secondary_container] {
            assert!(strength(fill) > 0.03, "dark={dark}: {fill:?} is grey");
        }
        // The red that was chosen, and not the brown the default scheme makes of it. On dark both
        // are the same light red: a screen has no stronger one of that tone.
        let brown = Theme::new(&Scheme::new(red, dark, Variant::TonalSpot, 0.0), dark);
        assert!(dark || strength(t.accent) > 1.3 * strength(brown.primary));
        let plain = |t: &Theme| {
            [
                t.canvas,
                t.surface,
                t.surface_container_highest,
                t.on_surface,
                t.outline,
            ]
        };
        assert_eq!(plain(&t), plain(&neutral));
    }
}

/// With high contrast every word has 7:1 (WCAG 1.4.6, "Contrast (Enhanced)"), the quiet ones too.
#[test]
fn high_contrast_reaches_the_quiet_words() {
    for dark in [false, true] {
        let t = Theme::neutral(dark, true);
        for (name, ground) in [
            ("canvas", t.canvas),
            ("surface", t.surface),
            ("container", t.surface_container),
            ("container_highest", t.surface_container_highest),
        ] {
            for ink in [t.on_surface, t.on_surface_variant] {
                let seen = ratio(ink, ground);
                assert!(seen >= 7.0, "dark={dark}, on {name}: {seen:.2}");
            }
        }
        // They are still two inks.
        assert!(ratio(t.on_surface, t.on_surface_variant) > 1.2);
    }
}

/// Any colour a site may name, with the words on it and on the shape beside them.
#[test]
fn a_colour_from_outside_can_be_written_on() {
    // Every mix of five steps of red, green and blue.
    let step = |n: u32| [0x00, 0x40, 0x80, 0xc0, 0xff][n as usize % 5];
    let all = (0..125).map(|n| (step(n / 25) << 16) | (step(n / 5) << 8) | step(n));
    let mut low = Vec::new();
    for source in all {
        for (dark, high) in [(false, false), (false, true), (true, false), (true, true)] {
            let tint = Tint::new(source, dark, high);
            let least = if high { 7.0 } else { TEXT };
            for (what, ground) in [("ground", tint.ground), ("figure", tint.figure)] {
                let found = ratio(tint.ink, ground);
                if found < least {
                    low.push(format!(
                        "{source:06x} dark={dark} high={high} {what} {found:.2}"
                    ));
                }
            }
        }
    }
    assert!(low.is_empty(), "{low:#?}");
}

/// Colours by chance, the same in every run.
fn sources() -> impl Iterator<Item = u32> {
    std::iter::successors(Some(0x2545_f491_u32), |last| {
        let mut next = *last;
        next ^= next << 13;
        next ^= next >> 17;
        next ^= next << 5;
        Some(next)
    })
    .map(|next| next >> 8)
}

/// Glass in the colour of a cover: the ink on it, and play's colour, which marks what is chosen there.
#[test]
fn glass_in_the_colour_of_any_cover_can_be_written_on() {
    let mut low = Vec::new();
    for source in sources().take(2_000).chain([0, 0x80_8080, 0xff_ffff]) {
        let source = Rgb::from_u32(source);
        for dark in [false, true] {
            let t = Theme::neutral(dark, false)
                .with_cover(source)
                .with_tint(source);
            let (tone, ink) = t.glass();
            for (what, found, least) in [
                ("ink", ratio(ink, tone), TEXT),
                ("mark", ratio(t.accent, tone), LARGE),
                ("ink on the mark", ratio(t.on_accent, t.accent), TEXT),
                (
                    "a toggle",
                    ratio(t.chosen(t.on_surface).1, t.chosen(t.on_surface).0),
                    TEXT,
                ),
                ("a level", ratio(t.primary, t.surface), LARGE),
            ] {
                if found < least {
                    low.push(format!("{source:?} dark={dark} {what} {found:.2}"));
                }
            }
        }
    }
    assert!(
        low.is_empty(),
        "{} {:#?}",
        low.len(),
        &low[..low.len().min(20)]
    );
}

/// A cover gives the glass its hue, and nothing else on the page. One without colour gives a grey,
/// and high contrast stays black and white.
#[test]
fn glass_has_the_hue_of_its_cover() {
    for source in sources().take(500).map(Rgb::from_u32) {
        for dark in [false, true] {
            let plain = Theme::neutral(dark, false);
            let t = plain.with_tint(source);
            assert_eq!((t.surface, t.on_surface), (plain.surface, plain.on_surface));
            let from = measure(source);
            let made = measured(t.glass().0);
            if from.chroma < 6.0 {
                assert!(made.chroma < 8.0, "{source:?} gave {made:?}");
                continue;
            }
            let apart = (made.hue - from.hue).abs();
            assert!(apart.min(360.0 - apart) < 12.0, "{source:?} gave {made:?}");
            assert!(made.chroma > 10.0, "{source:?} gave {made:?}");
            let high = Theme::neutral(dark, true);
            assert_eq!(high.with_tint(source), high);
        }
    }
}

fn measured(colour: Color) -> Hct {
    let [r, g, b] = [colour.r, colour.g, colour.b].map(|v| f64::from(srgb_encode(v)));
    measure(Rgb { r, g, b })
}
