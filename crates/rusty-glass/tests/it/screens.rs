//! What a person sees and does, on a real adapter. Every test measures pixels.

use rune::{Color, El, Key, KeyEvent, Mods};
use rusty_glass::{BODY_CONTRAST, Edge, Env, Glass, SYMBOL_CONTRAST, Selection, scroll_edge};

use crate::rig::{Picture, Rig, State, contrast, grey};

const SIZE: (f32, f32) = (320.0, 160.0);
/// Drawn on glass where a test wants to find the content again.
const MARK: Color = Color {
    r: 1.0,
    g: 0.0,
    b: 1.0,
    a: 1.0,
};

fn is_mark([r, g, b]: [u8; 3]) -> bool {
    r > 230 && b > 230 && g < 25
}

fn page(fill: Color) -> El {
    rune::el().absolute(0.0, 0.0).w_full().h_full().fill(fill)
}

fn window(page: El, glass: El) -> El {
    rune::el()
        .w_full()
        .h_full()
        .child(page)
        .child(rune::row().absolute(24.0, 32.0).child(glass))
}

/// Side buttons that come out of the middle one.
fn transport(state: &State) -> El {
    let mut group = state.glass.group("transport");
    let mut row = rune::row().gap(8.0);
    for (key, width) in [("back", 64.0), ("play", 128.0), ("next", 64.0)] {
        let mut piece = group.piece(key, state.quiet).size(width, 96.0).radius(28.0);
        if key != "play" {
            piece = piece.behind("play").shown(state.out);
        }
        let piece = piece
            .label(key)
            .on_press(move |state: &mut State| {
                state.log.push(key.to_owned());
                if key == "play" {
                    state.out = !state.out;
                }
            })
            .child(rune::el().size(16.0, 16.0).fill(MARK));
        row = row.child(piece.el());
    }
    group.el(row)
}

fn rig(scale: f32, setup: impl FnOnce(&mut State)) -> Option<Rig> {
    Rig::new(SIZE, scale, setup)
}

/// Sets how much glass there is and waits until it is there.
fn set_strength(rig: &mut Rig, strength: f32) {
    rig.stepper.update(|state, _| {
        state.env = Some(Env {
            strength,
            ..Env::default()
        });
    });
    rig.arrive();
}

fn on_white(state: &State) -> El {
    window(page(Color::WHITE), transport(state))
}

#[test]
fn motion_costs_one_run_of_the_view_and_ends() {
    let Some(mut rig) = rig(1.0, |s| s.view = on_white) else {
        return;
    };
    rig.settle();
    let before = rig.stepper.state().views.get();
    rig.click("play");
    rig.frames(6);
    assert!(rig.moving());
    let shown = rig.settle();
    assert!((20..150).contains(&shown), "{shown} frames");
    // Down, up and the change of state.
    let runs = rig.stepper.state().views.get() - before;
    assert!(runs <= 4, "the view ran {runs} times");
    assert!(!rig.moving());
}

/// Whether dark glass goes on from the left piece to the middle one and is narrower between the two
/// than on both sides of there. A gap is not a neck, nor is one body as high all along.
fn has_neck(picture: &Picture) -> bool {
    let tall = |x: u8| {
        let dark = |y: &u8| picture.level(f32::from(x), f32::from(*y)) < 200.0;
        (24..136).filter(dark).count()
    };
    // The middle one begins at 96, and what leaves it gets 8 points away.
    let tall: Vec<usize> = (56..120).map(tall).collect();
    let narrow = tall.iter().copied().min().unwrap_or(0);
    let at = tall.iter().position(|one| *one == narrow).unwrap_or(0);
    let (left, right) = tall.split_at(at);
    let clear = |side: &[usize]| side.iter().any(|one| *one >= narrow + 4);
    narrow > 0 && clear(left) && clear(right)
}

#[test]
fn pieces_travel_out_of_their_parent_and_back() {
    let Some(mut rig) = rig(1.0, |s| {
        s.view = on_white;
        // Glass as white as the page would hide the neck: only its edges would differ from paper.
        s.quiet = Glass::regular(grey(0.0), Color::WHITE);
    }) else {
        return;
    };
    rig.settle();
    let marks = |rig: &mut Rig| rig.picture().centre(is_mark).1;
    let closed = rig.picture();
    assert_eq!(marks(&mut rig), 256, "only the middle one shows");
    // Like a drop, out and home: two shapes with a neck between them, for long enough to be seen.
    for (out, shown) in [(true, 3), (false, 1)] {
        assert!(!has_neck(&rig.picture()));
        rig.click("play");
        let mut joined = 0;
        for _ in 0..60 {
            rig.frames(1);
            joined += usize::from(has_neck(&rig.picture()));
        }
        assert!(joined > 5, "out {out}: a neck for {joined} frames");
        rig.settle();
        assert_eq!(marks(&mut rig), shown * 256);
    }
    rig.stepper.runtime_mut().pointer_move(300.0, 150.0);
    rig.settle();
    assert!(
        rig.picture() == closed,
        "it does not come back to what it was"
    );
}

#[test]
fn a_piece_that_is_away_cannot_be_pressed() {
    let Some(mut rig) = rig(1.0, |s| s.view = on_white) else {
        return;
    };
    rig.arrive();
    rig.click("next");
    rig.arrive();
    assert_eq!(rig.stepper.state().log, [""; 0]);
    rig.click("play");
    rig.arrive();
    rig.click("next");
    rig.arrive();
    assert_eq!(rig.stepper.state().log, ["play", "next"]);
}

