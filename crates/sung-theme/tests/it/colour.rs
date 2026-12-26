//! The promises the interface rests on: tones are exact, hues survive, and every ink clears its
//! contrast floor on every surface it is drawn on, whatever the cover.

use sung_theme::hct::{Rgb, contrast, measure, solve, tone_of};
use sung_theme::{ACCENTS, Scheme, Theme, Variant};

const SOURCES: [u32; 11] = [
    0xff_0000, 0x00_ff00, 0x00_00ff, 0x96_4829, 0x1f_4f6b, 0xd9_8324, 0x3d_2a52, 0x4f_a3a5,
    0xff_ffff, 0x00_0000, 0x7f_7f7f,
];
const VARIANTS: [Variant; 5] = [
    Variant::Neutral,
    Variant::TonalSpot,
    Variant::Vibrant,
    Variant::Expressive,
    Variant::Content,
];

fn hue_gap(a: f64, b: f64) -> f64 {
    let gap = (a - b).rem_euclid(360.0);
    gap.min(360.0 - gap)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a channel is between 0 and 1"
)]
fn hex(color: Rgb) -> u32 {
    let channel = |v: f64| (v * 255.0).round() as u32;
    channel(color.r) << 16 | channel(color.g) << 8 | channel(color.b)
}

#[test]
fn a_requested_tone_is_the_tone_returned() {
    for hue in (0..360).step_by(24) {
        for chroma in [4.0, 16.0, 36.0, 80.0] {
            for tone in [0.0, 6.0, 12.0, 30.0, 50.0, 80.0, 90.0, 98.0, 100.0] {
                let got = tone_of(solve(f64::from(hue), chroma, tone));
                assert!(
                    (got - tone).abs() < 0.5,
                    "{hue}/{chroma}: {tone} became {got}"
                );
            }
        }
    }
}

#[test]
fn a_hue_survives_the_solver() {
    for hue in (0..360).step_by(12) {
        for tone in [20.0, 40.0, 60.0, 80.0] {
            let back = measure(solve(f64::from(hue), 36.0, tone));
            assert!(back.chroma > 1.0);
            assert!(hue_gap(back.hue, f64::from(hue)) < 2.0, "{hue}: {back:?}");
        }
    }
}

/// Values published by material-color-utilities for its default baseline source, #6750A4 (the
/// Material baseline tones differ by at most a unit per channel from rounding).
#[test]
fn measuring_agrees_with_the_reference_implementation() {
    let red = measure(Rgb::from_u32(0xff_0000));
    assert!((red.hue - 27.408).abs() < 0.05, "{red:?}");
    assert!((red.chroma - 113.36).abs() < 0.2, "{red:?}");
    assert!((red.tone - 53.23).abs() < 0.05, "{red:?}");
    let blue = measure(Rgb::from_u32(0x00_00ff));
    assert!((blue.hue - 282.788).abs() < 0.05, "{blue:?}");
    assert!((blue.chroma - 87.23).abs() < 0.2, "{blue:?}");
}

fn assert_readable(s: &Scheme, context: &str) {
    let surfaces = [
        s.canvas,
        s.surface,
        s.surface_container_low,
        s.surface_container,
        s.surface_container_high,
        s.surface_container_highest,
    ];
    for surface in surfaces {
        for (name, ink) in [
            ("on_surface", s.on_surface),
            ("on_surface_variant", s.on_surface_variant),
            ("primary", s.primary),
        ] {
            let ratio = contrast(ink, surface);
            assert!(ratio >= 4.45, "{context}: {name} is {ratio}");
        }
    }
    for (name, ink, on) in [
        ("primary", s.on_primary, s.primary),
        ("secondary", s.on_secondary, s.secondary),
        ("tertiary", s.on_tertiary, s.tertiary),
        ("error", s.on_error, s.error),
        (
            "primary container",
            s.on_primary_container,
            s.primary_container,
        ),
        (
            "secondary container",
            s.on_secondary_container,
            s.secondary_container,
        ),
        (
            "tertiary container",
            s.on_tertiary_container,
            s.tertiary_container,
        ),
        ("error container", s.on_error_container, s.error_container),
        ("inverse", s.inverse_on_surface, s.inverse_surface),
        ("inverse accent", s.inverse_primary, s.inverse_surface),
    ] {
        let ratio = contrast(ink, on);
        assert!(ratio >= 4.45, "{context}: {name} is {ratio}");
    }
    assert!(contrast(s.outline, s.surface) >= 2.95, "{context}: outline");
}

#[test]
fn every_ink_reads_on_every_surface_it_is_drawn_on() {
    for source in SOURCES {
        for variant in VARIANTS {
            for dark in [false, true] {
                let s = Scheme::new(Rgb::from_u32(source), dark, variant, 0.0);
                assert_readable(&s, &format!("{source:06x} {variant:?} dark={dark}"));
            }
        }
    }
}

#[test]
fn the_default_is_black_and_white_and_reads() {
    for dark in [false, true] {
        let s = Scheme::neutral(dark);
        assert_readable(&s, &format!("neutral dark={dark}"));
        for (name, color) in s.roles() {
            let meaning = name.contains("tertiary") || name.contains("error");
            assert!(
                meaning
                    || [color.g, color.b]
                        .iter()
                        .all(|part| part.to_bits() == color.r.to_bits()),
                "{name} has a hue"
            );
        }
        assert!(
            tone_of(s.canvas) < tone_of(s.surface),
            "a pane lies on the canvas"
        );
    }
}

