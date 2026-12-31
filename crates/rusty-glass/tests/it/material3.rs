//! Material's tokens, against what Material publishes.

use rune::color::srgb_encode;
use rune::{Color, Spring, TextStyle};
use rusty_glass::material3::{
    Elevation, Hct, MotionScheme, Role, Scheme, Seed, Style, TonalPalette, WindowClass, shape,
    state, type_scale,
};
use rusty_glass::{BODY_CONTRAST, Env, SYMBOL_CONTRAST};

use crate::rig::{Dice, contrast};

/// Without the alpha.
fn hex(color: Color) -> String {
    color.hex().get(1..7).unwrap().to_owned()
}

/// Every role as material-color-utilities gives it, at commit e7dd2e6 with `specVersion: '2025'`
/// and `platform: 'phone'`. A line is a seed, a style, a theme, a level of contrast and the colours
/// in the order of [`Scheme::roles`].
#[test]
fn schemes_are_those_of_material_color_utilities() {
    let mut lines = 0;
    for line in include_str!("material3.txt").lines() {
        let mut words = line.split(' ');
        let mut next = || words.next().unwrap();
        let seed = Color::srgb(u32::from_str_radix(next(), 16).unwrap());
        let name = next();
        let style = Style::ALL
            .into_iter()
            .find(|style| format!("{style:?}") == name);
        let dark = next() == "dark";
        let level = next().parse().unwrap();
        let scheme = Seed::new(seed)
            .style(style.unwrap())
            .contrast(level)
            .scheme(dark);
        let mut roles = 0;
        for ((role, color), wanted) in scheme.roles().zip(words) {
            let case = line.get(..30).unwrap();
            assert_eq!(hex(color), wanted, "{role} of {case}");
            roles += 1;
        }
        assert_eq!(roles, scheme.roles().count());
        lines += 1;
    }
    assert_eq!(lines, 120);
}

/// `hct_test.ts` in material-color-utilities.
#[test]
fn colours_measure_as_they_should() {
    for (color, hue, chroma, tone) in [
        (0xff_0000, 27.408, 113.358, 53.241),
        (0x00_ff00, 142.139, 108.410, 87.737),
        (0x00_00ff, 282.788, 87.231, 32.297),
        (0xff_ffff, 209.492, 2.869, 100.0),
    ] {
        let is = Hct::of(Color::srgb(color));
        assert!((is.hue - hue).abs() < 0.01, "{color:06x}: {is:?}");
        assert!((is.chroma - chroma).abs() < 0.01, "{color:06x}: {is:?}");
        assert!((is.tone - tone).abs() < 0.01, "{color:06x}: {is:?}");
    }
}

/// More chroma than there is gives the most there is, at the hue and tone that were asked for.
#[test]
fn too_much_chroma_keeps_the_hue_and_the_tone() {
    for hue in (0..360).step_by(15) {
        for tone in (5..=95).step_by(5) {
            let asked = Hct {
                hue: f64::from(hue),
                chroma: 200.0,
                tone: f64::from(tone),
            };
            let is = Hct::of(asked.color());
            assert!((is.tone - asked.tone).abs() < 0.5, "{asked:?}: {is:?}");
            // Eight bits hold the hue of a pale colour only roughly.
            let gap = (is.hue - asked.hue).rem_euclid(360.0);
            let off = gap.min(360.0 - gap).to_radians() * is.chroma;
            assert!(off < 1.0, "{asked:?}: {is:?}");
            assert!(is.chroma > 4.0, "{asked:?}: {is:?}");
        }
    }
}

