//! The queue and the words made wider and narrower by the handle beside them.

use std::collections::BTreeMap;

use rune::Key;
use sung_model::{Command, Setting};
use sung_testkit::State;

use crate::rig::{FRAME, Rig, Screen, WIDE};

const HANDLE: &str = "side handle";

fn asks(width: u16) -> Command {
    Command::Set(Setting::SideWidth(width))
}

/// Does what was asked of the engine with the width, as the engine does.
fn answer(rig: &mut Rig) -> Vec<Command> {
    let asked = rig.asked();
    for command in &asked {
        if let Command::Set(setting @ Setting::SideWidth(_)) = command {
            rig.engine.change(|now| {
                let mut settings = (*now.settings).clone();
                settings.apply(setting.clone());
                now.settings = settings.into();
            });
        }
    }
    rig.wait(FRAME);
    asked
}

fn open(screen: Screen, side: &str) -> Rig {
    let mut rig = Rig::new(State::Playing, screen);
    rig.click(side);
    rig.wait(1.0);
    rig.asked();
    rig
}

/// Where everything with a name stands that takes part in the layout, from side to side.
fn places(rig: &mut Rig) -> BTreeMap<String, [f32; 2]> {
    let all = rig.elements().into_iter();
    // The seek bar goes on with the song, and the words move by themselves.
    let still = |key: &str| !key.contains("seek") && !key.contains("line");
    let named = all.filter_map(|el| Some((el.key.filter(|key| still(key))?, el.rect)));
    named.map(|(key, rect)| (key, [rect[0], rect[2]])).collect()
}

/// In a larger interface a point of the pointer is a point of the pane, and the pane keeps its
/// bounds in those.
#[test]
fn it_goes_with_the_pointer_in_a_larger_interface() {
    let mut rig = Rig::sized(State::Playing, Screen::new(1800.0, 1200.0), 150);
    rig.click("bar queue");
    rig.wait(1.0);
    rig.asked();
    let [end, wide] = edges(&mut rig);
    let (x, y) = rig.place(HANDLE);
    rig.runtime().pointer_move(x, y);
    rig.runtime().pointer_down(x, y);
    for (by, most) in [(60.0, 60.0), (-20.0, -20.0), (900.0, 640.0 - wide)] {
        rig.runtime().pointer_move(x - by, y);
        rig.wait(FRAME);
        let now = edges(&mut rig);
        assert!((now[0] - (end - most)).abs() < 1.0, "{by}: {now:?}");
        assert!((now[1] - (wide + most)).abs() < 1.0, "{by}: {now:?}");
    }
    rig.runtime().pointer_up(x - 900.0, y);
    rig.wait(FRAME);
    assert_eq!(answer(&mut rig), [asks(640)]);
}

/// The pages, the bar and all that is in them keep up with the edge while the pointer has it.
#[test]
fn nothing_lags_behind_the_edge() {
    let mut rig = open(Screen::new(1500.0, 900.0), "bar queue");
    let (x, y) = rig.place(HANDLE);
    rig.runtime().pointer_move(x, y);
    rig.runtime().pointer_down(x, y);
    rig.wait(0.5);
    for by in [60.0_f32, 150.0, 30.0] {
        rig.runtime().pointer_move(x - by, y);
        rig.wait(FRAME);
        let soon = places(&mut rig);
        rig.wait(1.0);
        let late = places(&mut rig);
        assert!(soon.len() > 50);
        for (key, at) in &soon {
            let off = late.get(key).map(|then| [then[0] - at[0], then[1] - at[1]]);
            let off = off.unwrap_or_default();
            assert!(
                off.iter().all(|off| off.abs() < 1.0),
                "{by}: {key} is {off:?} away"
            );
        }
    }
}

/// Where the main pane ends and how wide the other one is.
fn edges(rig: &mut Rig) -> [f32; 2] {
    let (main, side) = (rig.find("main").rect, rig.find("side").rect);
    [main[0] + main[2], side[2]]
}

#[test]
fn the_edge_goes_with_the_pointer_and_stays_where_it_is_let_go() {
    for side in ["bar queue", "bar lyrics"] {
        let mut rig = open(WIDE, side);
        let [end, wide] = edges(&mut rig);
        let (x, y) = rig.place(HANDLE);
        rig.runtime().pointer_move(x, y);
        rig.runtime().pointer_down(x, y);
        rig.wait(FRAME);
        let bar = rig.find("side handle bar").rect;
        assert!((4.5..11.5).contains(&bar[2]), "it grows at once: {bar:?}");
        for by in [20.0, 60.0, 90.0, 40.0_f32] {
            rig.runtime().pointer_move(x - by, y);
            rig.wait(FRAME);
            let now = edges(&mut rig);
            assert!((now[0] - (end - by)).abs() < 1.0, "{side} {by}: {now:?}");
            assert!((now[1] - (wide + by)).abs() < 1.0, "{side} {by}: {now:?}");
            let (handle, bar) = (rig.find(HANDLE).rect, rig.find("side handle bar").rect);
            let off = handle[0] + handle[2] * 0.5 - bar[0] - bar[2] * 0.5;
            assert!(off.abs() < 1.0, "{side} {by}: the bar is {off} away");
            assert_eq!(rig.asked(), [], "it is still held");
        }
        rig.runtime().pointer_up(x - 40.0, y);
        // The engine takes its time.
        rig.wait(0.2);
        assert!((edges(&mut rig)[1] - 400.0).abs() < 1.0);
        assert_eq!(answer(&mut rig), [asks(400)]);
        rig.wait(0.5);
        assert!((edges(&mut rig)[1] - 400.0).abs() < 1.0);
        // It is there again the next time.
        rig.click("close side");
        rig.wait(1.0);
        rig.click(side);
        rig.wait(1.0);
        assert!((edges(&mut rig)[1] - 400.0).abs() < 1.0);
    }
}

