//! A menu that opens out of its button, driven by the pointer and read back as pixels.

use rune::{Color, El};
use rusty_glass::{BODY_CONTRAST, Env, Glass};

use crate::rig::{Picture, Rig, State, contrast, grey};

const FRAME: f64 = 1.0 / 165.0;
/// The place of the menu in the window, in points.
const LEFT: f32 = 60.0;
const TOP: f32 = 80.0;

fn dark() -> Glass {
    Glass::regular(grey(0.0), Color::WHITE)
}

/// Rows with a red bar in each, over a white page, under a button that is glass or is not.
fn menu(state: &State) -> El {
    let mut group = state.glass.group("menu");
    let button = group
        .piece("button", dark())
        .size(48.0, 48.0)
        .pill()
        .shown(state.page == 0)
        .label("more")
        .on_press(|state: &mut State| state.out = !state.out)
        .el();
    let rows = (0..5_u8).map(|row| {
        rune::row()
            .key(format!("row {row}"))
            .w_full()
            .h(48.0)
            .items_center()
            .padding(12.0)
            .on_press(move |state: &mut State| state.log.push(format!("row {row}")))
            .child(rune::el().size(200.0, 12.0).fill(Color::srgb(0x00ff_0000)))
    });
    let panel = group
        .piece("panel", dark())
        .size(248.0, 248.0)
        .radius(16.0)
        .behind("button")
        .opens()
        .shown(state.out)
        .child(rune::col().w_full().padding(4.0).children(rows))
        .el();
    rune::el().w_full().h_full().fill(Color::WHITE).child(
        group.el(rune::el()
            .absolute(0.0, 0.0)
            .size(340.0, 360.0)
            .child(rune::el().absolute(260.0, 24.0).child(button))
            .child(rune::el().absolute(LEFT, TOP).child(panel))),
    )
}

fn rig(scale: f32, page: usize) -> Option<Rig> {
    let mut rig = Rig::new((340.0, 360.0), scale, |s| {
        s.view = menu;
        s.page = page;
    })?;
    rig.settle();
    Some(rig)
}

fn red([r, g, b]: [u8; 3]) -> bool {
    r > 120 && g < 90 && b < 90
}

/// Whether a red bar was painted on the page, and not on glass, somewhere. The soft
/// edge of the glass is a pixel or two wide and may have a tint.
fn spills(picture: &Picture) -> bool {
    let tinted = |x, y| {
        // Half faded red on white is pink. On dark glass it is dark.
        let [r, g, b] = picture.pixel(x, y);
        r > 220 && r - g > 20 && g > 60 && g.abs_diff(b) < 12
    };
    let block = |x, y| (0..9).all(|i| tinted(x + i % 3, y + i / 3));
    (0..picture.height - 2).any(|y| (0..picture.width - 2).any(|x| block(x, y)))
}

#[test]
fn a_menu_uncovers_what_stands_still_on_it() {
    // From a button of glass, and from the place of one that is not.
    for (scale, page) in [(1.0, 0), (1.6, 1)] {
        let Some(mut rig) = rig(scale, page) else {
            return;
        };
        let mut middles = vec![];
        for out in [true, false] {
            rig.stepper.update(|state, _| state.out = out);
            for frame in 0..100 {
                rig.stepper.step_by(FRAME).unwrap();
                let picture = rig.picture();
                assert!(!spills(&picture), "a row on the page in frame {frame}");
                // The left end of the first bar, while all of it is there. A pixel that the edge of the
                // menu crosses may count as red or not.
                let bar: Vec<u16> = (0..u16::try_from(picture.width).unwrap())
                    .filter(|x| red(picture.at((f32::from(*x) + 0.5) / scale, TOP + 28.0)))
                    .collect();
                let wide = f32::from(u16::try_from(bar.len()).unwrap()) / scale;
                if let (Some(first), true) = (bar.first(), wide > 199.5) {
                    middles.push(*first);
                }
            }
            assert!(!rig.moving());
        }
        assert!(middles.len() > 40, "{}", middles.len());
        assert!(middles.iter().all(|x| *x == middles[0]), "{middles:?}");
    }
}

