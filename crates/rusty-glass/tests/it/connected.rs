//! Buttons that together have the shape of one: their outlines, what a press does to them, and a
//! choice of one. All without a graphics card.

use rune::a11y::{Role, Toggled};
use rune::{Color, Cx, Direction, El, Key};
use rusty_glass::components::{Button, ButtonGroup, IconButton, Size};
use rusty_glass::{Env, Stage};

use crate::audit::{SIGN, focused, rect, scheme};
use crate::history::{Bare, FRAME, below};
use crate::rig::{self, Dice, Rig, grey};

const WINDOW: (f32, f32) = (820.0, 200.0);
const NAMES: [&str; 4] = ["one", "two", "three", "four"];
/// Each size with its height, and the corners between two buttons at rest and under a press, from
/// `_md-comp-button-group-connected-xsmall.scss` and its four siblings.
const SIZES: [(Size, f32, [f32; 2]); 5] = [
    (Size::ExtraSmall, 32.0, [8.0, 4.0]),
    (Size::Small, 40.0, [8.0, 4.0]),
    (Size::Medium, 56.0, [8.0, 4.0]),
    (Size::Large, 96.0, [16.0, 12.0]),
    (Size::ExtraLarge, 136.0, [20.0, 16.0]),
];

#[expect(
    clippy::struct_excessive_bools,
    reason = "independent wishes, as in the crate"
)]
#[derive(Clone, Copy, Debug, Default)]
struct Tool {
    words: bool,
    on: bool,
    away: bool,
    disabled: bool,
}

#[derive(Default)]
struct State {
    stage: Stage,
    size: Size,
    tools: Vec<Tool>,
    choice: bool,
    backward: bool,
    calm: bool,
    pressed: Vec<usize>,
}

/// Solid light glass on a black page, where every pixel is one or the other.
fn view(state: &State, _: &mut Cx<State>) -> El {
    state.stage.set_env(Env {
        strength: 0.0,
        reduced_motion: state.calm,
        ..Env::default()
    });
    let scheme = scheme(false);
    let mut group = state.stage.group("all");
    let mut all = ButtonGroup::new("Tools").size(state.size).connected();
    if state.choice {
        all = all.choice();
    }
    for (at, tool) in state.tools.iter().enumerate() {
        let name = NAMES[at];
        let press = move |state: &mut State| {
            state.pressed.push(at);
            if state.choice {
                for (index, tool) in state.tools.iter_mut().enumerate() {
                    tool.on = index == at;
                }
            }
        };
        all = if tool.words {
            all.button(
                Button::new(&scheme, name, name)
                    .checked(tool.on)
                    .shown(!tool.away)
                    .disabled(tool.disabled)
                    .on_press(press),
            )
        } else {
            all.item(
                IconButton::new(&scheme, name, &SIGN, name)
                    .checked(tool.on)
                    .shown(!tool.away)
                    .disabled(tool.disabled)
                    .on_press(press),
            )
        };
    }
    let direction = if state.backward {
        Direction::Rtl
    } else {
        Direction::Ltr
    };
    let all = all.el(&mut group);
    let all = group.el(rune::row().child(all));
    rune::el()
        .w_full()
        .h_full()
        .fill(Color::BLACK)
        .dir(direction)
        .child(rune::row().absolute(20.0, 30.0).child(all))
}

fn window(state: State) -> Bare<State> {
    let mut rig = Bare::sized(WINDOW, state, view, |state| &state.stage);
    rig.rest();
    rig
}

fn tools<const N: usize>(tools: [Tool; N]) -> Vec<Tool> {
    tools.to_vec()
}

/// How bright a pixel of a picture of the window is.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a point in a small window"
)]
fn light(picture: &[u8], x: f32, y: f32) -> u8 {
    picture[(y as usize * WINDOW.0 as usize + x as usize) * 4 + 1]
}

