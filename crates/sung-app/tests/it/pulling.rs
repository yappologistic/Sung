//! The now playing page is pulled down with the pointer.

use rune::Key;
use sung_testkit::State;

use crate::rig::{FRAME, NARROW, Rig, Screen, WIDE};

/// The page's upper edge, and whether the page is on its way out.
fn page(rig: &mut Rig) -> Option<(f32, bool)> {
    let all = rig.runtime().elements();
    let page = all
        .iter()
        .find(|el| el.key.as_deref() == Some("now playing"));
    page.map(|el| (el.rect[1], el.exiting))
}

/// Opens the page and takes hold of it, where nothing else wants the press.
fn take(screen: Screen) -> (Rig, [f32; 2]) {
    let mut rig = Rig::new(State::Playing, screen);
    rig.click("player song");
    rig.wait(1.0);
    let [x, y, w, _] = rig.find("page cover").rect;
    let at = [x + w * 0.5, y + 20.0];
    rig.runtime().pointer_move(at[0], at[1]);
    rig.runtime().pointer_down(at[0], at[1]);
    rig.wait(FRAME);
    (rig, at)
}

/// Moves it by so much in each of so many frames.
fn pull(rig: &mut Rig, at: &mut [f32; 2], by: f32, frames: usize) {
    for _ in 0..frames {
        at[1] += by;
        rig.runtime().pointer_move(at[0], at[1]);
        rig.wait(FRAME);
    }
}

fn let_go(rig: &mut Rig, at: [f32; 2]) {
    rig.runtime().pointer_up(at[0], at[1]);
}

/// Where it is in each of so many frames after now, until it is gone.
fn way(rig: &mut Rig, frames: usize) -> Vec<f32> {
    let mut way = Vec::new();
    for _ in 0..frames {
        rig.wait(FRAME);
        let Some((top, _)) = page(rig) else { break };
        way.push(top);
    }
    way
}

#[test]
fn it_goes_on_as_fast_as_the_pointer_was_and_closes() {
    for screen in [WIDE, NARROW] {
        let (mut rig, mut at) = take(screen);
        pull(&mut rig, &mut at, 45.0, 6);
        let held = page(&mut rig).unwrap().0;
        assert!(
            (held - 270.0).abs() < 46.0,
            "{held} is not under the pointer"
        );
        let_go(&mut rig, at);
        let way = way(&mut rig, 40);
        let first = way[0] - held;
        assert!(
            (60.0..100.0).contains(&first),
            "it went 45 in a frame and now {first}"
        );
        assert!(way.windows(2).all(|two| two[1] > two[0]), "{way:?}");
        assert!(page(&mut rig).is_none(), "it is closed");
        rig.find("bar cover");
    }
}

/// Held still, thrown up, and given up with Escape: it goes back where it was and stays open.
#[test]
fn it_goes_back_unless_it_was_going_down() {
    for how in ["slowly", "up", "escape"] {
        let (mut rig, mut at) = take(WIDE);
        // Escape helps also where it would close if it were let go.
        pull(
            &mut rig,
            &mut at,
            15.0,
            if how == "escape" { 32 } else { 20 },
        );
        match how {
            "slowly" => rig.wait(0.3),
            "up" => pull(&mut rig, &mut at, -15.0, 6),
            _ => rig.key(Key::Escape),
        }
        let held = page(&mut rig).unwrap().0;
        let_go(&mut rig, at);
        for _ in 0..60 {
            let before = page(&mut rig).unwrap();
            assert!(!before.1, "{how}: it closes");
            rig.wait(FRAME);
            let step = (page(&mut rig).unwrap().0 - before.0).abs();
            assert!(step < 90.0, "{how}: from {held} it jumps by {step}");
            let [x, ..] = rig.find("now playing").rect;
            assert!(x.abs() < 0.01, "{how}: it goes sideways, {x}");
        }
        let rest = page(&mut rig).unwrap().0;
        assert!(rest.abs() < 0.5, "{how}: it rests at {rest}");
    }
}

