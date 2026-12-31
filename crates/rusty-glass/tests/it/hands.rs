//! What glass does in a hand: a press that goes along, away and back.

use rune::{Color, El, Key, TouchPhase};
use rusty_glass::Selection;
use rusty_glass::components::{Button, Menu, MenuItem, Segments, Switch, Toolbar};
use rusty_glass::material3::Seed;

use crate::history::{Bare, FRAME};
use crate::rig::{Picture, Rig, State};

/// Three choices, and what was chosen goes to `page`. Each of them is written down as well.
fn spans(state: &State, backward: bool) -> El {
    let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
    let mut group = state.glass.group("spans");
    let spans = Segments::new(&scheme, "span", "Span", state.page)
        .item("Day")
        .item("Week")
        .item("Month")
        .right_to_left(backward)
        .on_choose(&mut group, |state: &mut State, page, _| {
            state.page = page;
            state.log.push(format!("{page}"));
        });
    rune::el()
        .w_full()
        .h_full()
        .fill(Color::WHITE)
        .child(rune::row().absolute(16.0, 16.0).child(group.el(spans)))
}

/// A press goes on along the row and takes the marker with it. The choice is made where the hand
/// lets go, once, and not at all where it comes back or gives up.
#[test]
fn a_hand_takes_the_marker_of_a_row_along() {
    for backward in [false, true] {
        let mut rig = Bare::sized(
            (340.0, 80.0),
            State {
                view: if backward {
                    |state| spans(state, true)
                } else {
                    |state| spans(state, false)
                },
                ..State::default()
            },
            |state, _| (state.view)(state),
            |state| &state.glass,
        );
        rig.rest();
        let place = |rig: &Bare<State>, at: usize| rig.runtime.find(&format!("span/{at}")).unwrap();
        let drag = |rig: &mut Bare<State>, way: &[usize]| {
            let (x, y) = place(rig, way[0]);
            rig.runtime.pointer_move(x, y);
            rig.runtime.pointer_down(x, y);
            for at in way {
                let (x, y) = place(rig, *at);
                rig.runtime.pointer_move(x, y);
                rig.frame(FRAME);
            }
            place(rig, way[way.len() - 1])
        };
        let (x, y) = drag(&mut rig, &[0, 1, 2]);
        assert!(rig.runtime.state.log.is_empty(), "chosen on the way");
        rig.runtime.pointer_up(x, y);
        rig.rest();
        assert_eq!(rig.runtime.state.log, ["2"]);
        // Not the one that is marked, but one beside it: the marker comes to the hand.
        let (x, y) = drag(&mut rig, &[0, 1]);
        rig.runtime.pointer_up(x, y);
        rig.rest();
        assert_eq!(rig.runtime.state.log, ["2", "1"]);
        // There and back again, and away with Escape.
        let (x, y) = drag(&mut rig, &[1, 0, 1]);
        rig.runtime.pointer_up(x, y);
        rig.rest();
        let (x, y) = drag(&mut rig, &[1, 2]);
        rig.key(Key::Escape);
        rig.frame(FRAME);
        rig.runtime.pointer_up(x, y);
        rig.rest();
        // Down out of the row is no way along it, and no press on it either.
        let (x, y) = place(&rig, 0);
        rig.runtime.pointer_down(x, y);
        rig.runtime.pointer_move(x, 200.0);
        rig.frame(FRAME);
        rig.runtime.pointer_up(x, 200.0);
        rig.rest();
        assert_eq!(rig.runtime.state.log, ["2", "1"], "backward {backward}");
        assert_eq!(rig.runtime.state.page, 1);
    }
}