#[test]
fn two_presses_give_the_usual_width_back() {
    let mut rig = open(WIDE, "bar queue");
    rig.engine.change(|now| {
        let mut settings = (*now.settings).clone();
        settings.side_width = 500;
        now.settings = settings.into();
    });
    rig.wait(1.0);
    assert!((edges(&mut rig)[1] - 500.0).abs() < 1.0);
    rig.click(HANDLE);
    rig.click(HANDLE);
    assert_eq!(answer(&mut rig), [asks(0)]);
    rig.wait(1.0);
    assert!((edges(&mut rig)[1] - 360.0).abs() < 1.0);
}

/// Neither pane is pushed out, and no other one goes to make room.
#[test]
fn it_ends_where_a_pane_would_be_too_narrow() {
    for width in [840.0, 1000.0, 1200.0, 1600.0, 1920.0] {
        let mut rig = open(Screen::new(width, 800.0), "bar queue");
        let before = rig.find("rail").rect;
        let [end, wide] = edges(&mut rig);
        let left = rig.find("main").rect[0];
        for to in [-2000.0, 2000.0_f32] {
            let (x, y) = rig.place(HANDLE);
            rig.runtime().pointer_move(x, y);
            rig.runtime().pointer_down(x, y);
            rig.runtime().pointer_move(x + to, y);
            rig.wait(FRAME);
            let [now, side] = edges(&mut rig);
            let most = 640.0_f32.min(end - left + wide - 376.0);
            let asked = if to < 0.0 { most } else { 320.0 };
            assert!((side - asked).abs() < 1.0, "{width} {to}: {side}");
            assert!(now - left > 375.0, "{width} {to}: {now}");
            assert_eq!(rig.find("rail").rect, before, "{width} {to}");
            rig.runtime().pointer_up(x + to, y);
            answer(&mut rig);
            rig.wait(0.5);
        }
    }
}

#[test]
fn the_arrows_move_it_and_it_says_where_it_is() {
    let mut rig = open(WIDE, "bar queue");
    for _ in 0..120 {
        if rig.focus().as_deref() == Some(HANDLE) {
            break;
        }
        rig.key(Key::Tab);
    }
    let handle = rig.find(HANDLE);
    assert!(handle.focused, "Tab does not get to it");
    assert_eq!(handle.role, "separator");
    assert_eq!(
        handle.accessible_name.as_deref(),
        Some("Width of the queue")
    );
    // To the left is wider. A key that is held does not wait for the engine.
    rig.key(Key::Left);
    rig.key(Key::Left);
    assert_eq!(answer(&mut rig), [asks(376), asks(392)]);
    rig.key(Key::Right);
    rig.key(Key::Right);
    assert_eq!(answer(&mut rig), [asks(376), asks(0)]);
    rig.key(Key::End);
    assert_eq!(answer(&mut rig), [asks(320)]);
    rig.key(Key::Home);
    assert_eq!(answer(&mut rig), [asks(640)]);
}

#[test]
fn a_drag_that_is_broken_off_changes_nothing() {
    let mut rig = open(WIDE, "bar queue");
    let before = edges(&mut rig);
    let (x, y) = rig.place(HANDLE);
    rig.runtime().pointer_move(x, y);
    rig.runtime().pointer_down(x, y);
    rig.runtime().pointer_move(x - 80.0, y);
    rig.wait(FRAME);
    rig.runtime().cancel_pointer();
    rig.wait(1.0);
    let after = edges(&mut rig);
    assert!((after[1] - before[1]).abs() < 1.0, "{after:?}");
    assert_eq!(rig.asked(), []);
}

/// Where one pane is all there is room for, there is nothing to move.
#[test]
fn one_pane_has_no_handle() {
    let mut rig = Rig::new(State::Playing, Screen::new(720.0, 800.0));
    rig.ctrl(Key::Command('l'));
    rig.wait(1.0);
    assert!(rig.has("page queue 1") && !rig.has(HANDLE));
    let mut rig = Rig::new(State::Playing, WIDE);
    assert!(!rig.has(HANDLE));
}
