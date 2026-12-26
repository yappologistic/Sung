//! The first frames of a window, before it has a graphics card.

use rune::compose::CpuFrame;
use rune::render::cpu_boot::CpuPainter;
use rune::{App, AppSpec, Color, Cx, El};
use rusty_glass::{Edge, Env, Glass, GlassCompositor, GlassPass, scroll_edge, warm};

use crate::rig::{Dice, Picture, Rig, State, grey};

type View = fn(&State) -> El;

const SIZE: (f32, f32) = (360.0, 200.0);

fn bar(state: &State, page: Color) -> El {
    let mut group = state.glass.group("bar");
    let mut row = rune::row().gap(8.0);
    for (key, w, h, radius) in [
        ("small", 48.0, 64.0, 24.0),
        ("wide", 160.0, 120.0, 12.0),
        ("last", 64.0, 64.0, 24.0),
    ] {
        let piece = group.piece(key, state.quiet).size(w, h).radius(radius);
        row = row.child(piece.label(key).el());
    }
    rune::el()
        .w_full()
        .h_full()
        .child(rune::el().absolute(0.0, 0.0).w_full().h_full().fill(page))
        .child(scroll_edge(Edge::Bottom, page, 90.0, 20.0))
        .child(rune::row().absolute(24.0, 60.0).child(group.el(row)))
}

fn on_white(state: &State) -> El {
    bar(state, Color::WHITE)
}

fn on_dark(state: &State) -> El {
    bar(state, grey(0.11))
}

fn on_blue(state: &State) -> El {
    bar(state, Color::srgb(0x0030_5a9c))
}

/// The frame that is on screen now, painted once more without the card.
fn without_card(rig: &mut Rig) -> Picture {
    let shown = rig.picture();
    let (width, height) = (shown.width, shown.height);
    let size = (
        u32::try_from(width).unwrap(),
        u32::try_from(height).unwrap(),
    );
    let mut pixels = vec![0_u8; width * height * 4];
    let mut painter = CpuPainter::new(1);
    let pass = std::rc::Rc::clone(&rig.pass);
    let runtime = rig.stepper.runtime_mut();
    let stage = runtime.state.glass.clone();
    let mut frame = CpuFrame::new(
        &mut painter,
        &mut pixels,
        size,
        width * 4,
        false,
        false,
        0.0,
        0.0,
        runtime,
    );
    pass.borrow_mut().begin_cpu(&stage, &frame);
    let mut seen = 0;
    frame
        .draw_ui_with(&mut |site| {
            if pass.borrow().hook_cpu(site) {
                seen += 1;
            }
        })
        .unwrap();
    assert!(seen > 0, "no glass in the frame");
    // It is written as blue, green, red.
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Picture::new(width, height, pixels, rig.scale)
}

/// When the card takes over, the picture must not jump. Both round, and the card adds a dither of
/// one step of 255: nobody sees three.
#[test]
fn glass_without_a_card_looks_like_glass_with_one() {
    let dark = Glass::regular(grey(0.13), grey(0.93));
    let light = Glass::regular(grey(0.97), grey(0.09));
    let symbol = Glass::icon(grey(0.13), grey(0.93));
    let views: [(&str, View); 3] = [("white", on_white), ("dark", on_dark), ("blue", on_blue)];
    for (scale, strength, pages) in [
        (1.0, 0.5, &views[..]),
        (1.5, 0.5, &views[2..]),
        (1.0, 0.25, &views[2..]),
        (1.0, 1.0, &views[2..]),
    ] {
        for &(page, view) in pages {
            for (which, glass) in [("dark", dark), ("light", light), ("symbol", symbol)] {
                let Some(mut rig) = Rig::new(SIZE, scale, |s| {
                    s.view = view;
                    s.quiet = glass;
                    s.env = Some(Env {
                        strength,
                        ..Env::default()
                    });
                }) else {
                    return;
                };
                rig.settle();
                let card = rig.picture();
                let own = without_card(&mut rig);
                for y in 0..card.height {
                    for x in 0..card.width {
                        let (a, b) = (card.pixel(x, y), own.pixel(x, y));
                        assert!(
                            a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 3),
                            "{which} glass of strength {strength} on a {page} page at {scale}: \
                             {a:?} with a card and {b:?} without one at {x}, {y}"
                        );
                    }
                }
            }
        }
    }
}