/// The marker reaches for a choice that is pressed, and gives it up when the finger goes away.
#[test]
fn a_marker_answers_a_press_on_another_choice() {
    let Some(mut rig) = Rig::new((340.0, 260.0), 1.0, |s| {
        s.view = |state| spans(state, false);
    }) else {
        return;
    };
    rig.settle();
    let (x, y) = rig.place("span/2");
    let to = |rig: &mut Rig, (x, y): (f32, f32), row: f32| {
        rig.stepper.runtime_mut().pointer_move(x, y);
        rig.frames(60);
        rig.settle();
        // How dark the row is, which is how large the marker is.
        let picture = rig.picture();
        let along = (64..1200_u16).map(|at| f32::from(at) * 0.25);
        along.map(|x| 255.0 - picture.level(x, row)).sum::<f32>()
    };
    let hovered = to(&mut rig, (x, y), y);
    rig.press("span/2");
    let pressed = to(&mut rig, (x, y), y);
    // Straight down, which is no way along the row.
    let gone = to(&mut rig, (x, 250.0), y);
    let back = to(&mut rig, (x, y), y);
    assert!(pressed > hovered + 500.0, "{hovered} to {pressed}");
    assert!(gone < pressed - 500.0, "{pressed} to {gone}");
    assert!((back - pressed).abs() < 100.0, "{pressed} to {back}");
    rig.release("span/2");
    rig.settle();
    assert_eq!(rig.stepper.state().log, ["2"]);
}

/// One of each kind that answers a press: glass, what lies on glass, a switch and a line of a menu.
fn pressable(state: &State) -> El {
    let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
    let mut group = state.glass.group("all");
    let says = |what: &'static str| move |state: &mut State| state.log.push(what.into());
    let glass = Button::new(&scheme, "glass", "Glass").on_press(says("glass"));
    let bar = Toolbar::new(&scheme, "bar", "Tools")
        .child(|ground| {
            let flat = Button::new(&scheme, "flat", "Flat");
            flat.on_press(says("flat")).on(ground)
        })
        .child(|ground| {
            let switch = Switch::new("switch", "Switch", false);
            switch.on_press(says("switch")).on(ground)
        })
        .el(&mut group);
    let opener = Button::new(&scheme, "more", "More").on_press(says("more"));
    let menu = Menu::new(&scheme, "lines", opener, true)
        .item(MenuItem::new("Line"))
        .on_choose(|state: &mut State, _, _| state.log.push("lines/0".into()))
        .el(&mut group);
    let all = rune::row()
        .gap(16.0)
        .child(glass.el(&mut group))
        .child(bar)
        .child(menu);
    rune::el()
        .w_full()
        .h_full()
        .fill(Color::WHITE)
        .child(rune::row().absolute(16.0, 16.0).child(group.el(all)))
}

/// A control whose press would not count if it ended now does not look pressed, looks so again when
/// the pointer is back, and then counts.
#[test]
fn a_press_that_leaves_a_control_lets_it_go() {
    let Some(mut rig) = Rig::new((620.0, 180.0), 1.0, |s| s.view = pressable) else {
        return;
    };
    rig.settle();
    let away = (8.0, 170.0);
    for key in ["glass", "flat", "switch", "lines/0"] {
        let (x, y) = rig.place(key);
        // Straight down from a switch: a hand that goes along it takes its handle with it.
        let away = if key == "switch" { (x, away.1) } else { away };
        let to = |rig: &mut Rig, (x, y): (f32, f32)| {
            rig.stepper.runtime_mut().pointer_move(x, y);
            // Rune's own movements are not the glass's, and take less than this.
            for _ in 0..14 {
                rig.stepper.step_by(0.05).unwrap();
            }
            rig.arrive();
            // Rune draws words sharp again when their scale has stood still for a moment.
            rig.frames(20);
            rig.picture()
        };
        let still = to(&mut rig, away);
        rig.press(key);
        let pressed = to(&mut rig, (x, y));
        let apart = |a: &Picture, b: &Picture| {
            let (mut most, mut count) = (0, 0);
            for y in 0..a.height {
                for x in 0..a.width {
                    let pair = a.pixel(x, y).into_iter().zip(b.pixel(x, y));
                    let far = pair.map(|(a, b)| a.abs_diff(b)).max().unwrap_or(0);
                    most = most.max(far);
                    count += usize::from(far > 3);
                }
            }
            (most, count)
        };
        assert!(apart(&still, &pressed).1 > 20, "{key} does not answer");
        let left = to(&mut rig, away);
        assert!(apart(&still, &left).0 <= 3, "{key} stays pressed");
        let back = to(&mut rig, (x, y));
        assert!(apart(&pressed, &back).0 <= 3, "{key} is not pressed again");
        to(&mut rig, away);
        rig.stepper.runtime_mut().pointer_up(away.0, away.1);
        rig.settle();
        assert!(rig.stepper.state().log.is_empty(), "{key} counted");
        rig.press(key);
        to(&mut rig, away);
        to(&mut rig, (x, y));
        rig.release(key);
        rig.settle();
        let log = std::mem::take(&mut rig.stepper.runtime_mut().state.log);
        assert_eq!(log, [key], "a press that came back counts");
    }
}

