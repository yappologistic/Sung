//! The first frames of a window, before it has a graphics card.

use rune::compose::{Compositor as _, CpuFrame};
use rune::render::cpu_boot::CpuPainter;
use rune::{App, AppSpec, Color, Cx, El};
use rusty_glass::components::{Button, Menu, MenuItem};
use rusty_glass::material3::Seed;
use rusty_glass::{Edge, Env, Glass, GlassCompositor, GlassPass, scroll_edge, warm};

use crate::rig::{Picture, Rig, State, grey};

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
                rig.arrive();
                let name = format!("{which} glass of strength {strength} on a {page} page");
                like_the_card(&mut rig, &name);
            }
        }
    }
}

/// Two pieces, of which one lies over fine lines that end well inside of it.
fn lines(state: &State) -> El {
    let page = rune::el().w_full().h_full().fill(grey(0.9));
    let lines = (0..30_u8).map(|line| {
        let line = rune::el().absolute(84.0 + f32::from(line) * 4.0, 70.0);
        line.size(2.0, 60.0).fill(Color::BLACK)
    });
    let mut group = state.glass.group("bar");
    let one = group.piece("one", state.quiet).size(200.0, 120.0);
    let one = one.radius(28.0).el();
    let two = group.piece("two", state.quiet).size(48.0, 48.0).pill().el();
    let row = group.el(rune::row().gap(16.0).child(one).child(two));
    page.children(lines)
        .child(rune::row().absolute(40.0, 40.0).child(row))
}

/// Both painters look at the page under the glass, and find it as busy. Beside the glass, where
/// nothing is bent or blurred, their shadows are the same.
#[test]
fn the_shadow_over_words_is_as_deep_without_a_card() {
    for scale in [1.0, 1.5, 2.0] {
        let Some(mut rig) = Rig::new(SIZE, scale, |s| s.view = lines) else {
            return;
        };
        rig.arrive();
        let card = rig.picture();
        let own = without_card(&mut rig);
        let page = card.level(4.0, 4.0);
        for (x, y) in [(140.0, 162.0), (140.0, 170.0), (36.0, 100.0), (280.0, 93.0)] {
            let [card, own] = [&card, &own].map(|picture| page - picture.level(x, y));
            assert!((card - own).abs() <= 2.0, "{card} and {own} at {x}, {y}");
            assert!(y > 165.0 || card > 8.0, "{card} at {x}, {y}");
        }
    }
}

/// Two pieces of a group far from each other, and fine lines: a field of them between the two, which
/// lies under neither, and a narrow strip across one, in another place on every page.
fn far_apart(state: &State) -> El {
    let page = rune::el().w_full().h_full().fill(grey(0.9));
    let lines = |x: f32, y: f32, count: u8, height: f32| {
        let line = move |index: u8| {
            let line = rune::el().absolute(x + f32::from(index) * 4.0, y);
            line.size(2.0, height).fill(Color::BLACK)
        };
        (0..count).map(line)
    };
    #[expect(clippy::cast_precision_loss, reason = "a few pages")]
    let strip = 36.0 + 23.0 * state.page as f32;
    let mut group = state.glass.group("far");
    let mut place = |key: &str, x: f32, y: f32| {
        let piece = group.piece(key, state.quiet).size(80.0, 40.0).pill();
        piece.el().absolute(x, y)
    };
    let pieces = [place("one", 40.0, 40.0), place("two", 380.0, 220.0)];
    let whole = rune::el().w_full().h_full().children(pieces);
    let glass = group.el(whole).absolute(0.0, 0.0).w_full().h_full();
    page.children(lines(170.0, 20.0, 40, 260.0))
        .children(lines(strip, 36.0, 6, 48.0))
        .child(glass)
}