/// Let go far down after a rest, it falls from rest.
#[test]
fn a_rest_takes_its_speed_away() {
    let (mut rig, mut at) = take(WIDE);
    pull(&mut rig, &mut at, 45.0, 11);
    rig.wait(0.4);
    let held = page(&mut rig).unwrap().0;
    let_go(&mut rig, at);
    let way = way(&mut rig, 40);
    assert!(way[0] - held < 45.0, "{held}, then {way:?}");
    assert!(page(&mut rig).is_none());
}

/// The way back begins as fast as the pointer went up.
#[test]
fn a_throw_upwards_is_not_held_up() {
    let mut steps = Vec::new();
    for throw in [false, true] {
        let (mut rig, mut at) = take(WIDE);
        pull(&mut rig, &mut at, 30.0, 11);
        pull(&mut rig, &mut at, -20.0, 5);
        if !throw {
            rig.wait(0.3);
        }
        let held = page(&mut rig).unwrap().0;
        let_go(&mut rig, at);
        steps.push(held - way(&mut rig, 1)[0]);
    }
    let gained = steps[1] - steps[0];
    assert!((10.0..25.0).contains(&gained), "{steps:?} for 20 a frame");
}

#[test]
fn a_short_quick_pull_is_enough() {
    let (mut rig, mut at) = take(WIDE);
    pull(&mut rig, &mut at, 30.0, 4);
    let_go(&mut rig, at);
    way(&mut rig, 40);
    assert!(page(&mut rig).is_none());
}

/// A page on its way back is taken hold of where it is seen.
#[test]
fn it_can_be_caught() {
    let (mut rig, mut at) = take(WIDE);
    pull(&mut rig, &mut at, 15.0, 20);
    rig.wait(0.3);
    let_go(&mut rig, at);
    rig.wait(0.1);
    let seen = page(&mut rig).unwrap().0;
    assert!((40.0..290.0).contains(&seen), "{seen}");
    rig.runtime().pointer_down(at[0], at[1]);
    pull(&mut rig, &mut at, 3.0, 4);
    let caught = page(&mut rig).unwrap().0;
    pull(&mut rig, &mut at, 3.0, 10);
    let held = page(&mut rig).unwrap().0;
    assert!((held - caught - 30.0).abs() < 1.0, "{caught}, then {held}");
    assert!((caught - seen).abs() < 60.0, "{seen}, then {caught}");
    let_go(&mut rig, at);
}

#[test]
fn a_press_and_a_slider_leave_it_where_it_is() {
    let (mut rig, at) = take(WIDE);
    let_go(&mut rig, at);
    for name in ["page seek", "page play"] {
        let [x, y, w, h] = rig.find(name).rect;
        let mut at = [x + w * 0.5, y + h * 0.5];
        rig.runtime().pointer_move(at[0], at[1]);
        rig.runtime().pointer_down(at[0], at[1]);
        pull(&mut rig, &mut at, 12.0, 6);
        assert_eq!(page(&mut rig), Some((0.0, false)), "{name}");
        let_go(&mut rig, at);
        rig.wait(0.2);
    }
}

/// Once more after it was closed this way: it opens to its place.
#[test]
fn it_opens_again_to_its_place() {
    let (mut rig, mut at) = take(WIDE);
    pull(&mut rig, &mut at, 30.0, 10);
    let_go(&mut rig, at);
    rig.wait(1.0);
    rig.click("player song");
    rig.wait(1.0);
    assert_eq!(page(&mut rig), Some((0.0, false)));
}

/// Who goes across the page does not mean to close it, however far down that ends.
#[test]
fn a_move_to_the_side_does_not_pull_it() {
    let (mut rig, at) = take(WIDE);
    for step in 1..=20_u8 {
        let by = f32::from(step);
        rig.runtime()
            .pointer_move(at[0] + 12.0 * by, at[1] + 6.0 * by);
        rig.wait(FRAME);
        assert_eq!(page(&mut rig), Some((0.0, false)), "{step}");
    }
    let_go(&mut rig, [at[0] + 240.0, at[1] + 120.0]);
    rig.wait(0.5);
    assert_eq!(page(&mut rig), Some((0.0, false)));
}