/// The drop is weak at first and lies closer than the button in places. The shadow of the button
/// must not go away for that time.
#[test]
fn the_button_keeps_its_shadow_while_a_drop_leaves_it() {
    let Some(mut rig) = rig(1.0, 0) else {
        return;
    };
    // To the right of it, where the menu never reaches.
    let shade = |rig: &mut Rig| 255.0 - rig.picture().level(309.5, 48.0);
    let rest = shade(&mut rig);
    assert!(rest > 3.0, "no shadow: {rest}");
    for out in [true, false] {
        rig.stepper.update(|state, _| state.out = out);
        for frame in 0..100 {
            rig.stepper.step_by(FRAME).unwrap();
            let now = shade(&mut rig);
            assert!(now >= rest - 1.0, "{now} of {rest} in frame {frame}, {out}");
        }
    }
}

/// It answers as soon as there is glass under the pointer, before the words are whole, and a second
/// press on the button does not hit a row by accident.
#[test]
fn a_menu_answers_while_it_opens_and_only_where_it_is() {
    let Some(mut rig) = rig(1.0, 0) else {
        return;
    };
    rig.stepper.update(|state, _| state.out = true);
    // What a press at a point does, seen in the next frame.
    let press = |rig: &mut Rig, x: f32, y: f32| {
        let runtime = rig.stepper.runtime_mut();
        runtime.pointer_move(x, y);
        runtime.pointer_down(x, y);
        runtime.pointer_up(x, y);
        rig.stepper.step_by(FRAME).unwrap();
        std::mem::take(&mut rig.stepper.runtime_mut().state.log)
    };
    rig.stepper.step_by(FRAME).unwrap();
    // Twice on the button: the menu is there already, but what it shows of itself is the button.
    assert_eq!(press(&mut rig, LEFT + 224.0, 48.0), [""; 0]);
    rig.stepper.update(|state, _| state.out = true);
    let mut answers = [None; 2];
    for frame in 3..60_u16 {
        let which = usize::from(frame % 2);
        let (y, row) = [(TOP + 30.0, "row 0"), (TOP + 220.0, "row 4")][which];
        let hit = press(&mut rig, LEFT + 150.0, y);
        if answers[which].is_some() || !hit.is_empty() {
            assert_eq!(hit, [row], "in frame {frame}");
            answers[which].get_or_insert(f64::from(frame) * FRAME);
        }
    }
    // The first row where the glass is half open, the last one where the glass reaches it.
    let [first, last] = answers.map(Option::unwrap);
    assert!((0.03..0.09).contains(&first), "the first row after {first}");
    assert!((first..0.19).contains(&last), "the last row after {last}");
    // Closing, it lets go at once.
    rig.stepper.update(|state, _| state.out = false);
    rig.stepper.step_by(FRAME).unwrap();
    assert_eq!(press(&mut rig, LEFT + 150.0, TOP + 100.0), [""; 0]);
}

/// How long a title takes to come out from behind a button, in frames.
fn frames_to_come(quick: bool) -> Option<usize> {
    fn title(state: &State, quick: bool) -> El {
        let mut group = state.glass.group("top");
        let back = group.piece("back", dark()).size(48.0, 48.0).pill().el();
        let mut title = group.piece("title", dark()).size(160.0, 48.0).pill();
        title = title.behind("back").shown(state.out);
        if quick {
            title = title.quick();
        }
        let row = rune::row().gap(8.0).child(back).child(title.el());
        let row = rune::row().absolute(24.0, 24.0).child(group.el(row));
        rune::el().w_full().h_full().fill(Color::WHITE).child(row)
    }
    let mut rig = Rig::new((280.0, 96.0), 1.0, |s| {
        s.view = if quick {
            |state: &State| title(state, true)
        } else {
            |state: &State| title(state, false)
        };
    })?;
    rig.settle();
    rig.stepper.update(|state, _| state.out = true);
    // The far end is there but for a point.
    let there = |rig: &mut Rig| rig.picture().level(238.0, 48.0) < 128.0;
    (0..200).find(|_| {
        rig.stepper.step_by(FRAME).unwrap();
        there(&mut rig)
    })
}