/// What is near no piece counts for nothing, however large the group is, and the rest counts by how
/// near it is. Both painters add it up in their own way.
#[test]
fn only_words_near_a_piece_deepen_the_shadow() {
    for scale in [1.0, 2.0] {
        let mut deepest = 0.0_f32;
        for page in 0..3 {
            let Some(mut rig) = Rig::new((500.0, 300.0), scale, |s| {
                (s.view, s.page) = (far_apart, page);
            }) else {
                return;
            };
            rig.arrive();
            let card = rig.picture();
            let own = without_card(&mut rig);
            // Under the piece that no line comes near. The mean, or the dither would count.
            let shadow = |picture: &Picture| {
                let places = (0..40_u8).map(|i| 400.0 + f32::from(i));
                let row = places.map(|x| picture.level(300.0, 4.0) - picture.level(x, 262.0));
                row.sum::<f32>() / 40.0
            };
            let [card, own] = [shadow(&card), shadow(&own)];
            // Only the card dithers, so each of the two may be half a level off.
            assert!(
                (card - own).abs() <= 1.0,
                "{card} and {own} on page {page} at {scale}"
            );
            assert!(card < 17.0, "{card} on page {page} at {scale}");
            deepest = deepest.max(card);
        }
        assert!(deepest > 7.0, "{deepest}: the lines are not seen at all");
    }
}

/// Glass over fine lines that lie under its right half alone, on a card. On page 1 the card fades,
/// so it is painted on a surface of its own that begins inside the window.
fn card(state: &State) -> El {
    let lines = (0..24_u8).map(|line| {
        let line = rune::el().absolute(134.0 + f32::from(line) * 4.0, 40.0);
        line.size(2.0, 60.0).fill(Color::BLACK)
    });
    let mut group = state.glass.group("one");
    let glass = group.piece("one", state.quiet).size(200.0, 100.0);
    let glass = glass.radius(28.0).el();
    let glass = group.el(rune::row().child(glass));
    let card = rune::el().absolute(100.0, 50.0).size(260.0, 170.0);
    let card = card.fill(grey(0.9)).children(lines);
    let card = card.child(glass.absolute(30.0, 20.0));
    let card = card.opacity([1.0, 0.9][state.page % 2]);
    rune::el().w_full().h_full().fill(grey(0.9)).child(card)
}

/// The glass looks for words where they are, also on a card that fades.
#[test]
fn the_shadow_over_words_is_as_deep_on_a_card_that_fades() {
    for scale in [1.0, 2.0] {
        let shadow = |page: usize| {
            let mut rig = Rig::new((400.0, 260.0), scale, |s| (s.view, s.page) = (card, page))?;
            rig.arrive();
            let picture = rig.picture();
            Some(picture.level(4.0, 4.0) - picture.level(230.0, 174.0))
        };
        let (Some(whole), Some(faded)) = (shadow(0), shadow(1)) else {
            return;
        };
        assert!(whole > 10.0 && faded > 0.8 * whole, "{whole} and {faded}");
    }
}

fn like_the_card(rig: &mut Rig, name: &str) {
    let card = rig.picture();
    let own = without_card(rig);
    for y in 0..card.height {
        for x in 0..card.width {
            let (a, b) = (card.pixel(x, y), own.pixel(x, y));
            assert!(
                a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 3),
                "{name} at {}: {a:?} with a card and {b:?} without one at {x}, {y}",
                rig.scale
            );
        }
    }
}

/// Two pieces far apart in a box that cuts them off: on page 0 at round corners, on page 1 it fades
/// out. Behind the second one the page is half there.
fn cut(state: &State) -> El {
    let mut group = state.glass.group("cut");
    let mut place = |key: &str, x: f32, y: f32| {
        let piece = group.piece(key, state.quiet).size(90.0, 44.0).radius(14.0);
        piece.el().absolute(x, y)
    };
    let pieces = [place("above", 10.3, -8.0), place("below", 170.0, 90.4)];
    let whole = rune::el().w_full().h_full().children(pieces);
    let glass = group.el(whole).absolute(0.0, 0.0).w_full().h_full();
    let hole = rune::el().size(250.0, 170.0).child(glass);
    let hole = if state.page == 0 {
        hole.clip_rounded(30.0)
    } else {
        hole.clip_fade(30.0, 0.0, 30.0, 0.0)
    };
    let part = |x: f32, width: f32, colour: Color| {
        let part = rune::el().absolute(x, 0.0).size(width, SIZE.1);
        part.fill(colour)
    };
    // What fades is painted on a surface of its own, and only there can the page be half there.
    let layer = rune::el()
        .size(330.0, 180.0)
        .absolute(9.0, 7.0)
        .opacity(0.8);
    let layer = layer
        .child(part(0.0, 140.0, Color::srgb(0x0030_5a9c)))
        .child(part(140.0, 220.0, Color::srgb(0x00c0_8030).alpha(0.5)))
        .child(hole.absolute(12.0, 14.0));
    let page = rune::el().w_full().h_full().fill(Color::WHITE);
    page.child(layer)
}

