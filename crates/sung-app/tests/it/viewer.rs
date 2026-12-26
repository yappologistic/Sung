//! A cover by itself: how it opens, zooms, moves and goes.

use rune::{Key, WheelEvent};

use crate::rig::{FRAME, NARROW, Rig, WIDE};
use sung_testkit::State;

/// Where the picture is: left, top, width, height.
fn picture(rig: &mut Rig) -> [f32; 4] {
    rig.find("view picture").rect
}

fn middle([x, y, w, h]: [f32; 4]) -> [f32; 2] {
    [x + w * 0.5, y + h * 0.5]
}

/// Turns the wheel over a point, six notches towards the picture.
fn closer(rig: &mut Rig, (x, y): (f32, f32)) {
    let runtime = rig.runtime();
    runtime.pointer_move(x, y);
    for _ in 0..6 {
        let mut event = WheelEvent::default();
        (event.x, event.y) = (x, y);
        (event.ticks, event.dy) = (Some(1.0), 120.0);
        runtime.wheel_event(event);
    }
    rig.wait(1.0);
}

fn drag(rig: &mut Rig, from: (f32, f32), to: (f32, f32)) {
    let runtime = rig.runtime();
    runtime.pointer_move(from.0, from.1);
    runtime.pointer_down(from.0, from.1);
    runtime.pointer_move(f32::midpoint(from.0, to.0), f32::midpoint(from.1, to.1));
    runtime.pointer_move(to.0, to.1);
    runtime.pointer_up(to.0, to.1);
    rig.wait(1.0);
}

/// Clicks a point so many times in a row.
fn clicks(rig: &mut Rig, (x, y): (f32, f32), times: usize) {
    for _ in 0..times {
        let runtime = rig.runtime();
        runtime.pointer_move(x, y);
        runtime.pointer_down(x, y);
        runtime.pointer_up(x, y);
        rig.wait(0.05);
    }
    rig.wait(1.0);
}

#[test]
fn a_cover_is_seen_whole_and_closes_where_it_was_opened() {
    for screen in [WIDE, NARROW] {
        let mut rig = Rig::named("cover", screen);
        let [x, y, w, h] = picture(&mut rig);
        assert!((w - h).abs() < 0.5, "{w} {h}");
        assert!(x >= 0.0 && y >= 0.0, "{x} {y}");
        assert!(x + w <= screen.size.0 && y + h <= screen.size.1);
        assert!(w > 0.8 * screen.size.0.min(screen.size.1), "{w}");
        rig.key(Key::Escape);
        rig.wait(1.0);
        assert!(!rig.has("view picture"));
        assert!(rig.has("player"));
    }
}

/// It comes out of the cover that was looked at and goes back into it, and is never a picture that
/// the page is seen through.
#[test]
fn it_comes_out_of_the_cover_that_is_there() {
    for (full, small) in [(false, "bar cover"), (true, "page cover")] {
        for screen in [WIDE, NARROW] {
            let mut rig = Rig::new(State::Playing, screen);
            rig.wait(0.5);
            if full {
                rig.key(Key::Function(11));
                rig.wait(1.0);
            }
            let from = rig.find(small).rect;
            let [x, y] = middle(from);
            let runtime = rig.runtime();
            runtime.secondary_down(x, y);
            runtime.secondary_up(x, y);
            rig.wait(0.5);
            if !rig.has("menu view") {
                // The page has its menu elsewhere.
                rig.click("playing more");
                rig.wait(0.5);
            }
            let (x, y) = rig.place("menu play next");
            rig.runtime().wheel(x, y, -900.0);
            rig.wait(0.5);
            rig.click("menu view");
            rig.wait(0.5);
            rig.click("menu cover");
            rig.wait(FRAME);
            let near = |rig: &mut Rig| {
                let now = rig.find("view picture");
                // Neither of its two layers goes its own way.
                for layer in ["view small", "view large"] {
                    assert_eq!(rig.find(layer).rect, now.rect, "{small}: {layer}");
                }
                let ([x, y], [left, top]) = (middle(now.rect), middle(from));
                ((x - left).hypot(y - top), now.rect[2], now.opacity)
            };
            // Two frames after the press, a second, and most of the way back.
            let (apart, first, opacity) = near(&mut rig);
            // Glass that is faded has nothing behind it and is grey.
            assert!(rig.find("close view").opacity > 0.99, "{small}");
            rig.wait(1.0);
            let (far, whole, _) = near(&mut rig);
            // On a narrow page the cover is a little larger than it is by itself.
            let close = |size: f32, share: f32| {
                (size - from[2]).abs() < share * (whole - from[2]).abs() + 1.0
            };
            assert!(opacity > 0.99, "{small}: {opacity}");
            assert!(close(first, 0.1), "{small}: {first} of {whole}");
            assert!(apart < 0.1 * far + 1.0, "{small}: {apart} of {far}");
            rig.key(Key::Escape);
            rig.wait(0.15);
            let (apart, last, opacity) = near(&mut rig);
            // The page has glass of its own there.
            assert!(!rig.has("close view"), "{small}");
            assert!(opacity > 0.99, "{small}: {opacity}");
            assert!(close(last, 0.2), "{small}: {last} of {whole}");
            assert!(apart < 0.2 * far + 1.0, "{small}: {apart} of {far}");
            // It is gone when it is there, and never smaller than what it goes back to.
            for _ in 0..8 {
                if rig.has("view picture") {
                    let (_, last, _) = near(&mut rig);
                    assert!(last > 0.9 * from[2], "{small}: {last} of {}", from[2]);
                }
                rig.wait(FRAME);
            }
            // Not even on their way out.
            let left = rig.runtime().elements().into_iter();
            let left: Vec<_> = left.filter_map(|el| el.key).collect();
            assert!(!left.iter().any(|key| key.contains("view")), "{left:?}");
            assert_eq!(rig.find(small).rect, from);
        }
    }
}

