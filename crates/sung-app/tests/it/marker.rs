//! The pill that marks where one is in the navigation.

use sung_testkit::State;

use crate::rig::{FRAME, NARROW, Rig, Screen, WIDE};

/// Whether the pill lies around the glyph of an item: across, its middle is the item's.
fn marks(rig: &mut Rig, marker: &str, item: &str) -> Result<(), String> {
    let [x, y, w, h] = rig.find(marker).rect;
    let [left, top, wide, high] = rig.find(item).rect;
    let inside = x >= left - 0.5
        && y >= top - 0.5
        && x + w <= left + wide + 0.5
        && y + h <= top + high + 0.5;
    let middle = (x + w * 0.5 - left - wide * 0.5).abs() < 0.5;
    if inside && middle {
        return Ok(());
    }
    Err(format!(
        "{item} is at {:?}, the pill at {:?}",
        [left, top, wide, high],
        [x, y, w, h]
    ))
}

#[test]
fn the_pill_lies_under_the_chosen_item_wherever_that_is() {
    for screen in [WIDE, Screen::new(1800.0, 1000.0)] {
        for open in [false, true] {
            let mut rig = Rig::new(State::Playing, screen);
            if open {
                rig.click("rail menu");
                rig.wait(1.0);
            }
            for item in ["rail Library", "rail Settings", "rail Search", "rail Home"] {
                rig.click(item);
                rig.wait(1.0);
                marks(&mut rig, "rail marker", item).unwrap();
            }
        }
    }
    let mut rig = Rig::new(State::Playing, NARROW);
    for item in ["nav Library", "nav Search", "nav Home"] {
        rig.click(item);
        rig.wait(1.0);
        marks(&mut rig, "nav marker", item).unwrap();
    }
}

#[test]
fn the_pill_glides_and_turns_round_where_it_is() {
    for (screen, marker, there, back, axis) in [
        (WIDE, "rail marker", "rail Library", "rail Home", 1),
        (NARROW, "nav marker", "nav Library", "nav Home", 0),
    ] {
        let mut rig = Rig::new(State::Playing, screen);
        let from = rig.find(marker).rect[axis];
        let to = rig.find(there).rect[axis];
        rig.click(there);
        let mut at = from;
        for _ in 0..4 {
            rig.wait(FRAME);
            let now = rig.find(marker).rect[axis];
            assert!(
                now >= at && now < to,
                "{now} after {at}, on the way to {to}"
            );
            at = now;
        }
        assert!(at > from + 10.0, "{marker} is still at {at}");
        // Turned round, it goes on from where it is seen.
        rig.click(back);
        let mut largest = 0.0_f32;
        for _ in 0..40 {
            rig.wait(FRAME);
            let now = rig.find(marker).rect[axis];
            largest = largest.max((now - at).abs());
            at = now;
        }
        assert!(largest < (to - from) * 0.25, "a step of {largest}");
        assert!((at - from).abs() < 0.5, "it ends at {at} and not at {from}");
    }
}