/// The handle of a switch grows and shrinks as a circle: its corners are not there before its size.
#[test]
fn the_handle_of_a_switch_stays_round() {
    fn switch(state: &State) -> El {
        let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
        let mut group = state.glass.group("all");
        let bar = Toolbar::new(&scheme, "bar", "Tools")
            .child(|ground| {
                let switch = Switch::new("switch", "Switch", !state.out);
                switch.on_press(|s: &mut State| s.out = true).on(ground)
            })
            .el(&mut group);
        let all = rune::row().absolute(16.0, 16.0).child(group.el(bar));
        rune::el().w_full().h_full().fill(Color::WHITE).child(all)
    }
    let Some(mut rig) = Rig::new((120.0, 96.0), 4.0, |s| s.view = switch) else {
        return;
    };
    rig.settle();
    let (x, y) = rig.place("switch");
    rig.press("switch");
    rig.frames(30);
    rig.release("switch");
    let mut seen = 0;
    for frame in 0..40 {
        rig.frames(1);
        let picture = rig.picture();
        // Inside of the outline of the track, a pill of 52 by 32 points with a line of 2.
        let dark = |dx: i16, dy: i16| {
            let [dx, dy] = [dx, dy].map(|v| f32::from(v) * 0.25);
            let inside = (dx.abs() - 10.0).max(0.0).hypot(dy) < 13.0;
            inside && picture.level(x + dx, y + dy) < 100.0
        };
        let all = (-92..92).flat_map(|dx| (-52..52).map(move |dy| (dx, dy)));
        let handle: Vec<_> = all.filter(|(dx, dy)| dark(*dx, *dy)).collect();
        let ends = |of: fn(&(i16, i16)) -> i16| {
            let low = handle.iter().map(of).min().unwrap_or(0);
            f32::from(handle.iter().map(of).max().unwrap_or(0) - low + 1)
        };
        let (wide, high) = (ends(|at| at.0), ends(|at| at.1));
        // While the track is dark as well, or the handle as high as the track, there is no telling.
        if wide > 96.0 || high > 96.0 || handle.is_empty() {
            continue;
        }
        seen += 1;
        let count = f32::from(u16::try_from(handle.len()).unwrap());
        let share = count / (wide * high);
        // A circle fills 0.785 of the square around it.
        assert!((0.74..0.82).contains(&share), "{share} in {frame}");
    }
    assert!(seen > 20, "it was seen in {seen} frames");
}

/// A row of glass buttons, two of which come out of the first.
fn family(state: &State) -> El {
    let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
    let mut group = state.glass.group("all");
    let says = |what: &'static str| move |state: &mut State| state.log.push(what.into());
    let first = Button::new(&scheme, "first", "First").on_press(says("first"));
    let row = rune::row().gap(8.0).child(first.el(&mut group));
    let row = row.children(["second", "third"].map(|key| {
        let button = Button::new(&scheme, key, "Other").behind("first");
        button.shown(state.out).on_press(says(key)).el(&mut group)
    }));
    let all = rune::row().absolute(16.0, 16.0).child(group.el(row));
    rune::el().w_full().h_full().fill(Color::WHITE).child(all)
}

/// The picture when everything has come to rest and Rune has drawn the words sharp again.
fn at_rest(rig: &mut Rig) -> Picture {
    rig.settle();
    rig.frames(20);
    rig.picture()
}