#[test]
fn a_quick_piece_is_there_in_two_thirds_of_the_time() {
    let (Some(quick), Some(slow)) = (frames_to_come(true), frames_to_come(false)) else {
        return;
    };
    // The square root of the stiffnesses, 380 against 100, is 1.9, and both begin with the frames
    // that the view and the layout take.
    assert!(quick * 3 < slow * 2, "{quick} against {slow}");
    assert!((12..36).contains(&quick), "{quick}");
}

/// A menu at the pointer, over black and white halves.
fn at_the_pointer(state: &State) -> El {
    let mut group = state.glass.group("menu");
    let menu = group.piece("menu", dark()).size(160.0, 96.0).radius(16.0);
    let menu = menu.quick().shown(state.out).el();
    let half = |fill: Color| rune::el().size(120.0, 160.0).fill(fill);
    rune::el()
        .w_full()
        .h_full()
        .child(rune::row().child(half(Color::WHITE)).child(half(grey(0.5))))
        .child(rune::row().absolute(40.0, 32.0).child(group.el(menu)))
}

/// There is no way it could take, so it takes none: from the first moment it is as large as it will
/// be, and gets stronger. In 0.1 s it can be used.
#[test]
fn a_menu_at_the_pointer_is_there_at_once() {
    let Some(mut rig) = Rig::new((240.0, 160.0), 1.0, |s| s.view = at_the_pointer) else {
        return;
    };
    rig.settle();
    let bare = rig.picture();
    rig.stepper.update(|state, _| state.out = true);
    let mut film: Vec<Picture> = vec![];
    for _ in 0..40 {
        rig.stepper.step_by(FRAME).unwrap();
        film.push(rig.picture());
    }
    let last = film.last().unwrap();
    // How far the glass is from the page, in the middle and just inside either end.
    let shares = |picture: &Picture| {
        [44.0, 100.0, 196.0].map(|x| {
            let page = bare.level(x, 80.0);
            (picture.level(x, 80.0) - page) / (last.level(x, 80.0) - page)
        })
    };
    let mut before = [0.0; 3];
    for (frame, picture) in film.iter().enumerate() {
        let now = shares(picture);
        let [left, middle, right] = now;
        assert!(
            middle < 0.1 || (left > 0.25 * middle && right > 0.25 * middle),
            "smaller than its place in frame {frame}: {now:?}"
        );
        assert!(
            now.iter()
                .zip(before)
                .all(|(now, before)| *now > before - 0.06),
            "back again in frame {frame}: {before:?}, {now:?}"
        );
        before = now;
    }
    let tenth = shares(&film[16]);
    assert!(
        tenth.iter().all(|share| *share > 0.9),
        "after 0.1 s {tenth:?}"
    );
}

/// A menu at the pointer or, on page 1 and 3, out of a button. On page 2 and 3 it is only written
/// while it is open.
fn fleeting(state: &State) -> El {
    let mut group = state.glass.group("menu");
    let button = group.piece("button", dark()).size(32.0, 32.0).pill();
    let button = button.shown(false).el().absolute(168.0, 8.0);
    let written = state.page < 2;
    let menu = (state.out || written).then(|| {
        let menu = group.piece("menu", dark()).size(160.0, 96.0).radius(16.0);
        let menu = menu.shown(state.out);
        let menu = if written { menu } else { menu.arrives() };
        let menu = if state.page.is_multiple_of(2) {
            menu.quick()
        } else {
            menu.behind("button").opens()
        };
        menu.el().absolute(40.0, 32.0)
    });
    let whole = || rune::el().absolute(0.0, 0.0).size(240.0, 160.0);
    let half = |fill: Color| rune::el().size(120.0, 160.0).fill(fill);
    rune::el()
        .w_full()
        .h_full()
        .child(rune::row().child(half(Color::WHITE)).child(half(grey(0.5))))
        .child(group.el(whole().child(button).children(menu)))
}

