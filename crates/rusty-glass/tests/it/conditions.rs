//! What glass does with the page under it and with what the person asked for, in pixels.

use rune::{Color, Cx, El};
use rusty_glass::material3::{Scheme, Seed};
use rusty_glass::{
    BODY_CONTRAST, Edge, Env, Glass, SYMBOL_CONTRAST, Stage, Variant, hard_scroll_edge, shape,
};

use crate::history::Bare;
use crate::rig::{Dice, Picture, Rig, State, contrast, grey};

const SIZE: (f32, f32) = (296.0, 116.0);
/// Where the bar and the button beside it stand.
const TOP: f32 = 32.0;
const BAR: [f32; 2] = [24.0, 176.0];
const BUTTON: [f32; 2] = [208.0, 64.0];
const HEIGHT: f32 = 52.0;

/// A bar and a button of the same glass over the page of `round`.
fn over_pages(state: &State) -> El {
    let whole = || rune::el().absolute(0.0, 0.0).w_full().h_full();
    let ground = match state.round {
        0 => whole().fill(Color::WHITE),
        1 => whole().fill(Color::BLACK),
        2 => whole().fill(grey(0.5)),
        3 => whole().fill(Color::srgb(0x00ff_e000)),
        // Fine lines, as text has them.
        _ => (0..74_u8).fold(whole().fill(Color::WHITE), |ground, line| {
            ground.child(
                rune::el()
                    .absolute(f32::from(line) * 4.0, 0.0)
                    .size(2.0, SIZE.1)
                    .fill(Color::BLACK),
            )
        }),
    };
    let mut group = state.glass.group("bar");
    let mut row = rune::row().gap(BUTTON[0] - BAR[0] - BAR[1]);
    for (key, [_, width]) in [("bar", BAR), ("button", BUTTON)] {
        let piece = group.piece(key, state.quiet).size(width, HEIGHT).pill();
        row = row.child(piece.label(key).on_press(|_: &mut State| {}).el());
    }
    let glass = rune::row().absolute(BAR[0], TOP).child(group.el(row));
    rune::el().w_full().h_full().child(ground).child(glass)
}

const PAGES: usize = 5;

fn rig(glass: Glass) -> Option<Rig> {
    Rig::new(SIZE, 1.0, |state| {
        state.view = over_pages;
        state.quiet = glass;
    })
}

fn at(strength: f32) -> Env {
    Env {
        strength,
        ..Env::default()
    }
}

fn show(rig: &mut Rig, page: usize, glass: Glass, env: Env) -> Picture {
    rig.stepper.update(|state, _| {
        state.round = page;
        state.quiet = glass;
        state.env = Some(env);
    });
    rig.arrive();
    rig.picture()
}

/// The least contrast of `ink` where a line of text stands on the bar, or a symbol on the button.
fn least(picture: &Picture, words: bool, ink: Color) -> f32 {
    let ([left, width], margin, high) = if words {
        (BAR, 20.0, 18.0)
    } else {
        (BUTTON, 20.0, 24.0)
    };
    let mut found = f32::MAX;
    let mut y = TOP + (HEIGHT - high) * 0.5 + 0.5;
    let end = y + high;
    while y < end {
        let mut x = left + margin + 0.5;
        while x < left + width - margin {
            found = found.min(contrast(picture.colour(x, y), ink));
            x += 1.0;
        }
        y += 1.0;
    }
    found
}

#[test]
fn ink_can_be_read_in_pixels_under_every_condition() {
    let start = Glass::clear();
    let Some(mut rig) = rig(start) else {
        return;
    };
    let mut dice = Dice::new(11);
    let mut glasses = vec![Glass::clear()];
    let theme = [(grey(0.97), grey(0.09)), (grey(0.15), grey(0.94))];
    let random = (0..3).map(|_| (dice.colour(), dice.colour()));
    // Tones in the middle are where a quiet ink has the least room.
    let middle = [(grey(0.47), Color::BLACK), (grey(0.45), Color::WHITE)];
    for (tone, ink) in theme.into_iter().chain(middle).chain(random) {
        for glass in [Glass::regular(tone, ink), Glass::icon(tone, ink)] {
            glasses.extend([glass, glass.prominent()]);
        }
    }
    let away = Env {
        focused: false,
        ..Env::default()
    };
    let solid = Env {
        reduced_transparency: true,
        ..Env::default()
    };
    let strong = Env {
        increased_contrast: true,
        ..Env::default()
    };
    for glass in glasses {
        let words = glass.variant() == Variant::Regular;
        let floor = if words {
            BODY_CONTRAST
        } else {
            SYMBOL_CONTRAST
        };
        for env in [at(0.25), at(0.5), at(1.0), away, solid, strong] {
            for page in 0..PAGES {
                let picture = show(&mut rig, page, glass, env);
                let full = env.ink_at(&glass, 1.0);
                for ink in [full, env.ink_at(&glass, 0.6)] {
                    let found = least(&picture, words, ink);
                    assert!(
                        found >= floor,
                        "{found} of {floor} on page {page}, {env:?}, {glass:?}"
                    );
                }
                if env.increased_contrast {
                    // Black or white, as Apple's glass is then.
                    assert!(least(&picture, words, full) > 20.0, "{glass:?}");
                }
            }
        }
    }
}