/// A program that ends while the driver builds a pipeline can crash in the driver.
#[test]
fn nothing_is_built_any_more_once_the_window_is_closed() {
    let building = || {
        std::fs::read_dir("/proc/self/task")
            .unwrap()
            .filter_map(|task| std::fs::read_to_string(task.ok()?.path().join("comm")).ok())
            .any(|name| name.starts_with("rune-gpu-warm"))
    };
    // The kernel names a thread a moment after it started, and lists it a moment after it was
    // joined. Left alone, this one stays for 30 s.
    let becomes = |wanted: bool| {
        let start = std::time::Instant::now();
        while building() != wanted && start.elapsed().as_millis() < 500 {
            std::thread::yield_now();
        }
        building() == wanted
    };
    let warming = warm();
    assert!(
        becomes(true),
        "the work did not start on a thread of its own"
    );
    drop(warming);
    assert!(becomes(false), "a pipeline may still be on its way");
}

/// A bar with a red mark on it, on page 0 only the page.
fn marked(state: &State) -> El {
    let page = rune::el().w_full().h_full().fill(grey(0.11));
    if state.page == 0 {
        return page;
    }
    let mut group = state.glass.group("bar");
    let mark = rune::el()
        .key("mark")
        .size(20.0, 20.0)
        .fill(Color::srgb(0x00ff_0000))
        .on_press(|state: &mut State| state.log.push("mark".to_owned()));
    let bar = group.piece("bar", state.quiet).size(160.0, 64.0).pill();
    let bar = bar.child(mark).el();
    let drawn = page.child(rune::row().absolute(40.0, 60.0).child(group.el(bar)));
    // As an application does that wants its first frame to be of what stands at rest.
    state.glass.settle();
    drawn
}

/// Settled before it was ever painted, a piece is there with all that is on it from its first
/// frame, and answers.
#[test]
fn what_is_settled_before_its_first_frame_is_whole_in_it() {
    let Some(mut rig) = Rig::new(SIZE, 1.0, |s| s.view = marked) else {
        return;
    };
    rig.settle();
    rig.stepper.update(|state, _| state.page = 1);
    rig.frames(1);
    let first = rig.picture();
    let [r, g, b] = first.pixel(40 + 80, 60 + 32);
    assert!(r > 240 && g < 12 && b < 12, "the mark is {:?}", [r, g, b]);
    rig.settle();
    let last = rig.picture();
    for x in [44.0, 60.0, 120.0, 190.0] {
        let (first, last) = (first.level(x, 92.0), last.level(x, 92.0));
        assert!(
            (first - last).abs() < 3.0,
            "{first} and later {last} at {x}"
        );
    }
}

/// The same before anything was painted at all, as in a program that is only driven.
#[test]
fn what_was_never_painted_answers() {
    let view = |state: &State, _: &mut Cx<State>| marked(state);
    let state = || State {
        page: 1,
        ..State::default()
    };
    let app = App::new(AppSpec::new("driven", SIZE, state, view));
    let mut runtime = app.headless_runtime(SIZE, rune::Env::new(true, 1.0));
    runtime.frame(1.0 / 60.0);
    let (x, y) = runtime.find("mark").unwrap();
    runtime.pointer_move(x, y);
    runtime.pointer_down(x, y);
    runtime.pointer_up(x, y);
    runtime.frame(1.0 / 60.0);
    assert_eq!(runtime.state.log, ["mark"]);
}

/// A second window over the same state takes only a compositor that may go to another thread.
#[test]
fn the_compositor_may_go_to_another_thread() {
    const fn goes<T: Send>() {}
    goes::<GlassCompositor<State>>();
    goes::<GlassPass>();
}

/// A dark message that comes out over a light bar, or goes back behind it.
fn told(state: &State) -> El {
    let mut group = state.glass.group("bar");
    let light = Glass::regular(grey(0.97), grey(0.09));
    let dark = Glass::regular(grey(0.13), grey(0.93));
    let message = group
        .piece("message", dark)
        .behind("bar")
        .shown(state.out)
        .quick()
        .size(160.0, 68.0)
        .radius(24.0)
        .label("message")
        .el()
        .absolute(80.0, 0.0);
    let bar = group.piece("bar", light).size(320.0, 64.0).pill();
    let bar = bar.label("bar").el().absolute(0.0, 80.0);
    let all = rune::el().w_full().h_full().children([message, bar]);
    rune::el().w_full().h_full().fill(Color::WHITE).child(
        rune::el()
            .absolute(20.0, 20.0)
            .size(320.0, 150.0)
            .child(group.el(all)),
    )
}