#[test]
fn it_grows_by_the_buttons_and_by_the_keys() {
    let mut rig = Rig::named("cover", WIDE);
    let whole = picture(&mut rig);
    rig.click("view in");
    rig.wait(1.0);
    let near = picture(&mut rig);
    assert!((near[2] / whole[2] - 1.25).abs() < 0.01, "{near:?}");
    rig.typed("+");
    rig.wait(1.0);
    assert!(picture(&mut rig)[2] > 1.2 * near[2]);
    rig.typed("-");
    rig.wait(1.0);
    assert!((picture(&mut rig)[2] - near[2]).abs() < 0.5);
    rig.typed("0");
    rig.wait(1.0);
    assert_eq!(picture(&mut rig), whole);
    // The keys of the player do not reach through it.
    rig.typed(" ");
    assert_eq!(rig.asked(), []);
}

#[test]
fn the_wheel_goes_closer_to_what_is_under_the_pointer() {
    let mut rig = Rig::named("cover", WIDE);
    let whole = picture(&mut rig);
    let (x, y) = (whole[0] + 0.3 * whole[2], whole[1] + 0.6 * whole[3]);
    closer(&mut rig, (x, y));
    let near = picture(&mut rig);
    assert!(
        (near[2] / whole[2] - 1.2_f32.powi(6)).abs() < 0.01,
        "{near:?}"
    );
    let share = [(x - near[0]) / near[2], (y - near[1]) / near[3]];
    // Sideways it stays in the middle for as long as it is narrower than the window.
    assert!((share[1] - 0.6).abs() < 0.01, "{share:?}");
}

#[test]
fn it_moves_with_the_pointer_and_never_out_of_the_window() {
    let mut rig = Rig::named("cover", WIDE);
    let (x, y) = (WIDE.size.0 * 0.5, WIDE.size.1 * 0.5);
    clicks(&mut rig, (x, y), 2);
    let near = picture(&mut rig);
    drag(&mut rig, (x, y), (x + 40.0, y - 30.0));
    let moved = picture(&mut rig);
    let by = [
        middle(moved)[0] - middle(near)[0],
        middle(moved)[1] - middle(near)[1],
    ];
    assert!(
        (by[0] - 40.0).abs() < 1.0 && (by[1] + 30.0).abs() < 1.0,
        "{by:?}"
    );
    drag(&mut rig, (x, y), (x + 4000.0, y + 4000.0));
    let [left, top, ..] = picture(&mut rig);
    assert!(left <= 0.5 && top <= 0.5, "{left} {top}");
    // Two clicks go back to all of it.
    clicks(&mut rig, (x, y), 2);
    assert!((picture(&mut rig)[2] - near[2] / 2.5).abs() < 0.5);
}

#[test]
fn a_press_beside_it_closes_it() {
    let mut rig = Rig::named("cover", WIDE);
    let place = picture(&mut rig);
    clicks(&mut rig, (place[0] * 0.5, WIDE.size.1 * 0.5), 1);
    assert!(!rig.has("view picture"));
}