#[test]
fn glass_and_content_move_as_one() {
    for scale in [1.0, 1.25, 2.0] {
        let Some(mut rig) = rig(scale, |s| {
            s.view = on_white;
            s.out = true;
            s.quiet = Glass::regular(grey(0.1), Color::WHITE);
            // Solid: the light on a rim is no edge that a test can find to half a point.
            s.env = Some(Env {
                strength: 0.0,
                ..Env::default()
            });
        }) else {
            return;
        };
        rig.arrive();
        rig.press("play");
        let (mut least, mut most) = (f32::MAX, f32::MIN);
        for _ in 0..40 {
            rig.frames(1);
            let picture = rig.picture();
            // The left button gives way to the middle one, and its mark goes along.
            let row = 32.0 + 48.0;
            let edge = |mut x: f32, way: f32| {
                while picture.level(x, row) > 128.0 && (0.0..110.0).contains(&x) {
                    x += way / (scale * 2.0);
                }
                x
            };
            let left = edge(14.0, 1.0);
            // From the middle of the gap back to the left.
            let gap = (0..240_u8)
                .map(|step| 60.0 + f32::from(step) * 0.25)
                .find(|x| picture.level(*x, row) > 200.0)
                .unwrap();
            let glass = f32::midpoint(left, gap);
            let mut mark = (f32::MAX, f32::MIN);
            for step in 0..400_u16 {
                let x = 20.0 + f32::from(step) * 0.2;
                if is_mark(picture.at(x, row)) {
                    mark = (mark.0.min(x), mark.1.max(x));
                }
            }
            let mark = f32::midpoint(mark.0, mark.1);
            assert!(
                (glass - mark).abs() <= 1.0 / scale,
                "glass at {glass}, content at {mark}, scale {scale}"
            );
            (least, most) = (least.min(glass), most.max(glass));
        }
        assert!(most - least > 2.0, "nothing gave way: {least} to {most}");
    }
}

fn checkered(state: &State) -> El {
    let mut ground = page(Color::WHITE);
    for column in 0..20_u8 {
        for row in 0..10_u8 {
            if (column + row) % 2 == 0 {
                let (x, y) = (f32::from(column) * 16.0, f32::from(row) * 16.0);
                ground = ground.child(
                    rune::el()
                        .absolute(x, y)
                        .size(16.0, 16.0)
                        .fill(Color::BLACK),
                );
            }
        }
    }
    window(ground, transport(state))
}

/// Broad stripes of the strongest colours, which meet in no grey.
fn coloured(state: &State) -> El {
    let stripes = [
        0x00ff_ff00,
        0x0000_ffff,
        0x00ff_00ff,
        0x0000_ff00,
        0x00ff_0000,
        0x0000_00ff,
    ]
    .map(|colour| rune::el().size(14.0, 160.0).fill(Color::srgb(colour)));
    let stripes = rune::row().absolute(118.0, 0.0).children(stripes);
    window(page(grey(0.5)).child(stripes), transport(state))
}