#[test]
fn glass_that_is_cut_off_looks_the_same_without_a_card() {
    for (page, scale) in [(0, 1.0), (1, 1.0), (0, 1.5)] {
        let Some(mut rig) = Rig::new(SIZE, scale, |s| {
            (s.view, s.page) = (cut, page);
            s.quiet = Glass::regular(grey(0.97), grey(0.09));
        }) else {
            return;
        };
        rig.arrive();
        like_the_card(&mut rig, &format!("glass cut off on page {page}"));
    }
}

/// A button near an end of the window, with a menu that lies outside of its group.
fn reaching(state: &State) -> El {
    let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
    let mut group = state.glass.group("group");
    let button = Button::new(&scheme, "opener", "Sort").on_press(|_: &mut State| {});
    let menu = Menu::new(&scheme, "menu", button, state.out).width(150.0);
    let menu = menu.item(MenuItem::new("Name").checked(true));
    let menu = menu.item(MenuItem::new("Age").checked(false));
    let row = rune::row().child(menu.el(&mut group));
    let [x, y] = [[4.0, 4.0], [250.0, 140.0]][state.page];
    let page = rune::el().w_full().h_full().fill(grey(0.3));
    page.child(group.el(row).absolute(x, y))
}

/// Its surface begins far from its container and is cut off by the window.
#[test]
fn a_menu_looks_the_same_without_a_card() {
    for (page, scale) in [(0, 1.0), (1, 1.5)] {
        let Some(mut rig) = Rig::new(SIZE, scale, |s| {
            (s.view, s.page) = (reaching, page);
        }) else {
            return;
        };
        rig.arrive();
        for out in [false, true, false] {
            rig.stepper.update(|state, _| state.out = out);
            rig.settle();
            like_the_card(&mut rig, &format!("a menu, {out}, at place {page}"));
        }
    }
}

/// Buttons that come out of the first, and a list that opens from it.
fn crowd(state: &State) -> El {
    let page = rune::el().w_full().h_full().fill(grey(0.11));
    let mut group = state.glass.group("crowd");
    let mut row = rune::row().gap(8.0);
    for index in 0..4 {
        let key = index.to_string();
        let piece = group.piece(&key, state.quiet).size(48.0, 48.0).pill();
        let piece = piece.on_press(|_: &mut State| {});
        row = row.child(
            if index == 0 {
                piece.el()
            } else {
                piece.behind("0").shown(state.out).el()
            }
            .key(key),
        );
    }
    let list = group.piece("list", state.quiet).size(160.0, 96.0);
    let list = list.radius(16.0).behind("0").opens().shown(state.out).el();
    let all = rune::col().gap(8.0).child(row).child(list);
    page.child(rune::row().absolute(24.0, 20.0).child(group.el(all)))
}

/// The same on the way, where pieces join and part and one is lit by a press. An edge that moves
/// lies between two pixels, so there it may be more, and no more than a trained eye finds in a
/// still picture.
#[test]
fn glass_that_moves_looks_the_same_without_a_card() {
    let dark = Glass::regular(grey(0.13), grey(0.93));
    let Some(mut rig) = Rig::new((264.0, 196.0), 1.0, |s| {
        s.view = crowd;
        s.quiet = dark;
    }) else {
        return;
    };
    rig.arrive();
    for out in [true, false] {
        rig.press("0");
        rig.stepper.update(|state, _| state.out = out);
        rig.frames(1);
        for frame in 0..30 {
            if frame == 10 {
                rig.release("0");
            }
            // Every second frame, and of the way back the others.
            if (frame % 2 == 0) != out {
                rig.frames(1);
                continue;
            }
            // It takes no time, so the card draws the same moment after it.
            let own = without_card(&mut rig);
            rig.frames(1);
            let card = rig.picture();
            let mut off = 0;
            for y in 0..card.height {
                for x in 0..card.width {
                    let (a, b) = (card.pixel(x, y), own.pixel(x, y));
                    let most = a.iter().zip(b).map(|(a, b)| a.abs_diff(b)).max();
                    off += usize::from(most > Some(3));
                    assert!(
                        most <= Some(8),
                        "frame {frame}, out {out}: {a:?} with a card and {b:?} without one at \
                         {x}, {y}"
                    );
                }
            }
            assert!(off < 20, "frame {frame}, out {out}: {off} pixels");
        }
    }
}