/// The radius of each corner of what is drawn in `area`: from how much of a square around the
/// corner is not glass.
#[expect(clippy::cast_precision_loss, reason = "a few thousand pixels")]
fn corners(picture: &[u8], [x, y, w, h]: [f32; 4]) -> [f32; 4] {
    let glass = light(picture, x + w * 0.5, y + 4.0) / 2;
    let side = h * 0.5;
    let steps =
        || std::iter::successors(Some(0.5), |at| Some(at + 1.0)).take_while(|at| *at < side);
    [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]].map(|[right, down]| {
        let from = |at: f32, far: f32, start: f32, length: f32| {
            start + (length - at) * far + at * (1.0 - far)
        };
        // Line by line from the side on: the symbol in the middle is as dark as the page.
        let empty: usize = steps()
            .map(|along| {
                let seen = |across: &f32| {
                    let (x, y) = (from(*across, right, x, w), from(along, down, y, h));
                    light(picture, x, y) < glass
                };
                steps().take_while(seen).count()
            })
            .sum();
        (empty as f32 / (1.0 - std::f32::consts::FRAC_PI_4)).sqrt()
    })
}

/// Any group, held anywhere, has the outline that Compose gives it: round at its ends and where a
/// neighbour is away, small corners between two, tighter ones under a press and round ones on what is on.
/// Nothing grows, and nothing moves.
#[test]
fn every_connected_group_has_the_shape_of_one_button() {
    let mut dice = Dice::new(11);
    for case in 0..60 {
        let (size, height, [rest, tight]) = SIZES[case % 5];
        let maybe = |dice: &mut Dice, share: f32| dice.next() < share;
        let count = 2 + below(&mut dice, 3);
        let all: Vec<Tool> = (0..count)
            .map(|_| Tool {
                words: maybe(&mut dice, 0.3),
                on: maybe(&mut dice, 0.4),
                away: maybe(&mut dice, 0.15),
                disabled: maybe(&mut dice, 0.1),
            })
            .collect();
        let backward = maybe(&mut dice, 0.5);
        let held = maybe(&mut dice, 0.7).then(|| below(&mut dice, count));
        let mut rig = window(State {
            size,
            tools: all.clone(),
            backward,
            ..State::default()
        });
        let there = |at: usize| all.get(at).is_some_and(|tool| !tool.away);
        let places: Vec<_> = (0..count)
            .map(|at| there(at).then(|| rect(&rig, "button", NAMES[at])))
            .collect();
        if let Some([x, y, w, h]) = held.and_then(|at| places[at]) {
            rig.runtime.pointer_move(x + w * 0.5, y + h * 0.5);
            rig.runtime.pointer_down(x + w * 0.5, y + h * 0.5);
            // It leans after a finger that moves on it, and not here.
            rig.frame(FRAME);
            rig.runtime.pointer_move(x + w * 0.5 + 15.0, y + h * 0.5);
            rig.rest();
        }
        let picture = rig.paint(0.0, true);
        for (at, place) in places.iter().enumerate() {
            let Some(place) = *place else { continue };
            let what = format!("{case}: {at} of {all:?} in {size:?}, {held:?}, {backward}");
            let [x, y, w, h] = place;
            assert!((h - height).abs() < 0.01 && w >= 48.0, "{w} x {h}, {what}");
            // It ends where it is laid out, and the page is seen beside it.
            for past in [
                [x - 1.5, y + h * 0.5],
                [x + w + 1.5, y + h * 0.5],
                [x + w * 0.5, y - 1.5],
            ] {
                assert!(light(&picture, past[0], past[1]) < 20, "{past:?}, {what}");
            }
            let tool = all[at];
            let before = at.checked_sub(1).is_some_and(there);
            let inner = if held == Some(at) && !tool.disabled {
                tight
            } else if tool.on {
                height * 0.5
            } else {
                rest
            };
            let mut sides =
                [before, there(at + 1)].map(|there| if there { inner } else { height * 0.5 });
            if backward {
                sides.reverse();
            }
            let [left, right] = sides;
            let found = corners(&picture, place);
            for (found, wanted) in found.iter().zip([left, right, right, left]) {
                assert!(
                    (found - wanted).abs() < 1.6,
                    "{found:.1} for {wanted}, {what}"
                );
            }
        }
    }
}