/// Not the number the material claims, but the pixels.
#[test]
fn what_is_painted_can_be_read() {
    let dark = Glass::regular(grey(0.15), grey(0.94));
    let light = Glass::regular(grey(0.97), grey(0.09));
    let text = [light, dark, light.prominent(), dark.prominent()].map(|g| (g, BODY_CONTRAST));
    let dark = Glass::icon(grey(0.15), grey(0.94));
    let light = Glass::icon(grey(0.97), grey(0.09));
    let icon = [light, dark, light.prominent(), dark.prominent()].map(|g| (g, SYMBOL_CONTRAST));
    for (glass, least) in text.into_iter().chain(icon) {
        for view in [on_white as fn(&State) -> El, checkered, coloured] {
            let Some(mut rig) = rig(1.0, |s| {
                s.view = view;
                s.quiet = glass;
            }) else {
                return;
            };
            rig.arrive();
            for (pressed, strength) in [
                (false, 0.0),
                (false, 0.3),
                (false, 0.5),
                (false, 0.8),
                (false, 1.0),
                (true, 1.0),
                (true, 0.5),
            ] {
                set_strength(&mut rig, strength);
                if pressed && strength > 0.9 {
                    rig.press("play");
                    rig.frames(40);
                }
                let picture = rig.picture();
                // Half way to the middle or nearer: the rim carries no content.
                for x in 0..80_u8 {
                    for y in 0..48_u8 {
                        let (x, y) = (120.0 + f32::from(x), 56.0 + f32::from(y));
                        if is_mark(picture.at(x, y))
                            || (x - 160.0).hypot(y - 80.0) < 14.0
                            || (x - x.clamp(144.0, 176.0)).hypot(y - 80.0) > 24.0
                        {
                            continue;
                        }
                        let found = contrast(picture.colour(x, y), glass.ink());
                        assert!(
                            found >= least - 0.05,
                            "{found} at {x}, {y}, {strength}, {pressed}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn white_glass_on_a_white_page_is_white_and_has_an_edge() {
    let Some(mut rig) = rig(2.0, |s| s.view = on_white) else {
        return;
    };
    rig.arrive();
    let picture = rig.picture();
    assert!(picture.level(110.0, 80.0) > 240.0);
    // Across the bottom, the side and the top.
    let across = |from: (f32, f32), way: (f32, f32)| {
        (0..48_u8)
            .map(|step| {
                let t = f32::from(step) * 0.5 - 12.0;
                picture.level(from.0 + way.0 * t, from.1 + way.1 * t)
            })
            .fold(255.0, f32::min)
    };
    for (name, from, way) in [
        ("bottom", (160.0, 128.0), (0.0, 1.0)),
        ("side", (96.0, 80.0), (1.0, 0.0)),
        ("top", (160.0, 32.0), (0.0, 1.0)),
    ] {
        let darkest = across(from, way);
        assert!(darkest <= 243.0, "{name} is only {darkest} against 255");
        assert!(darkest > 190.0, "{name} is a drawn outline: {darkest}");
    }
}

/// Of Apple's dark glass the top is the brightest, the upper corners and the bottom are a little
/// less bright, and the sides have a third of it: 90, 77, 70 and 28 levels above the glass.
#[test]
fn light_runs_along_the_top_and_the_bottom() {
    let Some(mut rig) = rig(2.0, |s| {
        s.view = |state| window(page(Color::BLACK), transport(state));
        s.quiet = Glass::regular(grey(0.15), grey(0.94));
    }) else {
        return;
    };
    rig.arrive();
    let picture = rig.picture();
    // The middle button: 96 to 224, 32 to 128. Its row is closed, so it is a pill. From the middle
    // of one of its round ends, `way` out to the rim.
    let brightest = |x: f32, way: (f32, f32)| {
        (0..40_u8)
            .map(|step| {
                let r = 48.0 - f32::from(step) * 0.1;
                picture.level(x + way.0 * r, 80.0 + way.1 * r)
            })
            .fold(0.0, f32::max)
            - picture.level(110.0, 80.0)
    };
    let d = std::f32::consts::FRAC_1_SQRT_2;
    let [top, bottom] = [-1.0, 1.0].map(|down| brightest(144.0, (0.0, down)));
    let [left, right] = [(144.0, -1.0), (176.0, 1.0)].map(|(x, way)| brightest(x, (way, 0.0)));
    let [upper, lower] = [(144.0, -d), (176.0, d)].map(|(x, way)| brightest(x, (way, way)));
    assert!(
        top > 60.0 && bottom > 0.6 * top,
        "top {top}, bottom {bottom}"
    );
    assert!((0.7 * top..=top).contains(&upper), "{upper} of {top}");
    assert!((0.7 * bottom..=1.05 * bottom).contains(&lower), "{lower}");
    for side in [left, right] {
        assert!((0.1 * top..0.6 * top).contains(&side), "{side} of {top}");
    }
}

#[test]
fn light_glass_has_a_line_of_light_on_bright_and_dark_pages() {
    // The share of the way to white that the line on the upper edge has over the shoulder just
    // inside it. Beside a dark page the glass is darker too, and the plain difference is larger.
    let line = |page_grey: f32| {
        let mut rig = rig(2.0, move |s| {
            s.view = if page_grey > 0.5 {
                |state| window(page(grey(0.75)), transport(state))
            } else {
                |state| window(page(grey(0.1)), transport(state))
            };
            s.quiet = Glass::regular(grey(0.97), grey(0.09));
        })?;
        rig.arrive();
        let picture = rig.picture();
        let rows = |from: u8, to: u8| {
            let picture = &picture;
            (from..to).map(move |step| picture.level(160.0, 32.25 + f32::from(step) * 0.5))
        };
        let (lit, inside) = (
            rows(0, 3).fold(0.0, f32::max),
            rows(4, 9).fold(255.0, f32::min),
        );
        Some((lit - inside) / (255.0 - inside))
    };
    let (Some(bright), Some(dark)) = (line(0.75), line(0.1)) else {
        return;
    };
    assert!(bright > 0.3, "only {bright} on a bright page");
    assert!(dark > 0.3, "only {dark} on a dark page");
}

#[test]
fn the_edge_bends_what_is_behind_it() {
    // Black up to 6 points inside the left edge of the glass, white from there.
    fn half(state: &State) -> El {
        let black = rune::el()
            .absolute(0.0, 0.0)
            .size(102.0, 160.0)
            .fill(Color::BLACK);
        window(page(Color::WHITE).child(black), transport(state))
    }
    let Some(mut rig) = rig(2.0, |s| {
        s.view = half;
        s.env = Some(Env::default());
    }) else {
        return;
    };
    rig.arrive();
    let picture = rig.picture();
    // Past the rim, over black. A ray that goes straight finds black.
    let [bent, middle] = [98.5, 180.0].map(|x| picture.level(x, 80.0));
    // Straight through black this glass is about as bright as half grey.
    assert!(
        bent > 200.0,
        "the edge shows black: {bent} against {middle}"
    );
}

#[test]
fn nothing_is_painted_outside_a_clip() {
    fn clipped(state: &State) -> El {
        let list = rune::el()
            .absolute(0.0, 0.0)
            .size(320.0, 70.0)
            .clip_rounded(0.0)
            .child(rune::row().absolute(24.0, 32.0).child(transport(state)));
        rune::el()
            .w_full()
            .h_full()
            .child(page(grey(0.5)))
            .child(list)
    }
    let Some(mut rig) = rig(1.25, |s| {
        s.view = clipped;
        s.out = true;
    }) else {
        return;
    };
    rig.arrive();
    let picture = rig.picture();
    let ground = picture.at(300.0, 150.0);
    for x in 0..320_u16 {
        for y in 71..160_u8 {
            assert_eq!(picture.at(f32::from(x), f32::from(y)), ground);
        }
    }
    let glass = picture.level(110.0, 60.0);
    assert!(glass > 160.0, "the glass is not there: {glass} on 128");
}

#[test]
fn the_keyboard_reaches_glass_and_shows_where_it_is() {
    let Some(mut rig) = rig(2.0, |s| s.view = on_white) else {
        return;
    };
    rig.arrive();
    let key = |rig: &mut Rig, key: Key| {
        rig.stepper.runtime_mut().key(KeyEvent {
            key,
            mods: Mods::default(),
        });
        rig.frames(2);
    };
    let ring = |rig: &mut Rig| {
        rig.picture()
            .centre(|[r, g, b]| r > 200 && g < 60 && b < 60)
    };
    assert_eq!(ring(&mut rig).1, 0);
    key(&mut rig, Key::Tab);
    rig.arrive();
    let (centre, count) = ring(&mut rig);
    assert!(count > 1000, "no ring: {count} pixels");
    assert!((centre[0] - 160.0).abs() < 1.0 && (centre[1] - 80.0).abs() < 1.0);
    key(&mut rig, Key::Enter);
    rig.arrive();
    assert_eq!(rig.stepper.state().log, ["play"]);
    assert!(rig.stepper.state().out);
}

/// The ring is red in these windows. On a red picture it cannot be seen, but its second stroke can.
#[test]
fn the_focus_ring_shows_over_a_picture_of_its_own_colour() {
    let Some(mut rig) = rig(2.0, |s| {
        s.view = |state| window(page(Color::srgb(0x00ff_0000)), transport(state));
    }) else {
        return;
    };
    rig.arrive();
    // Above, beside and at the corner of the piece in the middle, 1.5 points outside of it.
    let around = [(160.0, 30.5), (94.5, 80.0), (103.1, 39.1)];
    let levels = |rig: &mut Rig| {
        let picture = rig.picture();
        around.map(|(x, y)| picture.level(x, y))
    };
    let before = levels(&mut rig);
    rig.stepper.runtime_mut().key(KeyEvent {
        key: Key::Tab,
        mods: Mods::default(),
    });
    rig.arrive();
    let after = levels(&mut rig);
    for (before, after) in before.into_iter().zip(after) {
        assert!(before > 40.0 && after < 0.5 * before, "{before}, {after}");
    }
}

/// How much of a striped page is left behind the middle of a bar of `glass`: the largest difference
/// in brightness between two points, away from the edge.
fn seen_through(glass: Glass, strength: f32) -> Option<f32> {
    fn stripes(state: &State) -> El {
        let mut group = state.glass.group("one");
        let piece = group
            .piece("one", state.quiet)
            .size(200.0, 64.0)
            .radius(28.0)
            .el();
        let lines = (0..80_u8).map(|i| {
            let fill = if i % 2 == 0 {
                Color::WHITE
            } else {
                Color::BLACK
            };
            rune::el().size(4.0, 160.0).fill(fill)
        });
        let page = page(Color::BLACK).child(rune::row().children(lines));
        window(page, group.el(rune::row().child(piece)))
    }
    let mut rig = rig(2.0, |s| {
        s.view = stripes;
        s.quiet = glass;
        s.env = Some(Env {
            strength,
            ..Env::default()
        });
    })?;
    rig.arrive();
    let picture = rig.picture();
    let levels: Vec<f32> = (0..64_u8)
        .map(|i| picture.level(100.0 + f32::from(i) * 0.5, 80.0))
        .collect();
    let (low, high) = levels.iter().fold((255.0_f32, 0.0_f32), |(low, high), v| {
        (low.min(*v), high.max(*v))
    });
    Some(high - low)
}

/// Liquid glass shows a faint picture that is sharp, and a haze. In frosted glass there is only the
/// haze, and in the clearest nearly all is sharp.
#[test]
fn the_sharp_share_of_the_picture_grows_with_the_strength() {
    for (tone, ink) in [(grey(0.97), grey(0.09)), (grey(0.15), grey(0.94))] {
        for glass in [Glass::icon(tone, ink), Glass::regular(tone, ink)] {
            let [Some(frosted), Some(liquid), Some(clear)] =
                [0.25, 0.5, 1.0].map(|strength| seen_through(glass, strength))
            else {
                return;
            };
            // Stripes of 4 points, black and white.
            assert!(frosted < 12.0, "{frosted}");
            assert!((7.0..60.0).contains(&liquid), "{liquid}");
            assert!(
                liquid > 2.0 * frosted && clear > 1.6 * liquid,
                "{frosted} {liquid} {clear}"
            );
        }
    }
}

/// The sharp share behind a symbol has all the pixels of the page, each where it is beside the glass.
/// Under words it has half of them.
#[test]
fn a_symbol_stands_on_the_page_in_all_its_pixels() {
    fn lines(state: &State) -> El {
        let mut group = state.glass.group("one");
        let piece = group
            .piece("one", state.quiet)
            .size(200.0, 64.0)
            .radius(28.0)
            .el();
        let lines = (0..160_u8).map(|i| {
            let fill = [Color::WHITE, Color::BLACK][usize::from(i % 2)];
            rune::el().size(1.0, 160.0).fill(fill)
        });
        let page = page(Color::BLACK).child(rune::row().children(lines));
        window(page, group.el(rune::row().child(piece)))
    }
    let steps = |glass: Glass| {
        let mut rig = rig(1.0, |s| {
            s.view = lines;
            s.quiet = glass;
            s.env = Some(Env::default());
        })?;
        rig.arrive();
        let picture = rig.picture();
        // White beside black, as far as they are apart, in every pair.
        (50..65_u8)
            .map(|i| {
                let x = f32::from(i) * 2.0 + 0.5;
                picture.level(x, 80.0) - picture.level(x + 1.0, 80.0)
            })
            .reduce(f32::min)
    };
    let (Some(symbol), Some(words)) = (
        steps(Glass::icon(grey(0.15), grey(0.94))),
        steps(Glass::regular(grey(0.15), grey(0.94))),
    ) else {
        return;
    };
    assert!(symbol > 8.0, "{symbol}");
    assert!(words < 0.4 * symbol, "{words} against {symbol}");
}

#[test]
fn a_grey_page_is_that_grey_behind_glass() {
    let Some(mut rig) = rig(1.0, |s| {
        s.view = |state| window(page(grey(0.5)), transport(state));
        s.quiet = Glass::clear();
        s.env = Some(Env::default());
    }) else {
        return;
    };
    rig.arrive();
    let found = rig.picture().level(130.0, 60.0);
    // Clear glass takes 0.36 * smoothstep(0.3, 1.0, 0.5) of the brightness and lays on 0.09 of
    // black. A picture that is encoded twice would arrive as 0.74 and leave as 0.57.
    let expected = 0.5 * (1.0 - 0.36 * 0.198) * 0.91 * 255.0;
    assert!((found - expected).abs() < 4.0, "{found} for {expected}");
}

/// A page with something of everything: stripes, colour, white and black.
fn busy(state: &State) -> El {
    let lines = (0..40_u8).map(|i| {
        let fill = match i % 4 {
            0 => Color::WHITE,
            1 => Color::srgb(0x00e0_5030),
            2 => Color::BLACK,
            _ => Color::srgb(0x0030_80d0),
        };
        rune::el().size(8.0, 160.0).fill(fill)
    });
    let page = page(Color::BLACK).child(rune::row().children(lines));
    window(page, transport(state))
}

#[test]
fn the_strength_of_all_glass_goes_from_solid_to_clear_without_a_jump() {
    // Difference in brightness over the middle button: the largest inside its rim, where the
    // picture stands still, and the mean of all.
    fn differs(a: &Picture, b: &Picture) -> (f32, f32) {
        let (mut most, mut sum) = (0.0_f32, 0.0_f32);
        for y in 0..96_u8 {
            for x in 0..128_u8 {
                let (x, y) = (96.0 + f32::from(x), 32.0 + f32::from(y));
                let step = (a.level(x, y) - b.level(x, y)).abs();
                if (24.0..104.0).contains(&(x - 96.0)) && (24.0..72.0).contains(&(y - 32.0)) {
                    most = most.max(step);
                }
                sum += step;
            }
        }
        (most, sum / (96.0 * 128.0))
    }
    for quiet in [
        Glass::regular(grey(0.97), grey(0.09)),
        Glass::icon(grey(0.15), grey(0.94)),
        Glass::clear(),
    ] {
        let Some(mut rig) = rig(1.6, |s| {
            s.view = busy;
            s.quiet = quiet;
            s.env = Some(Env {
                reduced_transparency: true,
                ..Env::default()
            });
        }) else {
            return;
        };
        rig.arrive();
        let solid = rig.picture();
        set_strength(&mut rig, 0.0);
        let mut last = rig.picture();
        assert!(last == solid, "none is not the solid look");
        let first = last.clone();
        set_strength(&mut rig, 0.005);
        let (most, _) = differs(&first, &rig.picture());
        assert!(most < 5.0, "the first of it jumps by {most}");
        let mut means = Vec::new();
        for step in 1..=20_u8 {
            set_strength(&mut rig, f32::from(step) / 20.0);
            let now = rig.picture();
            let (most, mean) = differs(&last, &now);
            assert!(most < 36.0, "a pixel jumps by {most} at step {step}");
            means.push(mean);
            last = now;
        }
        for half in means.chunks(10) {
            let whole: f32 = half.iter().sum();
            for mean in half {
                // Even steps would each be a tenth. Less haze and less tone change little where the
                // page is as bright as the glass, and nothing may stand still.
                let share = mean / whole;
                assert!((0.025..0.22).contains(&share), "uneven: {means:?}");
            }
        }
    }
}

#[test]
fn a_new_strength_glides_and_asks_for_no_rebuild() {
    let Some(mut rig) = rig(1.0, |s| {
        s.view = |state| window(page(Color::BLACK), transport(state));
        s.quiet = Glass::icon(grey(0.97), grey(0.09));
    }) else {
        return;
    };
    set_strength(&mut rig, 0.0);
    let from = rig.picture().level(110.0, 80.0);
    // Up to here the brightness goes evenly with the strength, so it shows how the strength moves.
    let aim = 0.25;
    set_strength(&mut rig, aim);
    let to = rig.picture().level(110.0, 80.0);
    set_strength(&mut rig, 0.0);
    let views = rig.stepper.state().views.get();
    rig.stepper.update(|state, _| {
        state.env = Some(Env {
            strength: aim,
            ..Env::default()
        });
    });
    let mut seen = Vec::new();
    for _ in 0..40 {
        rig.frames(1);
        seen.push((rig.picture().level(110.0, 80.0) - from) / (to - from));
    }
    let between = seen.iter().filter(|v| (0.03..0.97).contains(*v)).count();
    assert!(between >= 5, "it jumps: {seen:?}");
    assert!(
        (seen[39] - 1.0).abs() < 0.02,
        "it does not arrive: {seen:?}"
    );
    assert_eq!(rig.stepper.state().views.get(), views + 1);
}

#[test]
fn a_disabled_piece_is_quiet_and_silent() {
    fn one(state: &State) -> El {
        let mut group = state.glass.group("one");
        let piece = group
            .piece("one", state.quiet)
            .size(128.0, 96.0)
            .radius(28.0)
            .disabled(state.out)
            .on_press(|state: &mut State| state.log.push("one".into()))
            .inked(rune::el().size(20.0, 20.0).fill(MARK))
            .el();
        window(page(Color::WHITE), group.el(rune::row().child(piece)))
    }
    let Some(mut rig) = rig(1.0, |s| s.view = one) else {
        return;
    };
    rig.arrive();
    assert_eq!(rig.picture().centre(is_mark).1, 400);
    rig.stepper.update(|state, _| state.out = true);
    rig.arrive();
    assert_eq!(rig.picture().centre(is_mark).1, 0);
    rig.click("one");
    rig.arrive();
    assert_eq!(rig.stepper.state().log, [""; 0]);
}

pub(crate) fn pages(state: &State) -> El {
    let mut group = state.glass.group("pages");
    let bar = group.piece("bar", state.quiet);
    let mut choices = Selection::new(&state.glass, "pages", Some(state.page), &bar.ink())
        .thickness(40.0)
        .target(48.0)
        .marker(Color::BLACK, Color::WHITE);
    for name in ["one", "two", "three"] {
        choices = choices.cell(80.0, name, move |ink| {
            rune::el().key(name).size(10.0, 10.0).live_fill(ink)
        });
    }
    let choices = choices.on_choose(|state: &mut State, page, _| state.page = page);
    let bar = bar.size(248.0, 48.0).pill().child(choices).el();
    window(page(Color::WHITE), group.el(rune::row().child(bar)))
}

/// A page that works out how wide its choices are may be wrong for a frame.
#[test]
fn a_choice_without_a_length_takes_no_room() {
    fn odd(state: &State) -> El {
        let mut group = state.glass.group("pages");
        let bar = group.piece("bar", state.quiet);
        let mut choices = Selection::new(&state.glass, "pages", Some(state.page), &bar.ink())
            .thickness(40.0)
            .marker(Color::BLACK, Color::WHITE);
        for length in [-30.0, f32::NAN, 80.0] {
            choices = choices.cell(length, "choice", |_| rune::el());
        }
        let choices = choices.on_choose(|state: &mut State, page, _| state.page = page);
        let bar = bar.size(120.0, 48.0).pill().child(choices).el();
        window(page(Color::WHITE), group.el(rune::row().child(bar)))
    }
    let Some(mut rig) = rig(1.0, |s| s.view = odd) else {
        return;
    };
    for page in 0..3 {
        rig.stepper.update(|state, _| state.page = page);
        rig.arrive();
    }
    let (_, count) = rig.picture().centre(|p| p.iter().all(|v| *v < 8));
    assert!(
        (2500..3300).contains(&count),
        "80 by 40 at the most: {count}"
    );
}

#[test]
fn the_selection_slides_and_its_content_stands_still() {
    let Some(mut rig) = rig(2.0, |s| s.view = pages) else {
        return;
    };
    rig.settle();
    let black = |rig: &mut Rig| rig.picture().centre(|p| p.iter().all(|v| *v < 8));
    let ([x, _], count) = black(&mut rig);
    assert!((x - 68.0).abs() < 8.0 && count > 8000, "{count} around {x}");
    let (x, y) = (24.0 + 4.0 + 200.0, 32.0 + 24.0);
    let runtime = rig.stepper.runtime_mut();
    runtime.pointer_move(x, y);
    runtime.pointer_down(x, y);
    rig.frames(1);
    rig.stepper.runtime_mut().pointer_up(x, y);
    let (mut last, mut frames) = (0.0, 0);
    for _ in 0..30 {
        rig.frames(1);
        let ([at, _], _) = black(&mut rig);
        assert!(at >= last - 3.0, "it went back from {last} to {at}");
        frames += usize::from(at > last + 0.5);
        last = at;
        // The middle dot is black or white, never missing and never double.
        let picture = rig.picture();
        let dot = picture.level(148.0, 56.0);
        let [left, right] = [picture.level(141.5, 56.0), picture.level(154.5, 56.0)];
        if (left - right).abs() < 20.0 {
            assert!((dot - left).abs() > 150.0, "dot {dot} on {left}");
        }
    }
    assert!(frames > 6, "it jumped");
    assert_eq!(rig.stepper.state().page, 2);
    rig.settle();
    assert!((black(&mut rig).0[0] - 228.0).abs() < 8.0);
}

/// The marker is 40 points high and the bar 48. A press on the 4 points above it counts as well.
#[test]
fn a_choice_answers_over_the_whole_height_of_its_bar() {
    let Some(mut rig) = rig(1.0, |s| s.view = pages) else {
        return;
    };
    rig.arrive();
    for (y, page) in [(33.0, 1), (79.0, 2)] {
        let x = 68.0 + 80.0 * f32::from(u8::try_from(page).unwrap());
        let runtime = rig.stepper.runtime_mut();
        runtime.pointer_move(x, y);
        runtime.pointer_down(x, y);
        runtime.pointer_up(x, y);
        rig.arrive();
        assert_eq!(rig.stepper.state().page, page, "at {y}");
    }
}

#[test]
fn the_arrow_keys_go_through_a_selection() {
    let Some(mut rig) = rig(1.0, |s| s.view = pages) else {
        return;
    };
    rig.settle();
    for (key, page) in [(Key::Tab, 0), (Key::Right, 1), (Key::Right, 2)] {
        rig.stepper.runtime_mut().key(KeyEvent {
            key,
            mods: Mods::default(),
        });
        rig.settle();
        assert_eq!(rig.stepper.state().page, page);
        let ([x, _], count) = rig
            .picture()
            .centre(|[r, g, b]| r > 200 && g < 60 && b < 60);
        let expected = 68.0 + 80.0 * f32::from(u8::try_from(page).unwrap_or(0));
        assert!(count > 100, "no ring: {count} pixels");
        assert!((x - expected).abs() < 1.5, "ring at {x}, not {expected}");
    }
}

#[test]
fn a_drag_moves_the_press_from_piece_to_piece() {
    /// On page 1 the pieces are buttons as well, and the row claims what moves along it.
    fn sweeping(state: &State) -> El {
        let mut group = state.glass.group("row");
        let mut row = rune::row().gap(8.0);
        for key in ["one", "two", "three"] {
            let piece = group.piece(key, state.quiet).size(64.0, 64.0).pill();
            let press = move |state: &mut State| state.log.push(format!("press on {key}"));
            row = row.child(if state.page == 0 {
                piece.el()
            } else {
                piece.on_press(press).el().label(key)
            });
        }
        let row = group.sweep(row, |state: &mut State, key, _| state.log.push(key.into()));
        let row = if state.page == 0 {
            row
        } else {
            row.claims_drag_axis(true)
        };
        window(page(Color::WHITE), group.el(row))
    }
    for (buttons, steps, expected) in [
        (0, 36, "three"),
        (0, 0, "one"),
        (1, 36, "three"),
        (1, 0, "press on one"),
    ] {
        let Some(mut rig) = rig(1.0, |s| (s.view, s.page) = (sweeping, buttons)) else {
            return;
        };
        rig.arrive();
        rig.press("one");
        rig.frames(4);
        let (x, y) = rig.place("one");
        let mut to = x;
        for _ in 0..steps {
            to += 4.0;
            rig.stepper.runtime_mut().pointer_move(to, y);
            rig.frames(1);
        }
        rig.stepper.runtime_mut().pointer_up(to, y);
        rig.arrive();
        assert_eq!(rig.stepper.state().log, [expected]);
    }
}

/// Faded, it would have nothing behind it and be grey.
#[test]
fn a_group_is_whole_when_it_comes_and_gone_when_it_goes() {
    fn coming(state: &State) -> El {
        let there = state.out.then(|| {
            let mut group = state.glass.group("row");
            let piece = group.piece("one", state.quiet).size(64.0, 64.0).pill();
            let mark = rune::el().size(16.0, 16.0).fill(Color::srgb(0x00ff_0000));
            let piece = piece.child(rune::el().padding(24.0).child(mark)).el();
            group.el(rune::row().key("coming").child(piece))
        });
        let white = page(Color::WHITE);
        rune::el().w_full().h_full().child(white).children(there)
    }
    let Some(mut rig) = rig(1.0, |s| s.view = coming) else {
        return;
    };
    let turn = |rig: &mut Rig, on: bool| {
        rig.stepper.update(|state, tx| {
            state.out = on;
            tx.animated();
        });
    };
    let bare = rig.picture();
    turn(&mut rig, true);
    // The glass is a frame behind.
    rig.frames(2);
    let first = rig.picture();
    rig.settle();
    assert!(first == rig.picture(), "it is not whole at first");
    assert!(first != bare);
    turn(&mut rig, false);
    rig.frames(1);
    assert!(rig.picture() == bare, "something is left of it");
}

/// A page at half strength with a blue card on it, and clear glass beside the card and over it.
pub(crate) fn fading(state: &State) -> El {
    let mut group = state.glass.group("row");
    let clear = Glass::clear();
    let bare = group.piece("bare", clear).size(48.0, 48.0).pill().el();
    let over = group.piece("over", clear).size(48.0, 48.0).pill().el();
    let card = rune::el().size(80.0, 80.0).fill(Color::srgb(0x0000_80ff));
    let glass = rune::el()
        .w_full()
        .h_full()
        .children([bare.absolute(20.0, 20.0), over.absolute(136.0, 36.0)]);
    let layer = rune::el().w_full().h_full().absolute(0.0, 0.0).opacity(0.5);
    rune::el()
        .w_full()
        .h_full()
        .child(page(Color::WHITE))
        .child(
            layer
                .child(card.absolute(120.0, 20.0))
                .child(group.el(glass).absolute(0.0, 0.0).w_full().h_full()),
        )
}

/// A page that fades is painted on a surface of its own. When the picture under the glass has left
/// it, there is nothing on it for the glass to show, and a black nothing is not what it stands on.
#[test]
fn glass_over_nothing_is_not_there() {
    let Some(mut rig) = rig(1.0, |s| s.view = fading) else {
        return;
    };
    rig.arrive();
    let shot = rig.picture();
    for (x, y) in [(44.0, 44.0), (30.0, 44.0), (44.0, 66.0), (44.0, 72.0)] {
        assert_eq!(shot.at(x, y), [255; 3], "at {x}, {y}");
    }
    // On the card it is there, and light runs along its rim.
    let card = shot.at(126.0, 60.0);
    assert!((0..48_u8).any(|x| shot.at(136.5 + f32::from(x), 60.0) != card));
}

#[test]
fn reduced_motion_takes_away_the_travel_and_keeps_the_fade() {
    let Some(mut rig) = rig(1.0, |s| {
        s.view = on_white;
        s.env = Some(Env {
            reduced_motion: true,
            ..Env::default()
        });
    }) else {
        return;
    };
    rig.arrive();
    rig.stepper.update(|state, _| state.out = true);
    let mut between = 0;
    for _ in 0..30 {
        rig.frames(1);
        let picture = rig.picture();
        let (centre, count) = picture.centre(is_mark);
        assert!(count == 256 || (centre[0] - 160.0).abs() < 0.5);
        // Nothing ever joins the gap between the pieces.
        assert!(picture.level(92.0, 80.0) > 225.0);
        let edge = picture.level(30.0, 80.0);
        between += usize::from(edge < 254.0);
    }
    assert!(between > 0);
    rig.arrive();
    assert_eq!(rig.picture().centre(is_mark).1, 3 * 256);
}

/// How much of a card on a black page can still be seen, so many points below the top of a bar: read
/// from Apple's picture of a soft end, where the card has 28 levels above it and a bar 48 points
/// high ends 28 points above the end of the picture
/// (<https://developer.apple.com/tutorials/images/com.apple.SwiftUI/ScrollEdgeEffectStyle-1~dark@2x.png>).
const APPLE: [(f32, f32); 10] = [
    (-42.0, 28.0),
    (-31.0, 27.0),
    (-21.0, 26.0),
    (-11.0, 23.3),
    (-1.0, 20.3),
    (9.0, 16.4),
    (19.0, 12.7),
    (29.0, 9.0),
    (39.0, 7.0),
    (48.0, 5.0),
];

/// Words and cards, on a light page and a dark one.
#[test]
fn a_soft_end_lets_a_list_go_as_apples_does() {
    fn ended(paper: Color, content: f32, beyond: f32) -> El {
        let fade = scroll_edge(Edge::Bottom, paper, 116.0 + beyond, beyond);
        rune::el()
            .w_full()
            .h_full()
            .child(page(grey(content)))
            .child(fade)
    }
    let views: [fn(&State) -> El; 4] = [
        |_| ended(Color::BLACK, 0.5, 0.0),
        |_| ended(Color::WHITE, 0.5, 0.0),
        |_| ended(Color::BLACK, 1.0, 20.0),
        |_| ended(Color::WHITE, 0.0, 20.0),
    ];
    for (which, view) in views.into_iter().enumerate() {
        let paper = [0.0, 1.0][which % 2];
        let Some(mut rig) = rig(1.0, |s| s.view = view) else {
            return;
        };
        let picture = rig.picture();
        let level = |y: f32| picture.level(160.0, y) / 255.0;
        let content = level(10.0);
        let seen = |y: f32| (level(y) - paper) / (content - paper);
        let beyond = if which < 2 { 0.0 } else { 20.0 };
        // The window is 160 high, and the bar begins 40 points after the fade.
        let bar = SIZE.1 - beyond - 76.0;
        for (at, card) in APPLE {
            let (seen, apple) = (seen(bar + at + 0.5), card / 28.0);
            assert!(
                (seen - apple).abs() < 0.06,
                "{which}: {seen} and {apple} at {at}"
            );
        }
        // Nowhere does it go away at once: no point takes more than 3 of the 116 parts.
        let whole: Vec<f32> = (0..160_u8).map(|y| seen(f32::from(y) + 0.5)).collect();
        for (y, pair) in whole.windows(2).enumerate() {
            let step = pair[0] - pair[1];
            assert!(
                (-0.005..3.0 / 116.0).contains(&step),
                "{which}: {step} at {y}"
            );
        }
        let past = whole.iter().rev().take(if which < 2 { 0 } else { 20 });
        for (y, seen) in past.enumerate() {
            assert!(*seen < 0.005, "{which}: {seen}, {y} before the end");
        }
    }
}

#[test]
fn too_many_pieces_are_opaque_and_not_lost() {
    fn many(state: &State) -> El {
        let mut group = state.glass.group("many");
        let mut row = rune::row().gap(2.0);
        for index in 0..=rusty_glass::MAX_PIECES {
            let piece = group.piece(&format!("p{index}"), state.quiet);
            row = row.child(piece.size(14.0, 40.0).radius(4.0).el());
        }
        window(page(Color::BLACK), group.el(row))
    }
    let Some(mut rig) = rig(1.0, |s| s.view = many) else {
        return;
    };
    rig.arrive();
    let picture = rig.picture();
    for index in 0..=rusty_glass::MAX_PIECES {
        let x = 24.0 + 7.0 + f32::from(u8::try_from(index).unwrap()) * 16.0;
        assert!(picture.level(x, 52.0) > 150.0, "piece {index}");
    }
}