/// A menu need not be written before it is asked for: it comes the same way, frame by frame.
#[test]
fn what_is_only_written_while_it_is_open_comes_like_the_rest() {
    let film = |page: usize| {
        let mut rig = Rig::new((240.0, 160.0), 1.0, |s| {
            s.view = fleeting;
            s.page = page;
        })?;
        rig.settle();
        rig.stepper.update(|state, _| state.out = true);
        let film: Vec<Picture> = (0..60)
            .map(|_| {
                rig.stepper.step_by(FRAME).unwrap();
                rig.picture()
            })
            .collect();
        Some(film)
    };
    let points = [(60.0, 50.0), (100.0, 80.0), (190.0, 40.0), (180.0, 110.0)];
    for page in [0, 1] {
        let (Some(written), Some(fleeting)) = (film(page), film(page + 2)) else {
            return;
        };
        for (x, y) in points {
            let there = |film: &[Picture]| -> Vec<f32> {
                film.iter().map(|picture| picture.level(x, y)).collect()
            };
            let (written, fleeting) = (there(&written), there(&fleeting));
            // It is seen for the first time a frame later, at most.
            let off = |late: usize| {
                let pairs = written.iter().zip(&fleeting[late..]);
                pairs.map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
            };
            assert!(
                off(0).min(off(1)) < 3.0,
                "page {page} at {x}, {y}: {written:?} against {fleeting:?}"
            );
            let came = (written[0] - written[59]).abs();
            assert!(came > 30.0, "nothing came: {came}");
        }
    }
}

/// A glass with a fill on it, over black, white or stripes, and in the ink a block on the fill.
fn filled(state: &State) -> El {
    let env = state.env.unwrap_or_default();
    let mut group = state.glass.group("fill");
    let (chosen, ink) = env.chosen(&state.quiet, 0.2);
    let block = |fill: Color| rune::el().size(32.0, 32.0).fill(fill);
    let row = rune::row()
        .w(128.0)
        .h(64.0)
        .child(block(env.fill(&state.quiet, 0.08)))
        .child(block(env.ink_on(&state.quiet, 0.08, 0.7)))
        .child(block(chosen))
        .child(block(ink));
    let piece = group.piece("fill", state.quiet).size(160.0, 96.0);
    let glass = piece.radius(28.0).child(row).el();
    let stripes = (0..24_u8).map(|i| {
        let fill = match (state.page, i % 2) {
            (0, _) | (2, 0) => Color::BLACK,
            _ => Color::WHITE,
        };
        rune::el().size(8.0, 144.0).fill(fill)
    });
    rune::el()
        .w_full()
        .h_full()
        .child(rune::row().children(stripes))
        .child(rune::el().absolute(16.0, 24.0).child(group.el(glass)))
}

/// From the pixels: a row that is hovered or chosen keeps its text readable over anything, however
/// clear the glass is.
#[test]
fn text_on_a_fill_can_be_read_over_anything() {
    let glasses = [
        Glass::regular(grey(0.15), grey(0.94)),
        Glass::regular(grey(0.97), grey(0.09)),
    ];
    for glass in glasses {
        for page in 0..3 {
            let Some(mut rig) = Rig::new((192.0, 144.0), 1.0, |s| {
                s.view = filled;
                s.quiet = glass;
                s.page = page;
            }) else {
                return;
            };
            for (strength, increased_contrast) in
                [(0.0, false), (0.5, false), (1.0, false), (0.5, true)]
            {
                rig.stepper.update(|state, _| {
                    state.env = Some(Env {
                        strength,
                        increased_contrast,
                        ..Env::default()
                    });
                });
                rig.settle();
                let picture = rig.picture();
                let [hover, quiet, chosen, ink] =
                    [48.0, 80.0, 112.0, 144.0].map(|x| picture.colour(x, 56.0));
                // The quiet ink is used on the bare glass of the same row as well.
                let bare = picture.colour(96.0, 90.0);
                for (what, ground, ink) in [
                    ("hover", hover, quiet),
                    ("chosen", chosen, ink),
                    ("bare", bare, quiet),
                ] {
                    let found = contrast(ground, ink);
                    assert!(
                        found >= BODY_CONTRAST - 0.05,
                        "{what} has {found} on page {page} at {strength}, {increased_contrast}"
                    );
                }
                if increased_contrast {
                    assert!(contrast(chosen, bare) > 7.0, "a choice hardly differs");
                }
            }
        }
    }
}