/// A seed can come from anywhere, also from a division by zero.
#[test]
fn odd_numbers_make_a_scheme() {
    let odd = Color {
        r: f32::NAN,
        g: f32::INFINITY,
        b: -3.0,
        a: 0.0,
    };
    for style in Style::ALL {
        for level in [f32::NAN, 9.0, -9.0] {
            let scheme = Seed::new(odd).style(style).contrast(level).scheme(true);
            let same = Seed::new(Color::srgb(0x0000_ff00)).style(style);
            let level = if level.is_nan() { 0.0 } else { level / 9.0 };
            assert_eq!(scheme, same.contrast(level).scheme(true));
        }
    }
    for (hue, chroma, tone) in [
        (f64::NAN, 10.0, 50.0),
        (f64::INFINITY, 10.0, 50.0),
        (10.0, f64::NAN, 50.0),
        (10.0, f64::INFINITY, 50.0),
        (-3000.0, 40.0, 50.0),
        (10.0, 40.0, f64::NAN),
        (10.0, 40.0, 1e9),
    ] {
        let color = Hct { hue, chroma, tone }.color();
        let channels = [color.r, color.g, color.b];
        assert!(
            channels.iter().all(|v| (0.0..=1.0).contains(v)),
            "{color:?}"
        );
    }
}

fn some_schemes() -> Vec<Scheme> {
    let mut dice = Dice::new(11);
    let mut all = Vec::new();
    for _ in 0..12 {
        let seed = Seed::new(dice.colour());
        for style in Style::ALL {
            for level in [0.0, 1.0] {
                all.extend(
                    [false, true].map(|dark| seed.style(style).contrast(level).scheme(dark)),
                );
            }
        }
    }
    all
}

#[test]
fn text_can_be_read_on_every_surface_it_belongs_on() {
    for s in some_schemes() {
        for (name, ground) in s.roles().filter(|(name, _)| name.starts_with("surface")) {
            for ink in [s.on_surface, s.on_surface_variant, s.primary, s.error] {
                let ratio = contrast(ink, ground);
                // A rounded colour can lie a hair under what its tone was chosen for.
                assert!(ratio >= 4.45, "{ratio} on {name} of {s:?}");
            }
        }
        for role in Role::ALL {
            let fill = s.fill(role);
            assert!(contrast(fill.color, fill.ink) >= 4.45, "{role:?} of {s:?}");
        }
    }
}

#[test]
fn a_scheme_becomes_glass_that_can_be_read() {
    for s in some_schemes() {
        for (glass, floor) in [
            (s.glass(), BODY_CONTRAST),
            (s.glass_prominent(), BODY_CONTRAST),
            (s.glass_icon(), SYMBOL_CONTRAST),
            (s.glass_icon_prominent(), SYMBOL_CONTRAST),
        ] {
            assert!(glass.worst_contrast() >= floor, "{glass:?}");
        }
    }
}

/// Where glass is solid it is Material's own surface with Material's own ink, unless the ink is
/// too weak for glass or the surface leaves no room for the light on the rim.
#[test]
fn solid_glass_is_the_surface_of_its_role() {
    let solid = Env {
        reduced_transparency: true,
        ..Env::default()
    };
    let mut kept = 0;
    for s in some_schemes() {
        for role in Role::ALL {
            let fill = s.fill(role);
            for glass in [fill.glass(), fill.glass_icon()] {
                let lightest = [fill.color.r, fill.color.g, fill.color.b]
                    .into_iter()
                    .fold(0.0, f32::max);
                if srgb_encode(lightest) < 0.95 {
                    assert_eq!(hex(solid.fill(&glass, 0.0)), hex(fill.color), "{role:?}");
                }
                if contrast(fill.color, fill.ink) > 7.8 {
                    assert_eq!(hex(glass.ink()), hex(fill.ink), "{role:?}");
                    kept += 1;
                }
            }
        }
    }
    assert!(kept > 2000, "{kept}");
}

/// The ink on a red container is dark red. Black would do as well, and say nothing.
#[test]
fn ink_keeps_its_hue_on_glass() {
    let mut dice = Dice::new(5);
    for _ in 0..40 {
        let fill = Seed::new(dice.colour())
            .scheme(false)
            .fill(Role::ErrorContainer);
        let (is, wanted) = (Hct::of(fill.glass().ink()), Hct::of(fill.ink));
        assert!(wanted.chroma > 30.0, "{wanted:?}");
        assert!(is.chroma > 12.0, "{is:?} for {wanted:?}");
    }
}