/// From a finger that comes down on one, drags on it and leaves it to the last frame of the choice
/// it made, there is page between any two.
#[test]
fn connected_buttons_never_touch() {
    for ((size, height, _), calm) in [(SIZES[1], false), (SIZES[4], false), (SIZES[1], true)] {
        let plain = Tool::default();
        let first = Tool { on: true, ..plain };
        let mut rig = window(State {
            size,
            tools: tools([first, plain, plain]),
            choice: true,
            calm,
            ..State::default()
        });
        let places = [0, 1, 2].map(|at| rect(&rig, "radio", NAMES[at]));
        let gaps = [0, 1].map(|at| places[at][0] + places[at][2]);
        assert!((places[1][0] - gaps[0] - 3.0).abs() < 0.01, "{places:?}");
        let [x, y, w, h] = places[1];
        let (across, down) = (x + w * 0.5, y + h * 0.5);
        rig.runtime.pointer_move(across, down);
        rig.runtime.pointer_down(across, down);
        for frame in 0..24 {
            match frame {
                4 => rig.runtime.pointer_move(x + w - 1.0, down),
                8 => rig.runtime.pointer_move(x + 1.0, down),
                12 => rig.runtime.pointer_up(x + 1.0, down),
                _ => {}
            }
            rig.runtime.frame(2.0 * FRAME);
            let picture = rig.paint(2.0 * FRAME, true);
            for gap in gaps {
                for share in [0.1, 0.5, 0.9] {
                    let seen = light(&picture, gap + 1.5, y + height * share);
                    assert!(seen < 20, "{seen} in frame {frame}, {size:?}, calm: {calm}");
                }
            }
        }
        assert_eq!(rig.runtime.state.pressed, [1]);
    }
}

/// What is on becomes round, and comes past other shapes on the way. Not for someone who asked for
/// less motion.
#[test]
fn corners_travel_to_the_shape_of_what_is_on() {
    for calm in [false, true] {
        let mut rig = window(State {
            size: Size::Large,
            tools: tools([Tool::default(); 3]),
            calm,
            ..State::default()
        });
        let place = rect(&rig, "button", "two");
        rig.runtime.update(|state, _| state.tools[1].on = true);
        let mut between = 0;
        for _ in 0..15 {
            rig.runtime.frame(FRAME);
            let [radius, ..] = corners(&rig.paint(FRAME, true), place);
            between += usize::from((20.0..44.0).contains(&radius));
        }
        assert_eq!(between > 2, !calm, "{between} frames on the way");
    }
}

/// One alone is an ordinary button, which grows, and none at all is nothing.
#[test]
fn one_connected_button_is_a_button() {
    let mut rig = window(State {
        tools: tools([Tool::default()]),
        ..State::default()
    });
    let place @ [x, y, w, h] = rect(&rig, "button", "one");
    assert!((w - 40.0).abs() < 0.01, "{w}");
    for radius in corners(&rig.paint(0.0, true), place) {
        assert!((radius - 20.0).abs() < 1.6, "{radius}");
    }
    rig.runtime.pointer_move(x + w * 0.5, y + h * 0.5);
    rig.runtime.pointer_down(x + w * 0.5, y + h * 0.5);
    rig.rest();
    assert!(light(&rig.paint(0.0, true), x - 1.5, y + h * 0.5) > 60);
    rig.runtime.update(|state, _| state.tools.clear());
    rig.rest();
    assert!(rig.runtime.find_by_role("button", "one").is_err());
}