/// A list that opens over a page that changes.
fn changing(state: &State, _: &mut Cx<State>) -> El {
    let page = rune::el().w_full().h_full().fill(grey(0.1));
    let under = rune::el().absolute(20.0, 20.0).size(60.0, 60.0);
    let under = under.fill(grey([0.3, 0.6][state.page % 2]));
    let mut group = state.glass.group("menu");
    let button = group.piece("button", state.quiet).size(48.0, 48.0).pill();
    let button = button.el();
    let list = group.piece("list", state.quiet).size(120.0, 100.0);
    let list = list.radius(16.0).behind("button").opens().shown(state.out);
    let menu = rune::col().gap(8.0).child(button).child(list.el());
    page.child(under)
        .child(rune::row().absolute(30.0, 24.0).child(group.el(menu)))
}

/// Without a card every pixel costs the processor. What did not change is not painted again, and
/// that is never seen: the picture is that of a window painted anew in every frame.
#[test]
fn without_a_card_only_what_changed_is_painted_again() {
    let (width, height) = (180_u16, 200_u16);
    let size = (f32::from(width), f32::from(height));
    let bytes = usize::from(width) * 4;
    let run = |anew: bool| {
        let app = App::new(AppSpec::new("kept", size, State::default, changing));
        let mut runtime = app.headless_runtime(size, rune::Env::new(false, 1.0));
        let mut compositor = GlassCompositor::new(|state: &State| &state.glass);
        let mut painter = CpuPainter::new(1);
        let mut pixels = vec![0_u8; bytes * usize::from(height)];
        let mut frames = Vec::new();
        for frame in 0..100 {
            match frame {
                12 => runtime.update(|state, _| state.page += 1),
                20 | 60 => runtime.update(|state, _| state.out = !state.out),
                25 => runtime.update(|state, _| state.page += 1),
                _ => {}
            }
            runtime.frame(1.0 / 60.0);
            if anew {
                painter = CpuPainter::new(1);
                pixels.fill(0);
            }
            let mut now = CpuFrame::new(
                &mut painter,
                &mut pixels,
                (width.into(), height.into()),
                bytes,
                false,
                false,
                1.0 / 60.0,
                0.0,
                &mut runtime,
            );
            compositor.render_cpu(&mut now);
            let painted = now.finish().unwrap();
            frames.push((pixels.clone(), painted.dirty_tiles, painted.tiles));
        }
        frames
    };
    let (kept, anew) = (run(false), run(true));
    for (frame, (kept, anew)) in kept.iter().zip(&anew).enumerate() {
        assert!(kept.0 == anew.0, "frame {frame} is another picture");
        assert_eq!(anew.1, anew.2);
    }
    let painted = |frame: usize| kept[frame].1;
    assert_eq!([painted(10), painted(18), painted(99)], [0; 3]);
    // What changes behind the glass, or in it, is painted.
    assert!(painted(12) > 1 && painted(22) > 1);
}

/// A program that ends while the driver builds a pipeline can crash in the driver.
#[test]
fn nothing_is_built_any_more_once_the_window_is_closed() {
    // One of them is called "rune-gpu-warm", and on a Mac "rune-gpu-prewarm".
    let building = || sung_testkit::threads().contains("rune-gpu-");
    // The system names a thread a moment after it started, and lists it a moment after it was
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
    rig.arrive();
    rig.stepper.update(|state, _| state.page = 1);
    rig.frames(1);
    let first = rig.picture();
    let [r, g, b] = first.pixel(40 + 80, 60 + 32);
    assert!(r > 240 && g < 12 && b < 12, "the mark is {:?}", [r, g, b]);
    rig.arrive();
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

/// Glass on a page that fades is not there where nothing is behind it, without a card as well.
#[test]
fn glass_over_nothing_is_not_there_without_a_card() {
    let Some(mut rig) = Rig::new(SIZE, 1.0, |s| s.view = crate::screens::fading) else {
        return;
    };
    rig.arrive();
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
