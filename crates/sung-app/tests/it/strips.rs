//! Shelves that are pulled with the mouse, and covers that grow under the pointer.

use sung_model::Command;
use sung_testkit::State;

use crate::rig::{Rig, Screen};

const STRIP: &str = "home New in your library strip";

/// The covers of the shelf, from the left, with where each stands. Some are beyond its ends.
fn covers(rig: &mut Rig) -> Vec<(String, [f32; 4])> {
    let mut all = rig.elements();
    all.retain(|el| el.path.contains(&format!("{STRIP}/")) && el.role == "listitem");
    all.sort_by(|a, b| a.rect[0].total_cmp(&b.rect[0]));
    let named = all.into_iter().filter_map(|el| Some((el.key?, el.rect)));
    named.collect()
}

fn home() -> Rig {
    let mut rig = Rig::new(State::Playing, Screen::new(1200.0, 1600.0));
    rig.wait(1.0);
    rig.engine.forget();
    rig
}

/// Presses on the second cover, goes that far in steps of a frame, and lets go.
fn pull(rig: &mut Rig, dx: f32, dy: f32, steps: u16) -> f32 {
    let mut seen = covers(rig);
    seen.retain(|(_, rect)| rect[0] > 80.0);
    let (key, [left, top, wide, high]) = seen.swap_remove(1);
    let (x, y) = (left + wide * 0.5, top + high * 0.3);
    rig.runtime().pointer_move(x, y);
    rig.wait(0.1);
    rig.runtime().pointer_down(x, y);
    for step in 1..=steps {
        let part = f32::from(step) / f32::from(steps);
        rig.runtime().pointer_move(x + dx * part, y + dy * part);
        rig.wait(0.016);
    }
    let held = rig.find(&key).rect[0] - left;
    rig.runtime().pointer_up(x + dx, y + dy);
    held
}

#[test]
fn a_shelf_goes_with_the_mouse_and_on_when_it_is_let_go() {
    let mut rig = home();
    let first = covers(&mut rig)[0].clone();
    let held = pull(&mut rig, -200.0, 0.0, 12);
    assert!(
        (-201.0..-190.0).contains(&held),
        "it is under the pointer: {held}"
    );
    rig.wait(1.5);
    // Nothing was opened where the pull ended.
    assert!(
        !rig.engine
            .asked()
            .iter()
            .any(|asked| matches!(asked, Command::Open(_)))
    );
    assert!(rig.has(STRIP));
    let gone = covers(&mut rig)
        .iter()
        .find(|(key, _)| *key == first.0)
        .map_or(f32::MIN, |(_, rect)| rect[0]);
    assert!(gone < first.1[0] - 230.0, "it runs on: {gone}");
    // Pulled far back it stands at its beginning again.
    for _ in 0..3 {
        pull(&mut rig, 300.0, 0.0, 6);
        rig.wait(2.5);
    }
    let back = covers(&mut rig).swap_remove(0);
    assert_eq!(back.0, first.0);
    assert!((back.1[0] - first.1[0]).abs() < 0.5, "{back:?} {first:?}");
    // Up and down nothing moves: that is for the wheel, and for a finger.
    let top = covers(&mut rig)[0].1[1];
    pull(&mut rig, 0.0, -120.0, 8);
    rig.wait(0.6);
    assert!((covers(&mut rig)[0].1[1] - top).abs() < 0.5);
}

#[test]
fn a_press_that_hardly_moves_opens_the_cover() {
    let mut rig = home();
    pull(&mut rig, -2.0, 1.0, 2);
    rig.wait(1.0);
    assert!(!rig.has(STRIP), "its page is open");
}

/// How large the pictures on a card are drawn, beside their own size.
fn grown(rig: &mut Rig, key: &str) -> f32 {
    let mut all = rig.elements();
    all.retain(|el| el.path.contains(&format!("{key}/")));
    all.iter().map(|el| el.scale).fold(1.0, |a: f32, b| {
        if (b - 1.0).abs() > (a - 1.0).abs() {
            b
        } else {
            a
        }
    })
}

#[test]
fn a_cover_grows_under_the_pointer_only_where_that_is_wished() {
    for (lift, less, most) in [(true, false, 1.03), (false, false, 1.0), (true, true, 1.0)] {
        let mut rig = home();
        rig.engine.change(|now| {
            let settings = std::sync::Arc::make_mut(&mut now.settings);
            settings.finds.lift = lift;
            settings.reduce_motion = less;
        });
        rig.wait(0.5);
        let (key, rect) = covers(&mut rig).swap_remove(1);
        let (x, y) = (rect[0] + 40.0, rect[1] + 40.0);
        assert!((grown(&mut rig, &key) - 1.0).abs() < 0.001);
        rig.runtime().pointer_move(x, y);
        rig.wait(1.0);
        let now = grown(&mut rig, &key);
        assert!((now - most).abs() < 0.002, "{lift} {less}: {now}");
        // The space it has is the same, so nothing around it moves.
        assert_eq!(rig.find(&key).rect, rect);
        rig.runtime().pointer_down(x, y);
        rig.wait(1.0);
        let pressed = grown(&mut rig, &key);
        assert_eq!(pressed < 0.99, most > 1.0, "{lift} {less}: {pressed}");
        rig.runtime().pointer_move(1198.0, 2.0);
        rig.runtime().pointer_up(1198.0, 2.0);
        rig.wait(1.0);
        assert!((grown(&mut rig, &key) - 1.0).abs() < 0.001);
    }
}

/// Glass has its own place on the screen, and would come apart from what is written on it.
#[test]
fn the_button_on_a_cover_does_not_grow_with_it() {
    let mut rig = home();
    rig.engine.change(|now| {
        std::sync::Arc::make_mut(&mut now.settings).finds.lift = true;
    });
    rig.wait(0.5);
    let (key, [left, top, ..]) = covers(&mut rig).swap_remove(1);
    rig.runtime().pointer_move(left + 40.0, top + 40.0);
    rig.wait(1.0);
    assert!(grown(&mut rig, &key) > 1.02);
    let button = rig.find(&format!("{key} play")).path;
    let mut around = rig.elements();
    around.retain(|el| button.starts_with(&*el.path));
    assert!(around.len() > 3);
    assert!(around.iter().all(|el| (el.scale - 1.0).abs() < 0.001));
}