/// The most that two pictures differ in a pixel.
fn apart(a: &Picture, b: &Picture) -> u8 {
    let mut most = 0;
    for y in 0..a.height {
        for x in 0..a.width {
            let pair = a.pixel(x, y).into_iter().zip(b.pixel(x, y));
            most = pair.map(|(a, b)| a.abs_diff(b)).fold(most, u8::max);
        }
    }
    most
}

/// Two fingers, in every order: no button stays pressed or counts twice, and the next tap counts.
#[test]
fn two_fingers_leave_nothing_pressed() {
    let Some(mut rig) = Rig::new((420.0, 120.0), 1.0, |s| {
        (s.view, s.out) = (family, true);
    }) else {
        return;
    };
    let still = at_rest(&mut rig);
    let mut clock = 0.0;
    let places = ["first", "third"].map(|key| rig.place(key));
    let (down, up) = (TouchPhase::Started, TouchPhase::Ended);
    // Which finger does what: they are 0 and 1 and stay on their buttons.
    for story in [
        [(0, down), (1, down), (0, up), (1, up)],
        [(0, down), (1, down), (1, up), (0, up)],
        [(0, down), (1, down), (1, TouchPhase::Cancelled), (0, up)],
        [(0, down), (1, down), (0, TouchPhase::Cancelled), (1, up)],
    ] {
        for (finger, phase) in story {
            let (x, y) = places[finger];
            clock += 0.2;
            let id = finger as u64 + 1;
            rig.stepper.runtime_mut().touch(id, phase, x, y, clock);
            rig.frames(8);
        }
        let after = at_rest(&mut rig);
        assert!(apart(&still, &after) <= 3, "{story:?} leaves something");
        // Rune may take two fingers for a gesture of its own, and then neither counts.
        let log = std::mem::take(&mut rig.stepper.runtime_mut().state.log);
        let times = |key: &str| log.iter().filter(|one| *one == key).count();
        assert!(times("first") <= 1 && times("third") <= 1, "{log:?}");
        for phase in [TouchPhase::Started, TouchPhase::Ended] {
            clock += 0.2;
            let (x, y) = places[1];
            rig.stepper.runtime_mut().touch(9, phase, x, y, clock);
            rig.frames(4);
        }
        let log = std::mem::take(&mut rig.stepper.runtime_mut().state.log);
        assert_eq!(log, ["third"], "the tap after {story:?}");
    }
}

/// A press may come at any moment while a button comes out or goes home. The button counts it or
/// not, never twice, and afterwards nothing is left of it.
#[test]
fn a_press_on_a_piece_in_flight_leaves_nothing_behind() {
    let Some(mut rig) = Rig::new((420.0, 120.0), 1.0, |s| {
        (s.view, s.out) = (family, true);
    }) else {
        return;
    };
    let away = (400.0, 110.0);
    let there = {
        let state = |rig: &mut Rig, out: bool| {
            rig.stepper.update(|state, _| state.out = out);
            rig.stepper.runtime_mut().pointer_move(away.0, away.1);
            at_rest(rig)
        };
        [state(&mut rig, false), state(&mut rig, true)]
    };
    let (x, y) = rig.place("third");
    let mut counted = [0; 2];
    for out in [true, false] {
        for (wait, held) in [(2, 3), (8, 12), (20, 3)] {
            rig.stepper.update(|state, _| state.out = !out);
            at_rest(&mut rig);
            rig.stepper.update(|state, _| state.out = out);
            rig.frames(wait);
            rig.stepper.runtime_mut().pointer_move(x, y);
            rig.stepper.runtime_mut().pointer_down(x, y);
            rig.frames(held);
            rig.stepper.runtime_mut().pointer_up(x, y);
            rig.frames(2);
            rig.stepper.runtime_mut().pointer_move(away.0, away.1);
            let after = at_rest(&mut rig);
            let far = apart(&there[usize::from(out)], &after);
            assert!(far <= 3, "out {out}, after {wait} for {held}: {far}");
            let log = std::mem::take(&mut rig.stepper.runtime_mut().state.log);
            assert!(
                log.len() <= 1 && log.iter().all(|key| key == "third"),
                "{log:?}"
            );
            counted[usize::from(out)] += log.len();
        }
    }
    // One that is nearly there counts, and one that has been sent away does not.
    assert!(counted[1] >= 1, "{counted:?}");
    assert_eq!(counted[0], 0, "{counted:?}");
}

