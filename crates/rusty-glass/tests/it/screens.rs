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
    rig.frames(2);
    rig.settle();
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

#[test]
fn pieces_travel_out_of_their_parent_and_back() {
    let Some(mut rig) = rig(1.0, |s| s.view = on_white) else {
        return;
    };
    rig.settle();
    let marks = |rig: &mut Rig| rig.picture().centre(is_mark).1;
    let closed = rig.picture();
    assert_eq!(marks(&mut rig), 256, "only the middle one shows");
    rig.click("play");
    rig.settle();
    assert_eq!(marks(&mut rig), 3 * 256);
    // Half way out there is glass between the two, where there is none at rest.
    let between = (24.0 + 64.0 + 4.0, 32.0 + 48.0);
    let gap = rig.picture().level(between.0, between.1);
    rig.click("play");
    let mut joined = 0;
    for _ in 0..60 {
        rig.frames(1);
        let level = rig.picture().level(between.0, between.1);
        joined += usize::from((level - gap).abs() > 4.0);
    }
    assert!(joined > 5, "joined for {joined} frames");
    rig.settle();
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
    rig.settle();
    rig.click("next");
    rig.settle();
    assert_eq!(rig.stepper.state().log, [""; 0]);
    rig.click("play");
    rig.settle();
    rig.click("next");
    rig.settle();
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
        rig.settle();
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

/// Glass of every size over what a page without a cover has behind it: fine and broad lines, a dark
/// chip, a grey ground. The stripes are the paper and the ink of the state's page.
fn colourless(state: &State) -> El {
    let (paper, ink) = [(1.0, 0.09), (0.07, 0.95)][state.page];
    let lines = (0..64_u8).map(|i| {
        let wide = f32::from(1 + i % 3);
        let fill = if i % 5 == 0 { grey(0.5) } else { grey(ink) };
        rune::el()
            .absolute(f32::from(i) * 5.0, f32::from(i % 4) * 9.0)
            .size(wide, 110.0)
            .fill(fill)
    });
    let chip = |x, y| rune::el().absolute(x, y).size(56.0, 20.0).fill(grey(ink));
    let ground = page(grey(paper)).children(lines);
    let ground = ground.children([chip(20.0, 66.0), chip(84.0, 120.0)]);
    let mut group = state.glass.group("sizes");
    let sizes = [
        (10.0, 8.0, 300.0, 48.0),
        (10.0, 66.0, 64.0, 32.0),
        (84.0, 66.0, 40.0, 40.0),
        (136.0, 62.0, 170.0, 92.0),
    ];
    let pieces = sizes.map(|(x, y, w, h)| {
        let piece = group.piece(&format!("{w}"), state.quiet).size(w, h);
        piece.radius(28.0).el().absolute(x, y)
    });
    let glass = group.el(rune::el().w_full().h_full().children(pieces));
    rune::el().w_full().h_full().child(ground).child(glass)
}

/// The largest difference between two channels of a pixel, and how many differ by more than 1.
fn hues(picture: &Picture) -> (u8, usize) {
    let all = (0..picture.height).flat_map(|y| (0..picture.width).map(move |x| (x, y)));
    all.fold((0, 0), |(most, many), (x, y)| {
        let [r, g, b] = picture.pixel(x, y);
        let apart = r.max(g).max(b) - r.min(g).min(b);
        (most.max(apart), many + usize::from(apart > 1))
    })
}

/// Light is split at the shoulder, and black words on white would come out orange and blue there.
#[test]
fn what_has_no_colour_behind_the_glass_has_none_in_it() {
    let glasses = [
        Glass::regular(grey(0.97), grey(0.09)),
        Glass::regular(grey(0.1), Color::WHITE),
        Glass::icon(grey(0.97), grey(0.09)),
        Glass::clear(),
    ];
    let mut stains = Vec::new();
    for scale in [1.0, 2.0] {
        let Some(mut rig) = rig(scale, |s| s.view = colourless) else {
            return;
        };
        for (number, glass) in glasses.into_iter().enumerate() {
            for page in [0, 1] {
                rig.stepper.update(|state, _| {
                    state.quiet = glass;
                    state.page = page;
                });
                for strength in [0.0, 0.25, 0.5, 0.75, 1.0] {
                    set_strength(&mut rig, strength);
                    let (most, many) = hues(&rig.picture());
                    if most > 1 {
                        stains.push((number, page, scale, strength, most, many));
                    }
                }
            }
        }
    }
    assert!(stains.is_empty(), "{stains:?}");
}

/// The page is yellow and black, and the glass has greens and reds in it that are not there.
#[test]
fn colour_behind_the_glass_is_split_as_light_is() {
    let Some(mut rig) = rig(2.0, |s| {
        s.view = |state| {
            let stripes = (0..20_u8).map(|i| {
                let x = f32::from(i) * 16.0;
                rune::el()
                    .absolute(x, 0.0)
                    .size(8.0, 160.0)
                    .fill(Color::BLACK)
            });
            let ground = page(Color::srgb(0x00ff_ff00)).children(stripes);
            window(ground, transport(state))
        };
        s.env = Some(Env {
            strength: 1.0,
            ..Env::default()
        });
    }) else {
        return;
    };
    rig.settle();
    let picture = rig.picture();
    let all = (0..picture.height).flat_map(|y| (0..picture.width).map(move |x| (x, y)));
    let split = all.filter(|(x, y)| {
        let [r, g, b] = picture.pixel(*x, *y);
        r.abs_diff(g) > 30 && !is_mark([r, g, b])
    });
    let split = split.count();
    assert!(split > 200, "{split} pixels");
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
            rig.settle();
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
    rig.settle();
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

#[test]
fn light_runs_along_the_corners_that_face_it() {
    let Some(mut rig) = rig(2.0, |s| {
        s.view = |state| window(page(Color::BLACK), transport(state));
        s.quiet = Glass::regular(grey(0.15), grey(0.94));
    }) else {
        return;
    };
    rig.settle();
    let picture = rig.picture();
    // The middle button: 96 to 224, 32 to 128. Its row is closed, so it is a pill.
    let brightest = |corner: (f32, f32), way: (f32, f32)| {
        (0..40_u8)
            .map(|step| {
                let r = 48.0 - f32::from(step) * 0.1;
                let d = std::f32::consts::FRAC_1_SQRT_2 * r;
                picture.level(corner.0 + way.0 * d, corner.1 + way.1 * d)
            })
            .fold(0.0, f32::max)
    };
    let lit = brightest((144.0, 80.0), (-1.0, -1.0));
    let far = brightest((176.0, 80.0), (1.0, 1.0));
    let turned = brightest((176.0, 80.0), (1.0, -1.0));
    let fill = picture.level(110.0, 80.0);
    assert!(lit > fill + 30.0, "lit corner {lit}, fill {fill}");
    assert!(far > fill + 20.0, "opposite corner {far}, fill {fill}");
    assert!(
        turned - fill < (lit - fill) * 0.6,
        "turned away {turned}, lit {lit}, fill {fill}"
    );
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
        rig.settle();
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
    let level = |solid: bool| {
        let mut rig = rig(2.0, |s| {
            s.view = half;
            s.env = Some(Env {
                reduced_transparency: solid,
                ..Env::default()
            });
        })?;
        rig.settle();
        let picture = rig.picture();
        // Past the rim, over black. A ray that goes straight finds black.
        Some([picture.level(98.5, 80.0), picture.level(180.0, 80.0)])
    };
    let (Some([bent, middle]), Some(_)) = (level(false), level(true)) else {
        return;
    };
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
    rig.settle();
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
    rig.settle();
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
    rig.settle();
    let (centre, count) = ring(&mut rig);
    assert!(count > 1000, "no ring: {count} pixels");
    assert!((centre[0] - 160.0).abs() < 1.0 && (centre[1] - 80.0).abs() < 1.0);
    key(&mut rig, Key::Enter);
    rig.settle();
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
    rig.settle();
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
    rig.settle();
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
    rig.settle();
    let picture = rig.picture();
    let levels: Vec<f32> = (0..64_u8)
        .map(|i| picture.level(100.0 + f32::from(i) * 0.5, 80.0))
        .collect();
    let (low, high) = levels.iter().fold((255.0_f32, 0.0_f32), |(low, high), v| {
        (low.min(*v), high.max(*v))
    });
    Some(high - low)
}

#[test]
fn liquid_glass_is_sharp_and_frosted_glass_hides_detail_under_text() {
    for (tone, ink) in [(grey(0.97), grey(0.09)), (grey(0.15), grey(0.94))] {
        let [icon, text] = [Glass::icon(tone, ink), Glass::regular(tone, ink)];
        let seen = |glass, strength| seen_through(glass, strength);
        let (Some(icon_frosted), Some(frosted), Some(icon), Some(text)) = (
            seen(icon, 0.25),
            seen(text, 0.25),
            seen(icon, 0.5),
            seen(text, 0.5),
        ) else {
            return;
        };
        // Stripes of 4 points stay stripes, except under text on frosted glass.
        assert!(icon_frosted > 40.0, "{icon_frosted}");
        assert!(frosted < 15.0, "{frosted}");
        assert!(icon > 80.0 && text > 80.0, "{icon} {text}");
    }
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
    rig.settle();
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
    // Difference in brightness over the middle button: the largest inside its rim, where the picture
    // stands still, and the mean of all.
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
        rig.settle();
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
                // Even steps would each be a tenth.
                let share = mean / whole;
                assert!((0.04..0.2).contains(&share), "uneven: {means:?}");
            }
        }
    }
}