/// One piece as high as a large button, over white.
fn high(state: &State) -> El {
    let mut group = state.glass.group("high");
    let piece = group.piece("high", state.quiet).size(128.0, 96.0);
    let glass = rune::row().child(piece.radius(28.0).el());
    let ground = rune::el().absolute(0.0, 0.0).w_full().h_full();
    rune::el()
        .w_full()
        .h_full()
        .child(ground.fill(Color::WHITE))
        .child(rune::row().absolute(80.0, 10.0).child(group.el(glass)))
}

#[test]
fn frosted_glass_on_its_opposite_is_even_and_not_a_smudge() {
    let Some(mut rig) = Rig::new(SIZE, 1.0, |state| {
        state.view = high;
        state.quiet = Glass::icon(grey(0.09), Color::WHITE).prominent();
        state.env = Some(at(0.25));
    }) else {
        return;
    };
    let picture = rig.picture();
    let (middle, near) = (picture.level(144.0, 58.0), picture.level(94.0, 58.0));
    assert!((near - middle).abs() < 9.0, "{near} beside {middle}");
}

#[test]
fn frosted_light_glass_shows_its_edge_on_a_light_page() {
    let glass = Glass::regular(grey(0.97), grey(0.09));
    let Some(mut rig) = rig(glass) else {
        return;
    };
    let picture = show(&mut rig, 0, glass, at(0.25));
    let x = BAR[0] + BAR[1] * 0.5;
    let inside = |from: f32| {
        (0..4_u8)
            .map(|step| picture.level(x, from + f32::from(step)))
            .fold(255.0, f32::min)
    };
    let (top, bottom) = (inside(TOP), inside(TOP + HEIGHT - 4.0));
    assert!(top < 238.0, "the top is only {top}");
    assert!(bottom < 230.0, "the bottom is only {bottom}");
}

#[test]
fn light_under_a_press_goes_on_into_the_piece_beside() {
    let glass = Glass::regular(grey(0.15), grey(0.94));
    let Some(mut rig) = rig(glass) else {
        return;
    };
    let still = show(&mut rig, 1, glass, at(0.5));
    let runtime = rig.stepper.runtime_mut();
    let from = (BAR[0] + BAR[1] - 6.0, TOP + 26.0);
    runtime.pointer_move(from.0, from.1);
    runtime.pointer_down(from.0, from.1);
    rig.frames(40);
    let pressed = rig.picture();
    let gain = |x: f32| pressed.level(x, TOP + 26.0) - still.level(x, TOP + 26.0);
    let [left, width] = BUTTON;
    let (near, far) = (gain(left + 20.0), gain(left + width - 14.0));
    assert!(near > 8.0, "only {near} beside the press");
    assert!(far < near * 0.5, "{far} at the far end, {near} beside");
}

#[test]
fn borders_are_shown_without_taking_the_glass_away() {
    let glass = Glass::regular(grey(0.97), grey(0.09));
    let Some(mut rig) = rig(glass) else {
        return;
    };
    let bare = show(&mut rig, 4, glass, at(0.5));
    let lined = show(
        &mut rig,
        4,
        glass,
        Env {
            show_borders: true,
            ..at(0.5)
        },
    );
    let x = BAR[0] + BAR[1] * 0.5;
    for y in [TOP, TOP + HEIGHT - 1.0] {
        let line = contrast(lined.colour(x + 0.5, y + 0.5), grey(0.09));
        assert!(line < 1.5, "the line is not in the ink at {y}: {line}");
    }
    for y in 4..48_u8 {
        let at = |picture: &Picture| picture.level(x, TOP + f32::from(y) + 0.5);
        assert!((at(&bare) - at(&lined)).abs() < 1.0, "it changed at {y}");
    }
}