/// The same as in a lying row: the hand goes down along the choices and takes the marker with it.
#[test]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "pixels of a small window"
)]
fn a_hand_takes_the_marker_of_a_standing_row_along() {
    let mut rig = Bare::sized(
        (120.0, 240.0),
        State::default(),
        |state: &State, _| {
            let ink = rune::Live::new(Color::BLACK);
            let mut row = Selection::new(&state.glass, "row", Some(state.page), &ink)
                .vertical()
                .marker(Color::BLACK, Color::WHITE);
            for name in ["One", "Two", "Three"] {
                row = row.cell(56.0, name, |_| rune::el());
            }
            let row = row.on_choose(|state: &mut State, page, _| {
                state.page = page;
                state.log.push(format!("{page}"));
            });
            let row = rune::row().absolute(20.0, 20.0).child(row);
            rune::el().w_full().h_full().fill(Color::WHITE).child(row)
        },
        |state| &state.glass,
    );
    rig.rest();
    let place = |rig: &Bare<State>, at: usize| rig.runtime.find(&format!("row/{at}")).unwrap();
    let (x, from) = place(&rig, 0);
    let (_, to) = place(&rig, 2);
    // How far down it is dark: the marker is black and the page white.
    let middle = |rig: &mut Bare<State>| {
        let pixels = rig.paint(0.0, true);
        let dark = |y: &usize| pixels[(y * 120 + x as usize) * 4] < 128;
        let dark: Vec<usize> = (0..240).filter(dark).collect();
        dark.iter().sum::<usize>() as f32 / dark.len() as f32
    };
    rig.runtime.pointer_move(x, from);
    rig.runtime.pointer_down(x, from);
    for step in 1..=10_u8 {
        let y = from + (to - from) * f32::from(step) / 10.0;
        rig.runtime.pointer_move(x, y);
        rig.frame(FRAME);
        rig.frame(FRAME);
    }
    for _ in 0..30 {
        rig.frame(FRAME);
    }
    let held = middle(&mut rig);
    assert!(
        (held - to).abs() < 3.0,
        "it stands at {held}, the hand at {to}"
    );
    assert!(rig.runtime.state.log.is_empty(), "chosen on the way");
    rig.runtime.pointer_up(x, to);
    rig.rest();
    assert_eq!(rig.runtime.state.log, ["2"]);
}

/// What glass is to the page behind it.
const WAYS: [&str; 5] = ["glass", "ornament", "away", "pressed", "dragged"];

/// Glass over a page of cards that scrolls, in the way of `WAYS` that `page` says.
fn over_cards(state: &State) -> El {
    let cards = (0..20).map(|card| {
        rune::el()
            .key(format!("card {card}"))
            .w_full()
            .h(80.0)
            .min_h(80.0)
            .on_press(|state: &mut State| state.log.push("card".to_owned()))
            .label("Card")
    });
    let list = rune::col()
        .w_full()
        .h_full()
        .scroll(rune::ScrollSpec::default())
        .child(rune::col().w_full().children(cards));
    let way = WAYS[state.page];
    let mut group = state.glass.group("group");
    let tool = rune::el()
        .size(40.0, 40.0)
        .on_press(|state: &mut State| state.log.push("tool".to_owned()))
        .label("Tool");
    let piece = group.piece("glass", state.quiet).size(200.0, 64.0).pill();
    let piece = piece.shown(way != "away").child(tool).el();
    let row = rune::row().absolute(20.0, 20.0);
    let row = match way {
        "ornament" => row.child(piece.inert()),
        "pressed" => row
            .child(rune::row().child(piece))
            .on_press(|state: &mut State| state.log.push("row".to_owned()))
            .label("Row"),
        "dragged" => row
            .child(rune::row().child(piece))
            .on_drag(|state: &mut State, drag, _| {
                if drag.phase == rune::Phase::Up {
                    state.log.push(format!("{}", drag.dx));
                }
            }),
        _ => row.child(piece),
    };
    let page = rune::el().w_full().h_full().fill(Color::WHITE);
    page.child(list).child(group.el(row))
}