#[test]
fn below_the_usual_contrast_glass_still_keeps_its_own() {
    let s = Seed::new(Color::srgb(0x0067_50a4))
        .style(Style::Content)
        .contrast(-1.0)
        .scheme(false);
    let fill = s.fill(Role::PrimaryContainer);
    assert!(contrast(fill.color, fill.ink) < BODY_CONTRAST);
    assert!(fill.glass().worst_contrast() >= BODY_CONTRAST);
}

#[test]
fn a_palette_has_the_tones_it_is_asked_for() {
    let violet = TonalPalette::of(Color::srgb(0x0067_50a4));
    let tones = [10.0, 40.0, 90.0].map(|tone| Hct::of(violet.tone(tone)).tone);
    for (is, wanted) in tones.into_iter().zip([10.0, 40.0, 90.0]) {
        assert!((is - wanted).abs() < 0.3, "{is}");
    }
    assert_eq!(hex(violet.tone(0.0)), "000000");
    assert_eq!(hex(violet.tone(100.0)), "ffffff");
}

/// `TypeScaleTokens.kt`: size, line height, tracking, weight and emphasized weight.
#[test]
fn type_is_set_as_material_sets_it() {
    let published: [(&str, [f32; 5]); 15] = [
        ("display large", [57.0, 64.0, -0.25, 400.0, 500.0]),
        ("display medium", [45.0, 52.0, 0.0, 400.0, 500.0]),
        ("display small", [36.0, 44.0, 0.0, 400.0, 500.0]),
        ("headline large", [32.0, 40.0, 0.0, 400.0, 500.0]),
        ("headline medium", [28.0, 36.0, 0.0, 400.0, 500.0]),
        ("headline small", [24.0, 32.0, 0.0, 400.0, 500.0]),
        ("title large", [22.0, 28.0, 0.0, 400.0, 500.0]),
        ("title medium", [16.0, 24.0, 0.15, 500.0, 700.0]),
        ("title small", [14.0, 20.0, 0.1, 500.0, 700.0]),
        ("body large", [16.0, 24.0, 0.5, 400.0, 500.0]),
        ("body medium", [14.0, 20.0, 0.25, 400.0, 500.0]),
        ("body small", [12.0, 16.0, 0.4, 400.0, 500.0]),
        ("label large", [14.0, 20.0, 0.1, 500.0, 700.0]),
        ("label medium", [12.0, 16.0, 0.5, 500.0, 700.0]),
        ("label small", [11.0, 16.0, 0.5, 500.0, 700.0]),
    ];
    for ((name, [size, line, tracking, weight, strong]), pair) in
        published.into_iter().zip(type_scale::ALL.chunks(2))
    {
        let style = |weight| TextStyle::new(size, weight).lh(line).tracking(tracking);
        assert_eq!(pair, [style(weight), style(strong)], "{name}");
    }
}

/// How far past its target a spring goes, as a share of the way.
fn overshoot(spring: Spring) -> f32 {
    (0_u16..4000)
        .map(|ms| spring.sample(0.0, 0.0, 1.0, f32::from(ms) / 2000.0).0 - 1.0)
        .fold(0.0, f32::max)
}

/// `ExpressiveMotionTokens.kt` and `StandardMotionTokens.kt`: damping and stiffness.
#[test]
fn springs_are_as_stiff_and_as_damped_as_published() {
    let of = |m: MotionScheme| {
        [
            m.fast_spatial,
            m.default_spatial,
            m.slow_spatial,
            m.fast_effects,
            m.default_effects,
            m.slow_effects,
        ]
    };
    let effects = [(1.0, 3800.0), (1.0, 1600.0), (1.0, 800.0)];
    for (scheme, spatial) in [
        (
            MotionScheme::EXPRESSIVE,
            [(0.6, 800.0), (0.8, 380.0), (0.8, 200.0)],
        ),
        (
            MotionScheme::STANDARD,
            [(0.9, 1400.0), (0.9, 700.0), (0.9, 300.0)],
        ),
    ] {
        let published = spatial.into_iter().chain(effects);
        for (spring, (damping, stiffness)) in of(scheme).into_iter().zip(published) {
            let off = (spring.stiffness() - stiffness).abs();
            assert!(
                off < stiffness * 0.001,
                "{} for {stiffness}",
                spring.stiffness()
            );
            // exp(-pi z / sqrt(1 - z^2)), which is nothing at 1.
            let past = if damping < 1.0 {
                (-std::f32::consts::PI * damping / (1.0_f32 - damping * damping).sqrt()).exp()
            } else {
                0.0
            };
            let seen = overshoot(spring);
            assert!((seen - past).abs() < 0.001, "{seen} for {past}");
        }
    }
    assert_eq!(MotionScheme::default(), MotionScheme::EXPRESSIVE);
}