/// The light under a press is there, and does not flash.
#[test]
fn a_press_is_faint_where_bright_effects_are_reduced() {
    let glass = Glass::icon(grey(0.09), Color::WHITE);
    let Some(mut rig) = rig(glass) else {
        return;
    };
    let mut lit = |reduced_bright_effects: bool| {
        let env = Env {
            reduced_bright_effects,
            ..at(0.5)
        };
        let x = BUTTON[0] + BUTTON[1] * 0.5;
        let y = TOP + 12.0;
        let rest = show(&mut rig, 1, glass, env).level(x, y);
        let runtime = rig.stepper.runtime_mut();
        runtime.pointer_move(x, y);
        runtime.pointer_down(x, y);
        rig.frames(40);
        let held = rig.picture().level(x, y);
        rig.stepper.runtime_mut().pointer_up(x, y);
        rig.frames(60);
        held - rest
    };
    let (full, faint) = (lit(false), lit(true));
    assert!(full > 12.0, "no light: {full}");
    assert!((1.0..0.5 * full).contains(&faint), "{faint} of {full}");
}

/// A page of `paper` with content of the opposite end of the scale under both ends.
fn ended(paper: Color, content: Color) -> El {
    rune::el()
        .w_full()
        .h_full()
        .child(
            rune::el()
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .fill(content),
        )
        .child(hard_scroll_edge(Edge::Top, paper, 40.0))
        .child(hard_scroll_edge(Edge::Bottom, paper, 30.0))
}

#[test]
fn a_hard_end_is_even_and_can_be_written_on() {
    // On light paper and on dark, with an ink as quiet as a theme's secondary text.
    let light: fn(&State) -> El = |_| ended(grey(0.97), Color::BLACK);
    let dark: fn(&State) -> El = |_| ended(grey(0.10), Color::WHITE);
    for (view, paper, ink) in [
        (light, grey(0.97), grey(0.30)),
        (dark, grey(0.10), grey(0.75)),
    ] {
        let Some(mut rig) = Rig::new(SIZE, 1.0, |state| state.view = view) else {
            return;
        };
        let picture = rig.picture();
        let level = |y: f32| picture.level(150.0, y + 0.5);
        for (from, to) in [(0_u8, 40_u8), (86, 116)] {
            for y in from..to {
                assert!((level(f32::from(y)) - level(f32::from(from))).abs() < 1.5);
                let found = contrast(picture.colour(150.0, f32::from(y) + 0.5), ink);
                assert!(found >= BODY_CONTRAST, "{found} at {y}");
            }
        }
        // It ends at once, and what scrolls there is not touched.
        for (inside, outside) in [(39.0, 40.0), (86.0, 85.0)] {
            assert!((level(inside) - level(outside)).abs() > 180.0);
            assert!((level(outside) - level(60.0)).abs() < 1.0);
        }
        // Something can still be seen to scroll.
        assert!(contrast(picture.colour(150.0, 20.0), paper) > 1.02);
    }
}

#[test]
fn corners_inside_a_corner_share_its_centre() {
    let near = |a: f32, b: f32| (a - b).abs() < 1e-6;
    assert!(near(shape::concentric(26.0, 6.0, 0.0), 20.0));
    // Far inside it is as round as asked, and never less than square.
    assert!(near(shape::concentric(26.0, 40.0, 8.0), 8.0));
    assert!(near(shape::concentric(26.0, 40.0, -3.0), 0.0));
    // What sticks out is not rounder than what it sticks out of.
    assert!(near(shape::concentric(26.0, -10.0, 0.0), 26.0));
}

#[test]
fn the_page_chooses_between_light_and_dark_glass() {
    let light = Glass::regular(grey(0.97), grey(0.09));
    let dark = Glass::regular(grey(0.15), grey(0.94));
    let on = |behind| Glass::suited(light, dark, behind);
    assert_eq!(on(Color::WHITE), light);
    assert_eq!(on(grey(0.5)), light);
    assert_eq!(on(grey(0.4)), dark);
    assert_eq!(on(Color::srgb(0x00ff_e000)), light);
    assert_eq!(on(Color::srgb(0x0000_2a80)), dark);
}

/// Whoever asks the system for more contrast gets it in the colours of the page too, and an app that
/// has a level of its own keeps it otherwise.
#[test]
fn a_seed_hears_what_the_system_asks_for() {
    #[derive(Default)]
    struct App(Stage, std::cell::Cell<Option<Scheme>>);
    let seed = Seed::new(Color::srgb(0x0067_50a4)).contrast(0.5);
    let view = |app: &App, cx: &mut Cx<App>| {
        let seed = Seed::new(Color::srgb(0x0067_50a4)).contrast(0.5);
        app.1.set(Some(seed.system_contrast(cx).scheme(false)));
        rune::el()
    };
    let mut rig = Bare::new(App::default(), view, |app| &app.0);
    for more in [false, true, false] {
        rig.runtime.set_system_increased_contrast(more);
        rig.rest();
        let wanted = if more { seed.contrast(1.0) } else { seed };
        assert_eq!(rig.runtime.state.1.get(), Some(wanted.scheme(false)));
    }
}