fn cards(way: usize) -> Bare<State> {
    let state = State {
        view: over_cards,
        page: way,
        ..State::default()
    };
    let mut rig = Bare::sized((320.0, 240.0), state, crate::rig::view, |s| &s.glass);
    rig.rest();
    rig
}

/// A press on glass ends there, or in what the application has around it, and what is no glass to a
/// person is none to a press.
#[test]
fn a_press_on_glass_goes_to_the_glass() {
    // On the glass beside the tool, on the tool, and beside the glass.
    let points = [(40.0, 52.0), (120.0, 52.0), (260.0, 52.0)];
    for (way, expected) in [
        ["", "tool", "card"],
        ["card", "card", "card"],
        ["card", "card", "card"],
        ["row", "tool", "card"],
        ["30", "tool", "card"],
    ]
    .into_iter()
    .enumerate()
    {
        for ((x, y), expected) in points.into_iter().zip(expected) {
            let mut rig = cards(way);
            let to = if expected == "30" { x + 30.0 } else { x };
            rig.runtime.pointer_move(x, y);
            rig.runtime.pointer_down(x, y);
            rig.frame(FRAME);
            rig.runtime.pointer_move(to, y);
            rig.frame(FRAME);
            rig.runtime.pointer_up(to, y);
            rig.frame(FRAME);
            let log = rig.runtime.state.log.join(" ");
            assert_eq!(log, expected, "{} at {x}", WAYS[way]);
        }
    }
}

/// The wheel and a finger that scrolls mean the page, over the glass too, and press nothing.
#[test]
fn a_page_scrolls_under_the_glass_on_it() {
    let top = |rig: &Bare<State>| {
        let card = rig.runtime.elements().into_iter();
        let mut card = card.filter(|el| el.key.as_deref() == Some("card 0"));
        card.next().unwrap().rect[1]
    };
    let (x, y) = (40.0, 52.0);
    for finger in [false, true] {
        let mut rig = cards(0);
        if finger {
            for step in 0..=6_u8 {
                let phase = [TouchPhase::Started, TouchPhase::Moved][usize::from(step > 0)];
                let part = f32::from(step);
                let clock = 1.0 + 0.02 * f64::from(step);
                rig.runtime.touch(1, phase, x, y - 8.0 * part, clock);
                rig.frame(FRAME);
            }
            rig.runtime.touch(1, TouchPhase::Ended, x, y - 48.0, 1.2);
        } else {
            rig.runtime.wheel(x, y, -40.0);
        }
        rig.rest();
        assert!(top(&rig) < -30.0, "finger {finger}: {}", top(&rig));
        assert_eq!(rig.runtime.state.log.join(" "), "");
    }
}

/// The pointer coming over it is nothing the application has to write its view for, and a screen
/// reader finds only what stands on it.
#[test]
fn a_surface_is_quiet() {
    let mut rig = cards(0);
    let views = rig.runtime.state.views.get();
    for x in [40.0, 300.0, 50.0] {
        rig.runtime.pointer_move(x, 52.0);
        rig.frame(FRAME);
    }
    assert_eq!(rig.runtime.state.views.get(), views);
    let tree = rig.runtime.accessibility_tree().nodes;
    let press = |node: &rune::a11y::Node| node.supports_action(rune::a11y::Action::Click);
    let mut names = tree.iter().filter(|(_, node)| press(node));
    assert!(names.all(|(_, node)| matches!(node.label(), Some("Card" | "Tool"))));
    assert_eq!(rig.runtime.a11y_audit().len(), 0);
}