/// What is seen of the smallest is 32 points high, and it answers over 48.
#[test]
fn a_connected_button_answers_in_the_room_above_and_below() {
    let mut rig = window(State {
        size: Size::ExtraSmall,
        tools: tools([Tool::default(); 3]),
        ..State::default()
    });
    for (at, name) in NAMES.into_iter().enumerate().take(3) {
        let [x, y, w, h] = rect(&rig, "button", name);
        for [x, y] in [[x + 0.5, y - 7.5], [x + w - 0.5, y + h + 7.5]] {
            rig.runtime.pointer_move(x, y);
            rig.runtime.pointer_down(x, y);
            rig.frame(FRAME);
            rig.runtime.pointer_up(x, y);
            rig.frame(FRAME);
        }
        assert_eq!(rig.runtime.state.pressed, [at; 2]);
        rig.runtime.state.pressed.clear();
    }
}

/// Tab comes to the one that is on, and the arrow keys choose the next one that can be chosen, on
/// the side they point to.
#[test]
fn the_keys_choose_one_of_a_connected_group() {
    for backward in [false, true] {
        let plain = Tool {
            words: true,
            ..Tool::default()
        };
        let [on, off] = [true, false].map(|on| Tool { on, ..plain });
        let out = Tool {
            disabled: true,
            ..plain
        };
        let mut rig = window(State {
            tools: tools([off, on, out, off]),
            choice: true,
            backward,
            ..State::default()
        });
        assert!(rig.runtime.find_by_role("radiogroup", "Tools").is_ok());
        let on = |rig: &Bare<State>| {
            let tree = rig.runtime.accessibility_tree();
            let radios = tree.nodes.iter().map(|(_, node)| node);
            let radios = radios.filter(|node| node.role() == Role::RadioButton);
            let all: Vec<_> = radios
                .map(|node| node.toggled() == Some(Toggled::True))
                .collect();
            all
        };
        assert_eq!(on(&rig), [false, true, false, false]);
        rig.key(Key::Tab);
        rig.rest();
        assert_eq!(focused(&rig).as_deref(), Some("two"));
        let [next, back] = if backward {
            [Key::Left, Key::Right]
        } else {
            [Key::Right, Key::Left]
        };
        for (key, name, chosen) in [(next, "four", 3), (back, "two", 1)] {
            rig.key(key);
            rig.rest();
            assert_eq!(focused(&rig).as_deref(), Some(name));
            assert_eq!(rig.runtime.state.pressed.last(), Some(&chosen));
            assert!(on(&rig)[chosen]);
        }
    }
}

/// The dark lines around two pieces of light glass on a light page do not run into one, also where a
/// point is a single pixel.
#[test]
fn the_page_is_seen_between_connected_buttons() {
    let view = |state: &rig::State| {
        let scheme = scheme(false);
        let mut group = state.glass.group("all");
        let tool =
            |name| IconButton::new(&scheme, name, &SIGN, name).on_press(|_: &mut rig::State| {});
        let all = ButtonGroup::new("Tools").connected();
        let all = all.item(tool("one")).item(tool("two")).el(&mut group);
        let page = rune::el().w_full().h_full().fill(grey(1.0));
        let all = group.el(rune::row().child(all));
        page.child(rune::row().absolute(20.0, 20.0).child(all))
    };
    for scale in [1.0, 1.5, 2.0] {
        let Some(mut rig) = Rig::new((160.0, 90.0), scale, |state| state.view = view) else {
            return;
        };
        rig.settle();
        let picture = rig.picture();
        let ((left, y), (right, _)) = (rig.place("one"), rig.place("two"));
        let middle = f32::midpoint(left, right);
        let page = picture.at(middle, y)[1];
        for side in [-1.0, 1.0] {
            let near = (1..7_u8).map(|step| middle + side * f32::from(step) * 0.5);
            let line = near.map(|x| picture.at(x, y)[1]).min().unwrap();
            assert!(line < 240 && page > line + 10, "{line}, {page} at {scale}");
        }
    }
}