/// What goes behind a bar is covered by it, without a card as well: a machine that has none shows
/// all of the way.
#[test]
fn a_piece_behind_another_is_not_seen_in_it_without_a_card() {
    let Some(mut rig) = Rig::new(SIZE, 1.0, |s| {
        s.view = told;
        s.out = true;
    }) else {
        return;
    };
    rig.settle();
    let out = without_card(&mut rig).level(180.0, 54.0);
    assert!(out < 128.0, "the message is not there: {out}");
    rig.stepper.update(|state, _| state.out = false);
    for frame in 0..40 {
        rig.frames(1);
        let own = without_card(&mut rig);
        // The bar is from 100 to 164. The two run into one another at its edge.
        for y in [114.0, 124.0, 131.0, 140.0, 156.0] {
            let (under, beside) = (own.level(180.0, y), own.level(60.0, y));
            assert!(
                (under - beside).abs() < 6.0,
                "{under} under the message and {beside} beside it at {y} in frame {frame}"
            );
        }
    }
}

/// A bar with one piece that comes out of it and one that stands across it, of any size, colour
/// and place that `round` gives.
fn any(state: &State) -> El {
    let mut dice = Dice::new(u32::try_from(state.round).unwrap());
    let page = dice.colour();
    let mut within = |least: f32, most: f32| (least + (most - least) * dice.next()).round();
    let bar = [30.0, 100.0, within(200.0, 300.0), within(40.0, 80.0)];
    let out = [
        within(30.0, 150.0),
        within(8.0, 40.0),
        within(48.0, 180.0),
        within(40.0, 80.0),
    ];
    let across = [
        within(30.0, 250.0),
        within(60.0, 150.0),
        within(40.0, 90.0),
        within(40.0, 80.0),
    ];
    let radii = [0; 3].map(|_| within(8.0, 40.0));
    let glass = [0; 3].map(|_| Glass::regular(dice.colour(), dice.colour()));
    let mut group = state.glass.group("bar");
    let mut pieces = Vec::new();
    for (i, (key, [x, y, w, h])) in [("bar", bar), ("across", across), ("out", out)]
        .into_iter()
        .enumerate()
    {
        let mut piece = group.piece(key, glass[i]).size(w, h);
        piece = piece.radius(radii[i].min(w * 0.5).min(h * 0.5));
        if key == "out" {
            piece = piece.behind("bar").shown(state.out);
        }
        pieces.push(piece.label(key).el().absolute(x, y));
    }
    let all = rune::el().w_full().h_full().children(pieces);
    rune::el().w_full().h_full().fill(page).child(group.el(all))
}

/// The same pieces painted both ways, wherever they stand and while one of them moves. In the
/// notch where two run into one another the shader takes the slope of the outline only nearly, and
/// the thin light of the rim shows it: in one pixel of a hundred at most.
#[test]
fn pieces_that_meet_look_the_same_without_a_card() {
    let Some(mut rig) = Rig::new(SIZE, 1.0, |s| s.view = any) else {
        return;
    };
    for round in 0..6 {
        rig.stepper.update(|state, _| {
            state.round = round;
            state.out = !state.out;
        });
        rig.frames(1);
        for frame in 0..10 {
            // What is painted without a card is what the next frame shows.
            let own = without_card(&mut rig);
            rig.frames(1);
            let card = rig.picture();
            let mut far = 0;
            let mut most = (0, 0, 0);
            for y in 0..card.height {
                for x in 0..card.width {
                    let (a, b) = (card.pixel(x, y), own.pixel(x, y));
                    let off = a.iter().zip(b).map(|(a, b)| a.abs_diff(b)).max().unwrap();
                    far += usize::from(off > 3);
                    most = most.max((off, x, y));
                }
            }
            assert!(
                most.0 <= 48 && far <= card.width * card.height / 100,
                "round {round}, frame {frame}: {far} pixels differ, the most by {most:?}"
            );
        }
    }
}

/// Glass on a page that fades is not there where nothing is behind it, without a card as well.
#[test]
fn glass_over_nothing_is_not_there_without_a_card() {
    let Some(mut rig) = Rig::new(SIZE, 1.0, |s| s.view = crate::screens::fading) else {
        return;
    };
    rig.settle();
    let shown = rig.picture();
    let painted = without_card(&mut rig);
    for (x, y) in [(44.0, 44.0), (44.0, 66.0), (160.0, 60.0), (138.0, 60.0)] {
        for (a, b) in shown.at(x, y).into_iter().zip(painted.at(x, y)) {
            assert!(
                a.abs_diff(b) <= 3,
                "{x}, {y}: {:?} {:?}",
                shown.at(x, y),
                painted.at(x, y)
            );
        }
    }
}