#[test]
fn containers_step_away_from_the_surface_in_order() {
    for dark in [false, true] {
        let s = Scheme::new(Rgb::from_u32(0x96_4829), dark, Variant::Content, 0.0);
        let ladder = [
            s.surface_container_lowest,
            s.surface_container_low,
            s.surface_container,
            s.surface_container_high,
            s.surface_container_highest,
        ]
        .map(tone_of);
        for pair in ladder.windows(2) {
            assert_eq!(pair[1] > pair[0], dark, "{ladder:?}");
        }
    }
}

#[test]
fn asking_for_contrast_gives_more_of_it() {
    let source = Rgb::from_u32(0x4f_a3a5);
    let ratio = |level| {
        let s = Scheme::new(source, true, Variant::TonalSpot, level);
        contrast(s.outline, s.surface)
    };
    assert!(ratio(0.0) + 0.5 < ratio(0.5) && ratio(0.5) + 0.5 < ratio(1.0));
}

#[test]
fn only_the_content_variant_shows_the_cover_as_it_is() {
    let source = Rgb::from_u32(0xd9_8324);
    let container = |variant| hex(Scheme::new(source, false, variant, 0.0).primary_container);
    let near = |a: u32, b: u32| {
        (0..3).all(|i| ((a >> (8 * i)) & 0xff).abs_diff((b >> (8 * i)) & 0xff) <= 3)
    };
    assert!(near(container(Variant::Content), 0xd9_8324));
    assert!(!near(container(Variant::TonalSpot), 0xd9_8324));
}

/// The theme works out only the colours it takes, and they have to be those of the whole scheme.
#[test]
fn an_accent_is_that_of_the_whole_scheme() {
    let own = ACCENTS.map(|(_, rgb)| rgb);
    for source in SOURCES.into_iter().chain(own).map(Rgb::from_u32) {
        for (dark, high) in [(false, false), (true, false), (false, true), (true, true)] {
            let level = if high { 1.0 } else { 0.0 };
            let whole = Theme::new(&Scheme::new(source, dark, Variant::Content, level), dark);
            let theme = Theme::neutral(dark, high).with_accent(source);
            let context = format!("{source:?} dark={dark} high={high}");
            assert_eq!(theme.accent, whole.primary, "{context}");
            assert_eq!(theme.primary, whole.primary, "{context}");
            assert_eq!(theme.on_accent, whole.on_primary, "{context}");
            assert_eq!(theme.on_primary, whole.on_primary, "{context}");
            let usual = Theme::new(&Scheme::new(source, dark, Variant::TonalSpot, level), dark);
            let containers = |t: &Theme| {
                let secondary = (t.secondary_container, t.on_secondary_container);
                // With high contrast what is chosen stays the loudest ink there.
                let secondary = (!high).then_some(secondary);
                (t.primary_container, t.on_primary_container, secondary)
            };
            assert_eq!(containers(&theme), containers(&usual), "{context}");
            let whole = Theme::new(&Scheme::new(source, dark, Variant::Content, 0.0), dark);
            let theme = Theme::neutral(dark, high);
            let covered = theme.with_cover(source);
            if covered != theme {
                assert_eq!(covered.accent, whole.primary, "{context}");
                assert_eq!(covered.on_accent, whole.on_primary, "{context}");
            }
        }
    }
}

/// A window takes its accent from the cover whenever it is built, and Settings one for every
/// colour there is to choose. The whole scheme looks for its tertiary all around the wheel.
#[test]
fn an_accent_costs_a_fraction_of_the_content_scheme() {
    let source = Rgb::from_u32(0x4f_a3a5);
    // The best of some runs, so whatever else the machine does is left out.
    let best = |work: &dyn Fn()| {
        let runs = (0..20).map(|_| {
            let begin = std::time::Instant::now();
            work();
            begin.elapsed()
        });
        runs.min().unwrap()
    };
    let theme = Theme::neutral(true, false);
    let whole = best(&|| {
        std::hint::black_box(Scheme::new(source, true, Variant::Content, 0.0));
    });
    let cover = best(&|| {
        std::hint::black_box(theme.with_cover(source));
    });
    let own = best(&|| {
        std::hint::black_box(theme.with_accent(source));
    });
    assert!(cover * 10 < whole, "{cover:?} of {whole:?}");
    assert!(own * 5 < whole, "{own:?} of {whole:?}");
}

/// None of the colours to choose from is another one over again.
#[test]
fn the_accents_go_round_the_wheel() {
    let hues: Vec<f64> = ACCENTS
        .iter()
        .map(|(name, rgb)| {
            let is = measure(Rgb::from_u32(*rgb));
            assert!((is.tone - 40.0).abs() < 0.5, "{name}: {is:?}");
            assert!(is.chroma > 34.0, "{name} is dull: {is:?}");
            is.hue
        })
        .collect();
    for (a, b) in hues.iter().zip(hues.iter().cycle().skip(1)) {
        assert!((b - a).rem_euclid(360.0) >= 30.0, "{hues:?}");
    }
}
