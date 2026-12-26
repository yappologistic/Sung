//! The slider under the hand and the keys.

use rune::{Drag, El, Key, Tx};
use sung_theme::Theme;
use sung_ui::{Slider, value_at};

use crate::rig::{Rig, State};

const WIDTH: f32 = 204.0;

fn slider(state: &State, t: &Theme) -> El {
    Slider::new(t, "level", "Level", WIDTH)
        .build(&state.place)
        .on_drag(|state: &mut State, drag: &mut Drag, _: &mut Tx| {
            state.place.set(value_at(drag, WIDTH));
        })
        .on_step(|state: &mut State, steps, _: &mut Tx| state.said.push(steps.to_string()))
}

#[test]
fn the_handle_is_where_the_hand_is() {
    let mut rig = Rig::new(slider);
    for (to, value) in [(0.25, 0.25), (0.5, 0.5), (1.0, 1.0), (0.0, 0.0)] {
        rig.drag("level", 0.4, to);
        let at = rig.state().place.value();
        assert!((at - value).abs() < 0.01, "{to} gave {at}");
    }
}

#[test]
fn beyond_the_ends_it_stays_at_the_end() {
    let mut rig = Rig::new(slider);
    rig.drag("level", 0.5, 3.0);
    assert!((rig.state().place.value() - 1.0).abs() < f32::EPSILON);
    rig.drag("level", 0.5, -2.0);
    assert!(rig.state().place.value().abs() < f32::EPSILON);
}

#[test]
fn arrows_step() {
    let mut rig = Rig::new(slider);
    rig.key(Key::Tab);
    rig.key(Key::Right);
    rig.key(Key::Left);
    assert_eq!(rig.said(), ["1", "-1"]);
}

fn unknown(state: &State, t: &Theme) -> El {
    Slider::new(t, "level", "Level", WIDTH)
        .known(false)
        .build(&state.place)
}

#[test]
fn without_a_value_it_is_disabled() {
    assert!(Rig::new(unknown).find("level").disabled);
}

#[test]
fn what_is_left_ends_round_with_a_dot_until_the_handle_is_there() {
    let mut rig = Rig::new(slider);
    for (to, dot) in [(0.0, true), (0.5, true), (0.9, true), (1.0, false)] {
        rig.drag("level", 0.4, to);
        rig.wait(0.1);
        let slider = rig.find("level").rect;
        let rest = rig.find("level/rest");
        let [x, y, w, h] = rest.rect;
        let end = slider[0] + slider[2];
        if !dot {
            assert!(w < 0.01, "{w} left at the end");
            continue;
        }
        assert!((x + w - end).abs() < 0.01, "at {to} it ends at {}", x + w);
        assert!((rest.radius - h * 0.5).abs() < 0.01, "square ends");
        // One gap after the handle.
        let handle = slider[0] + rig.state().place.value() * (WIDTH - 4.0) + 4.0;
        assert!((x - handle - 4.0).abs() < 0.01, "{x} after {handle}");
        let dot = rig.inside("level/rest").pop().unwrap();
        assert_eq!(dot.rect, [end - 4.0, y, 4.0, 4.0]);
        assert!(dot.fill.a > 0.99, "it is no more than the track");
    }
}

#[test]
fn a_held_handle_is_half_as_wide() {
    let mut rig = Rig::new(slider);
    rig.press("level");
    rig.wait(0.4);
    let handle = |rig: &Rig| {
        let all = rig.inside("level");
        let upright = |el: &&rune::ElementInfo| (20.0..40.0).contains(&el.rect[3]);
        all.iter().rfind(upright).unwrap().rect[2]
    };
    assert!((handle(&rig) - 2.0).abs() < 0.1, "{}", handle(&rig));
}

fn centred(state: &State, t: &Theme) -> El {
    Slider::new(t, "level", "Level", WIDTH)
        .centred()
        .build(&state.place)
        .on_drag(|state: &mut State, drag: &mut Drag, _: &mut Tx| {
            state.place.set(value_at(drag, WIDTH));
        })
}

#[test]
fn a_centred_track_is_filled_from_the_middle_to_the_handle() {
    let mut rig = Rig::new(centred);
    for (to, share) in [
        (0.5, 0.0),
        (0.75, 0.25),
        (1.0, 0.5),
        (0.25, 0.25),
        (0.0, 0.5),
    ] {
        rig.drag("level", 0.4, to);
        rig.wait(0.1);
        let [left, _, width, _] = rig.find("level").rect;
        let [x, _, w, _] = rig.find("level/lit").rect;
        // A gap at each end of it, and half the handle.
        let whole = (share * width - 8.0_f32).max(0.0);
        assert!(
            (w - whole).abs() < 2.5,
            "at {to} it is {w} wide, not {whole}"
        );
        if share > 0.0 {
            let middle = left + width * 0.5;
            let on = if to > 0.5 { x - middle } else { middle - x - w };
            assert!(
                (0.0..4.0).contains(&on),
                "at {to} it begins {on} from the middle"
            );
        }
    }
}