#[test]
fn a_higher_surface_casts_a_larger_shadow() {
    use Elevation::{Level0, Level1, Level2, Level3, Level4, Level5};
    let levels = [Level0, Level1, Level2, Level3, Level4, Level5];
    assert_eq!(
        levels.map(Elevation::height),
        [0.0, 1.0, 3.0, 6.0, 8.0, 12.0]
    );
    let [key, ambient] = Level3.shadows(Color::BLACK);
    let numbers = |s: rune::Shadow| [s.y, s.blur, s.spread, s.color.a];
    assert_eq!(numbers(key), [1.0, 3.0, 0.0, 0.3]);
    assert_eq!(numbers(ambient), [4.0, 8.0, 3.0, 0.15]);
    assert!(
        Level0
            .shadows(Color::BLACK)
            .iter()
            .all(|s| s.color.a <= 0.0)
    );
    let reach = |level: Elevation| {
        let [_, ambient] = level.shadows(Color::BLACK);
        ambient.y + ambient.blur + ambient.spread
    };
    assert!(levels.is_sorted_by(|low, high| reach(*low) < reach(*high)));
}

#[test]
fn a_layer_is_ink_over_a_fill() {
    let fill = state::layer(Color::WHITE, Color::BLACK, state::HOVER);
    assert_eq!(hex(fill), "ebebeb");
    assert_eq!(hex(state::layer(Color::WHITE, Color::BLACK, 7.0)), "000000");
    assert_eq!(
        hex(state::layer(Color::WHITE, Color::BLACK, f32::NAN)),
        "ffffff"
    );
    let odd = Color {
        g: f32::NAN,
        ..Color::WHITE
    };
    let found = state::layer(odd, Color::BLACK, 0.0);
    assert!(found.g.abs() < 1e-6 && found.r > 0.99, "{found:?}");
}

#[test]
fn a_window_changes_class_at_the_published_widths() {
    use WindowClass::{Compact, Expanded, ExtraLarge, Large, Medium};
    for (width, class, margin, panes, pane) in [
        (0.0, Compact, 16.0, 1, 360.0),
        (599.0, Compact, 16.0, 1, 360.0),
        (600.0, Medium, 24.0, 1, 360.0),
        (839.0, Medium, 24.0, 1, 360.0),
        (840.0, Expanded, 24.0, 2, 360.0),
        (1199.0, Expanded, 24.0, 2, 360.0),
        (1200.0, Large, 24.0, 2, 412.0),
        (1600.0, ExtraLarge, 24.0, 3, 412.0),
        (f32::NAN, Compact, 16.0, 1, 360.0),
    ] {
        let is = WindowClass::of(width);
        assert_eq!((is, is.panes()), (class, panes), "{width}");
        assert!((is.margin() - margin).abs() < 1e-6, "{width}");
        assert!((is.pane() - pane).abs() < 1e-6, "{width}");
    }
    assert!(Large > Medium);
}

#[test]
fn nested_corners_share_a_centre_and_never_turn_inside_out() {
    let is = |a: f32, b: f32| assert!((a - b).abs() < 1e-6, "{a} for {b}");
    is(shape::inside(shape::EXTRA_LARGE, 8.0), 20.0);
    is(shape::inside(shape::SMALL, 12.0), 0.0);
    is(shape::full(56.0), 28.0);
}