/// A twentieth of what is behind solid glass is to be seen, and nothing behind outlined glass. The
/// way up of the blur is most of its work and makes that no better.
#[test]
fn solid_glass_is_blurred_on_the_way_down_only() {
    let outlined = Env {
        increased_contrast: true,
        ..Env::default()
    };
    let solid = Env {
        strength: 0.0,
        ..Env::default()
    };
    let mut held = Vec::new();
    // Steps down alone, and then with those up. The blur is 15.4 pixels at this height and scale,
    // twice as much under solid glass and 0.7 of it under the others: five steps and four.
    for (env, steps) in [(solid, 5), (outlined, 4), (Env::default(), 4 + 3)] {
        let Some(mut rig) = rig(2.0, |s| {
            s.view = busy;
            s.env = Some(env);
        }) else {
            return;
        };
        rig.settle();
        let pass = rig.pass.borrow();
        assert_eq!(pass.blur_steps(), steps, "{env:?}");
        held.push(pass.texture_bytes());
    }
    assert!(held[0] * 2 == held[2] && held[1] * 2 == held[2], "{held:?}");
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
    set_strength(&mut rig, 1.0);
    let to = rig.picture().level(110.0, 80.0);
    set_strength(&mut rig, 0.0);
    let views = rig.stepper.state().views.get();
    rig.stepper.update(|state, _| {
        state.env = Some(Env {
            strength: 1.0,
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
    rig.settle();
    assert_eq!(rig.picture().centre(is_mark).1, 400);
    rig.stepper.update(|state, _| state.out = true);
    rig.settle();
    assert_eq!(rig.picture().centre(is_mark).1, 0);
    rig.click("one");
    rig.settle();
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
        rig.settle();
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
    rig.settle();
    for (y, page) in [(33.0, 1), (79.0, 2)] {
        let x = 68.0 + 80.0 * f32::from(u8::try_from(page).unwrap());
        let runtime = rig.stepper.runtime_mut();
        runtime.pointer_move(x, y);
        runtime.pointer_down(x, y);
        runtime.pointer_up(x, y);
        rig.settle();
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
    fn sweeping(state: &State) -> El {
        let mut group = state.glass.group("row");
        let mut row = rune::row().gap(8.0);
        for key in ["one", "two", "three"] {
            row = row.child(group.piece(key, state.quiet).size(64.0, 64.0).pill().el());
        }
        let row = group.sweep(row, |state: &mut State, key, _| state.log.push(key.into()));
        window(page(Color::WHITE), group.el(row))
    }
    let Some(mut rig) = rig(1.0, |s| s.view = sweeping) else {
        return;
    };
    rig.settle();
    let (x, y) = rig.place("one");
    let runtime = rig.stepper.runtime_mut();
    runtime.pointer_move(x, y);
    runtime.pointer_down(x, y);
    rig.frames(4);
    for step in 0..36_u8 {
        let x = x + f32::from(step) * 4.0;
        rig.stepper.runtime_mut().pointer_move(x, y);
        rig.frames(1);
    }
    rig.stepper.runtime_mut().pointer_up(x + 144.0, y);
    rig.settle();
    assert_eq!(rig.stepper.state().log, ["three"]);
    // Taken back, a drag chooses nothing, wherever the button is let go.
    let runtime = rig.stepper.runtime_mut();
    runtime.pointer_move(x, y);
    runtime.pointer_down(x, y);
    runtime.pointer_move(x + 72.0, y);
    rig.frames(4);
    rig.stepper.update(|_, tx| tx.cancel_pointer());
    rig.frames(1);
    rig.stepper.runtime_mut().pointer_up(x + 72.0, y);
    rig.settle();
    assert_eq!(rig.stepper.state().log, ["three"]);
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

/// A page that fades is painted on a surface of its own. When the picture under the glass has left it,
/// there is nothing on it for the glass to show, and a black nothing is not what it stands on.
#[test]
fn glass_over_nothing_is_not_there() {
    let Some(mut rig) = rig(1.0, |s| s.view = fading) else {
        return;
    };
    rig.settle();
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
    rig.settle();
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
    rig.settle();
    assert_eq!(rig.picture().centre(is_mark).1, 3 * 256);
}

#[test]
fn a_soft_end_calms_the_list_under_a_bar_and_hides_it_beyond() {
    let Some(mut rig) = rig(1.0, |s| {
        s.view = |_| {
            rune::el()
                .w_full()
                .h_full()
                .child(page(Color::BLACK))
                .child(scroll_edge(Edge::Bottom, Color::WHITE, 104.0, 16.0))
        };
    }) else {
        return;
    };
    // The window is 160 high: the fade starts at 56, the bar would stand from 80 to 144.
    let picture = rig.picture();
    let levels: Vec<f32> = (50..160_u8)
        .map(|y| picture.level(160.0, f32::from(y)))
        .collect();
    let at = |y: usize| levels[y - 50];
    assert!(at(54) < 2.0, "nothing before it starts: {}", at(54));
    for y in 82..126 {
        assert!(
            (50.0..100.0).contains(&at(y)),
            "under the bar {y}: {}",
            at(y)
        );
    }
    for y in 146..160 {
        assert!(at(y) > 253.0, "beyond the bar {y}: {}", at(y));
    }
    for pair in levels.windows(2) {
        assert!(pair[1] >= pair[0] - 1.0 && pair[1] - pair[0] < 30.0);
    }
}

/// Between small controls at the top a level stretch of the fade is seen as a band across the page.
#[test]
fn the_soft_end_at_the_top_has_no_band() {
    let Some(mut rig) = rig(1.0, |s| {
        s.view = |_| {
            rune::el()
                .w_full()
                .h_full()
                .child(page(Color::BLACK))
                .child(scroll_edge(Edge::Top, Color::WHITE, 104.0, 16.0))
        };
    }) else {
        return;
    };
    let picture = rig.picture();
    let levels: Vec<f32> = (0..112_u8)
        .map(|y| picture.level(160.0, f32::from(y)))
        .collect();
    assert!(levels[8] > 253.0, "gone at the end: {}", levels[8]);
    assert!(levels[108] < 2.0, "nothing before it: {}", levels[108]);
    for (y, part) in levels.windows(17).enumerate().skip(16).take(56) {
        let fall = part[0] - part[16];
        assert!((8.0..90.0).contains(&fall), "from {y}: {fall}");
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
    rig.settle();
    let picture = rig.picture();
    for index in 0..=rusty_glass::MAX_PIECES {
        let x = 24.0 + 7.0 + f32::from(u8::try_from(index).unwrap()) * 16.0;
        assert!(picture.level(x, 52.0) > 150.0, "piece {index}");
    }
}
