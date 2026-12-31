//! What holds for every component, in every state an app can put it in and in both directions. A new
//! one joins with its line in `KINDS`. That it can be read in every colour is in `audit_sight`, which
//! goes through the same list.

use std::collections::BTreeSet;

use rune::a11y::{Orientation, Role, Toggled};
use rune::{Color, Cx, El, ElementInfo, Key, ScrollSpec, TextEdit, TouchPhase, WheelEvent};
use rusty_glass::Env;
use rusty_glass::components::TARGET;
use rusty_glass::material3::{Role as Colour, Seed};

use crate::audit_life::{KINDS, Kind, Part, Window, draw, view};
use crate::history::{Bare, FRAME};

/// Room for all of the largest, so that nothing has to be scrolled to.
const ROOM: (f32, f32) = (1600.0, 1200.0);

/// Room for each of them alone, and small enough to paint.
const SMALL: (f32, f32) = (640.0, 480.0);

/// What the page behind says when it is pressed, and when the pointer is over it.
const PRESSED: (usize, &str, usize) = (usize::MAX, "pressed", 0);
const LIT: (usize, &str, usize) = (usize::MAX, "lit", 0);

/// What a person can do something with.
const CONTROLS: [&str; 9] = [
    "button",
    "radio",
    "checkbox",
    "tab",
    "switch",
    "slider",
    "menuitem",
    "menuitemradio",
    "searchbox",
];

/// Every kind in its states: open or not, greyed out or not, all sizes, few and many, on and off.
fn every(mut check: impl FnMut(&str, Part)) {
    for kind in KINDS {
        // 7 and 60 share no factor, so each state meets both others and every size.
        for state in (0..15_usize).map(|round| round * 7) {
            let part = Part {
                id: 0,
                kind,
                out: state.is_multiple_of(2),
                there: true,
                disabled: state % 5 == 4,
                checked: [None, Some(false), Some(true)][state % 3],
                count: 1 + state % 5,
                selected: state % 4,
                size: state / 2 % 5,
                role: Colour::ALL[state % 10],
                long: state % 4 < 2,
                width: None,
                value: 0.4,
                range: None,
                step: (state % 3 == 0).then_some(0.2),
            };
            check(&format!("{kind:?} {state} {part:?}"), part);
        }
    }
}

fn window(part: Part, mirrored: bool) -> Bare<Window> {
    let state = Window {
        parts: vec![part],
        mirrored,
        env: Env {
            reduced_motion: true,
            ..Env::default()
        },
        ..Window::default()
    };
    let mut rig = Bare::new(state, view, |state| &state.stage);
    rig.runtime.set_viewport(ROOM, 1.0);
    rig.rest();
    rig
}

/// The same over a page that is a button, on glass that nothing shows through.
fn over_a_page(parts: Vec<Part>) -> Bare<Window> {
    fn over(state: &Window, cx: &mut Cx<Window>) -> El {
        let page = rune::el().key("page").absolute(0.0, 0.0).w_full().h_full();
        let page = page
            .on_press(|state: &mut Window| state.log.push(PRESSED))
            .on_hover_change(|state: &mut Window, over, _| {
                state.log.extend(over.then_some(LIT));
            });
        let all = rune::el().w_full().h_full().child(page.label("Page"));
        all.child(view(state, cx))
    }
    let state = Window {
        parts,
        env: Env {
            reduced_motion: true,
            reduced_transparency: true,
            ..Env::default()
        },
        page: Some(Color::BLACK),
        ..Window::default()
    };
    let mut rig = Bare::sized(SMALL, state, over, |state| &state.stage);
    rig.rest();
    rig
}

/// The same window as if nothing had happened to it.
fn again(rig: &mut Bare<Window>, part: Part) {
    rig.runtime.cancel_pointer();
    rig.runtime.update(|state, _| {
        state.parts = vec![part];
        state.words = Default::default();
    });
    rig.rest();
}

fn control(el: &ElementInfo) -> bool {
    CONTROLS.contains(&el.role) && !el.inert && el.visible[2] > 0.0
}

/// The controls that answer, by their places in the tree.
fn answering(rig: &Bare<Window>) -> BTreeSet<String> {
    let all = rig.runtime.elements().into_iter();
    let all = all.filter(|el| control(el) && !el.disabled);
    all.map(|el| el.path).collect()
}

fn focused(rig: &Bare<Window>) -> Option<ElementInfo> {
    let mut all = rig.runtime.elements().into_iter();
    all.find(|el| el.focused && control(el))
}

/// Whether the application heard anything since the last call.
fn heard(rig: &mut Bare<Window>) -> bool {
    let state = &mut rig.runtime.state;
    !std::mem::take(&mut state.log).is_empty() | !std::mem::take(&mut state.said).is_empty()
}

#[test]
fn it_has_a_name_and_nothing_that_confuses_a_screen_reader() {
    let mut seen = BTreeSet::new();
    every(|about, part| {
        let rig = window(part, false);
        for el in rig.runtime.elements() {
            if control(&el) || el.role == "progressbar" {
                let name = el.accessible_name.unwrap_or_default();
                assert!(!name.is_empty(), "{} in {about}", el.path);
                assert!(
                    el.focusable || el.disabled || el.role == "progressbar",
                    "{about}"
                );
                seen.insert(el.role);
            }
        }
        let issues = rig.runtime.a11y_audit();
        assert!(issues.is_empty(), "{issues:?} in {about}");
    });
    assert_eq!(seen.len(), CONTROLS.len() + 1, "{seen:?}");
}

/// What holds controls is announced on the way in, by its name. This is the tree that a screen
/// reader gets, where Rune makes a dialog of whatever is modal and says nothing else.
#[test]
fn what_holds_controls_has_a_name() {
    let mut seen = Vec::new();
    every(|about, part| {
        for (_, node) in window(part, false).runtime.accessibility_tree().nodes {
            let role = node.role();
            if !matches!(
                role,
                Role::Menu
                    | Role::Navigation
                    | Role::Toolbar
                    | Role::RadioGroup
                    | Role::TabList
                    | Role::Dialog
            ) {
                continue;
            }
            assert!(
                node.label().is_some_and(|name| !name.is_empty()),
                "a {role:?} without a name in {about}"
            );
            assert_ne!(role, Role::Dialog, "{about}");
            if !seen.contains(&role) {
                seen.push(role);
            }
        }
    });
    assert_eq!(seen.len(), 5, "{seen:?}");
}

/// A row says that it lies and a column that it stands, and each choice whether it is in force, in
/// the words of its kind: a place in the app is selected, and a value is checked.
#[test]
fn a_screen_reader_hears_the_direction_and_the_choice() {
    let mut seen = [0; 4];
    every(|about, part| {
        let rig = window(part, false);
        for (_, node) in rig.runtime.accessibility_tree().nodes {
            let on = part.count > part.selected;
            match node.role() {
                Role::Toolbar | Role::TabList | Role::RadioGroup | Role::Slider => {
                    let bounds = node.bounds().unwrap();
                    let [wide, high] = [bounds.x1 - bounds.x0, bounds.y1 - bounds.y0];
                    // One of a kind is about as wide as high.
                    if part.count > 1 && (wide - high).abs() > 1.0 {
                        let stands = node.orientation() == Some(Orientation::Vertical);
                        assert_eq!(stands, high > wide, "{:?} in {about}", node.role());
                        assert!(node.orientation().is_some(), "{about}");
                        seen[usize::from(stands)] += 1;
                    }
                }
                Role::Tab => {
                    assert!(node.is_selected().is_some() && node.toggled().is_none());
                    seen[2] += usize::from(on && node.is_selected() == Some(true));
                }
                Role::RadioButton => {
                    assert!(node.toggled().is_some(), "{about}");
                    seen[3] += usize::from(on && node.toggled() == Some(Toggled::True));
                }
                _ => {}
            }
        }
    });
    assert!(seen.iter().all(|count| *count > 3), "{seen:?}");
}

/// Tab goes from one to the next and the arrow keys go through what is one stop.
#[test]
fn the_keyboard_reaches_every_control_and_works_it() {
    every(|about, part| {
        let mut count = 0;
        for mirrored in [false, true] {
            let mut rig = window(part, mirrored);
            let wanted = answering(&rig);
            let mut reached = BTreeSet::new();
            let mut stops = BTreeSet::new();
            for _ in 0..=wanted.len() {
                rig.key(Key::Tab);
                rig.frame(FRAME);
                let Some(stop) = focused(&rig) else { continue };
                if !stops.insert(stop.path) {
                    break;
                }
                for key in [Key::Right, Key::Down] {
                    for _ in 0..=wanted.len() {
                        reached.extend(focused(&rig).map(|el| el.path));
                        rig.key(key.clone());
                        rig.frame(FRAME);
                    }
                }
            }
            let missed: Vec<_> = wanted.difference(&reached).collect();
            assert!(missed.is_empty(), "{missed:?} in {about}, {mirrored}");
            count = stops.len();
        }
        for index in 0..count {
            // A press may close or change it, so each is pressed in a window of its own.
            let mut rig = window(part, false);
            for _ in 0..=index {
                rig.key(Key::Tab);
                rig.frame(FRAME);
            }
            let Some(el) = focused(&rig) else { continue };
            heard(&mut rig);
            rig.key(if el.role == "slider" {
                Key::Left
            } else {
                Key::Enter
            });
            rig.frame(FRAME);
            rig.frame(FRAME);
            let answers = heard(&mut rig) || focused(&rig).is_none_or(|now| now.path != el.path);
            assert!(answers, "{:?} in {about}", el.accessible_name);
        }
    });
}

/// A finger has 48 points, also where what is drawn is smaller.
#[test]
fn a_finger_hits_every_control() {
    every(|about, part| {
        let mut rig = window(part, false);
        let mut controls = rig.runtime.elements();
        controls.retain(|el| control(el) && !el.disabled && el.role != "searchbox");
        for el in controls {
            let [x, y, w, h] = el.rect;
            let (x, y, reach) = (x + w * 0.5, y + h * 0.5, TARGET * 0.5 - 0.5);
            for [dx, dy] in [[-reach, 0.0], [reach, 0.0], [0.0, -reach], [0.0, reach]] {
                again(&mut rig, part);
                heard(&mut rig);
                rig.runtime.pointer_move(x + dx, y + dy);
                rig.runtime.pointer_down(x + dx, y + dy);
                rig.frame(FRAME);
                rig.runtime.pointer_up(x + dx, y + dy);
                rig.frame(FRAME);
                let name = &el.accessible_name;
                let gone = !rig.runtime.state.parts[0].there;
                assert!(gone || heard(&mut rig), "{name:?} at {dx} {dy} in {about}");
            }
        }
    });
}

/// Glass is a surface: its rim, the room between two controls, the words on it and a control that is
/// greyed out keep what lies behind from the pointer.
#[test]
fn what_is_seen_as_glass_keeps_the_pointer_from_the_page() {
    let mut count = 0;
    let bare = over_a_page(Vec::new()).paint(0.0, true);
    every(|about, part| {
        if part.kind == Kind::Progress {
            return;
        }
        let mut rig = over_a_page(vec![part]);
        let seen = rig.paint(0.0, true);
        // A shadow does nothing to black.
        let glass = |[x, y]: [u16; 2]| {
            let at = (usize::from(y) * 640 + usize::from(x)) * 4;
            let far = |i: usize| seen[at + i].abs_diff(bare[at + i]) > 24;
            (0..3).any(far)
        };
        let all = (3..480)
            .step_by(11)
            .flat_map(|y| (3..640_u16).step_by(13).map(move |x| [x, y]));
        let on: Vec<_> = all.filter(|at| glass(*at)).collect();
        assert!(!on.is_empty(), "nothing is seen of {about}");
        for at in on.iter().step_by(on.len() / 5 + 1) {
            let [x, y] = at.map(|v| f32::from(v) + 0.5);
            rig.runtime.cancel_pointer();
            rig.runtime.pointer_leave();
            rig.runtime.update(|state, _| state.parts = vec![part]);
            rig.rest();
            heard(&mut rig);
            rig.runtime.pointer_move(x, y);
            rig.frame(FRAME);
            rig.runtime.pointer_down(x, y);
            rig.frame(FRAME);
            rig.runtime.pointer_up(x, y);
            rig.frame(FRAME);
            let log = &rig.runtime.state.log;
            let page = log.iter().any(|who| [PRESSED, LIT].contains(who));
            assert!(!page, "{log:?} at {x} {y} in {about}");
            count += 1;
        }
    });
    assert!(count > 400, "only {count}");
}

/// A width is often what a window has left, and a window can be small. What is told to be narrower
/// than a finger is as wide as one, and a field keeps its caret when the first letter brings the
/// button that empties it.
#[test]
fn no_width_takes_a_control_from_the_finger() {
    let mut seen = BTreeSet::new();
    every(|about, mut part| {
        let least = |part: Part| {
            let mut rig = window(part, false);
            rig.runtime.update(|state, _| {
                state.words = std::array::from_fn(|_| TextEdit::new("words"));
            });
            rig.rest();
            let all = rig.runtime.elements().into_iter();
            let all = all.filter(control);
            all.map(|el| (el.role, el.rect[2])).collect::<Vec<_>>()
        };
        let own = least(part);
        for width in [0.0, 100.0, f32::NAN] {
            part.width = Some(width);
            let told = least(part);
            assert_eq!(told.len(), own.len(), "{about}");
            for ((role, told), (_, own)) in told.into_iter().zip(&own) {
                assert!(
                    told >= own.min(TARGET) - 0.1,
                    "a {role} is {told} wide and not {own} in {about}"
                );
                seen.insert(role);
            }
        }
    });
    assert_eq!(seen.len(), CONTROLS.len(), "{seen:?}");
}

#[test]
fn from_right_to_left_it_is_the_mirror_of_itself() {
    // Everything that says something, or can be used, and where it is.
    let places = |rig: &Bare<Window>, mirrored: bool| {
        let all = rig.runtime.elements().into_iter();
        let mut all: Vec<_> = all
            .filter(|el| el.visible[2] > 0.0)
            .filter_map(|el| {
                let name = el.text.or(el.accessible_name)?;
                let [x, y, w, h] = el.rect;
                let x = if mirrored { ROOM.0 - x - w } else { x };
                Some((name, el.role, [y, x, w, h].map(|v| (v * 4.0).round())))
            })
            .collect();
        all.sort_by(|(a, _, p), (b, _, q)| {
            a.cmp(b)
                .then(p[0].total_cmp(&q[0]).then(p[1].total_cmp(&q[1])))
        });
        all
    };
    every(|about, part| {
        let one = places(&window(part, false), false);
        let other = places(&window(part, true), true);
        assert_eq!(one.len(), other.len(), "{about}");
        for (a, b) in one.iter().zip(&other) {
            let near = a.2.iter().zip(b.2).all(|(a, b)| (a - b).abs() < 4.1);
            assert!(a.0 == b.0 && near, "{a:?} became {b:?} in {about}");
        }
    });
}

#[test]
fn at_rest_it_asks_for_nothing() {
    every(|about, part| {
        let mut rig = window(part, false);
        for _ in 0..5 {
            rig.frame(FRAME);
            assert!(!rig.pass.animating() && !rig.runtime.animating(), "{about}");
        }
        assert_eq!(rig.runtime.next_wake(), None, "{about}");
    });
}

/// However long they are and however little room there is, words stay inside of what they name.
#[test]
fn words_stay_inside_of_what_they_stand_on() {
    let mut count = 0;
    every(|about, mut part| {
        for width in [None, Some(60.0), Some(150.0)] {
            (part.long, part.width) = (true, width);
            let rig = window(part, false);
            let all = rig.runtime.elements();
            for el in all
                .iter()
                .filter(|el| el.text.is_some() && el.visible[2] > 0.0)
            {
                let holds = |around: &&ElementInfo| {
                    !["none", "", "group", "text"].contains(&around.role)
                        && el.path.starts_with(&*around.path)
                        && around.path != el.path
                };
                let Some(around) = all
                    .iter()
                    .filter(holds)
                    .max_by_key(|around| around.path.len())
                else {
                    continue;
                };
                count += 1;
                let ([x, _, w, _], [left, _, wide, _]) = (el.rect, around.rect);
                assert!(
                    x >= left - 0.6 && x + w <= left + wide + 0.6,
                    "{:?} at {:?} leaves its {} at {:?} in {about}",
                    el.text,
                    el.rect,
                    around.role,
                    around.rect
                );
            }
        }
    });
    assert!(count > 1000, "only {count}");
}

fn list(page: El) -> El {
    let list = rune::col().key("list").w_full().h_full();
    list.scroll(ScrollSpec::default()).child(page)
}

fn page() -> El {
    rune::el().key("content").size(1500.0, 9000.0)
}

fn placed(state: &Window) -> El {
    let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
    state.stage.set_env(state.env);
    let part = draw(state, &scheme, &state.parts[0]);
    rune::row().absolute(200.0, 600.0).child(part)
}

/// The part in a page that scrolls.
fn in_a_page(state: &Window, _: &mut Cx<Window>) -> El {
    let page = page().child(placed(state));
    rune::el().w_full().h_full().child(list(page))
}

/// The part beside the page and over it, in the way that `scroll_edge` tells an application.
fn on_a_page(state: &Window, _: &mut Cx<Window>) -> El {
    let part = placed(state).on_wheel(|_: &mut Window, _, tx| {
        tx.forward_wheel_to("list");
        false
    });
    let window = rune::el().w_full().h_full();
    window.child(list(page())).child(part)
}

/// Whoever turns the wheel over a control means the page, also where the glass floats beside it, and
/// so does a finger that is drawn across a control in the page. Neither presses it.
#[test]
fn a_page_scrolls_under_a_hand_on_any_control() {
    let mut seen = [BTreeSet::new(), BTreeSet::new()];
    every(|about, part| {
        // An open menu holds the page still, and scrolls itself.
        if part.out && matches!(part.kind, Kind::Menu | Kind::Split | Kind::Actions) {
            return;
        }
        for inside in [false, true] {
            let state = Window {
                parts: vec![part],
                env: Env {
                    reduced_motion: true,
                    ..Env::default()
                },
                ..Window::default()
            };
            let mut rig = Bare::new(
                state,
                [on_a_page, in_a_page][usize::from(inside)],
                |state| &state.stage,
            );
            rig.runtime.set_viewport(ROOM, 1.0);
            rig.rest();
            let top = |rig: &Bare<Window>| {
                let mut all = rig.runtime.elements().into_iter();
                let content = all.find(|el| el.key.as_deref() == Some("content"));
                content.unwrap().rect[1]
            };
            let mut met = BTreeSet::new();
            for el in rig.runtime.elements().into_iter().filter(control) {
                if !met.insert(el.role) {
                    continue;
                }
                let [x, y, w, h] = el.visible;
                let (x, y) = (x + w * 0.5, y + h * 0.5);
                let role = el.role;
                let whole = format!("{role}, inside {inside}, in {about}");
                heard(&mut rig);
                rig.runtime
                    .wheel_event(WheelEvent::new(0.0, -40.0).at(x, y));
                rig.rest();
                let by = -top(&rig);
                assert!((by - 40.0).abs() < 1.0, "the wheel by {by}: {whole}");
                assert!(!heard(&mut rig), "the wheel pressed {whole}");
                rig.runtime.wheel(10.0, 10.0, 1e4);
                rig.rest();
                // What runs along the way of the finger is carried by it.
                let stands = h > w && matches!(role, "slider")
                    || part.kind == Kind::Rail && matches!(role, "tab" | "radio");
                if inside && !stands {
                    for (step, phase) in [
                        (0_u8, TouchPhase::Started),
                        (30, TouchPhase::Moved),
                        (60, TouchPhase::Moved),
                        (60, TouchPhase::Ended),
                    ] {
                        let clock = 1.0 + f64::from(step) * 0.01;
                        rig.runtime.touch(1, phase, x, y - f32::from(step), clock);
                        rig.frame(FRAME);
                    }
                    rig.rest();
                    let by = -top(&rig);
                    assert!(by > 30.0, "a finger by {by}: {whole}");
                    // A slider that jumped to the finger goes back when that turns out to scroll.
                    let last = rig.runtime.state.said.last();
                    let back = last.is_none_or(|(_, to)| (to - part.value).abs() < 1e-3);
                    rig.runtime.state.said.retain(|_| !back);
                    assert!(!heard(&mut rig), "a finger pressed {whole}");
                    rig.runtime.wheel(10.0, 10.0, 1e4);
                    rig.rest();
                }
            }
            seen[usize::from(inside)].append(&mut met);
        }
    });
    for seen in seen {
        assert_eq!(seen.len(), CONTROLS.len() - 2, "{seen:?}");
    }
}

/// A bar is one piece of glass, not holes between buttons: a press anywhere on it never falls on
/// what it covers.
#[test]
fn a_bar_lets_no_press_through() {
    fn over_a_card(state: &Window, _: &mut Cx<Window>) -> El {
        let card = rune::el().w_full().h_full();
        let card = card.on_press(|state: &mut Window| state.log.push((0, "under", 0)));
        let window = rune::el().w_full().h_full();
        window.child(card).child(placed(state))
    }
    let mut seen = Vec::new();
    every(|about, part| {
        let bars = [
            Kind::Toolbar,
            Kind::Bar,
            Kind::Rail,
            Kind::Segments,
            Kind::Search,
            Kind::Snackbar,
        ];
        if !bars.contains(&part.kind) {
            return;
        }
        if !seen.contains(&part.kind) {
            seen.push(part.kind);
        }
        let state = Window {
            parts: vec![part],
            env: Env {
                reduced_motion: true,
                ..Env::default()
            },
            ..Window::default()
        };
        let mut rig = Bare::new(state, over_a_card, |state| &state.stage);
        rig.runtime.set_viewport(ROOM, 1.0);
        rig.rest();
        let press = |rig: &mut Bare<Window>, x: f32, y: f32| {
            rig.runtime.pointer_down(x, y);
            rig.runtime.pointer_up(x, y);
            // Nothing has to be drawn for it.
            rig.runtime.frame(FRAME);
            let log = std::mem::take(&mut rig.runtime.state.log);
            log.iter().any(|(_, what, _)| *what == "under")
        };
        assert!(press(&mut rig, 20.0, 20.0), "no card in {about}");
        // What a control takes is its own, and may send the bar away.
        let all = rig.runtime.elements().into_iter().filter(control);
        let controls: Vec<_> = all.map(|el| el.rect).collect();
        let taken = |px: f32, py: f32| {
            let on = |[x, y, w, h]: [f32; 4]| px >= x && px <= x + w && py >= y && py <= y + h;
            controls.iter().any(|rect| on(*rect))
        };
        let all = rig.runtime.elements().into_iter();
        let bar = all
            .map(|el| (el.key, el.rect))
            .find(|(key, _)| key.as_deref() == Some("bar"));
        let [x, y, w, h] = bar.unwrap().1;
        // Along the middle, and beside the round ends just within the edges.
        let round = w.min(h) * 0.5;
        for step in 0..=8_u8 {
            let share = f32::from(step) / 8.0;
            let (long, high) = (
                round + share * (w - 2.0 * round),
                round + share * (h - 2.0 * round),
            );
            for (px, py) in [
                (2.0 + share * (w - 4.0), h * 0.5),
                (w * 0.5, 2.0 + share * (h - 4.0)),
                (long, 2.0),
                (long, h - 2.0),
                (2.0, high),
                (w - 2.0, high),
            ] {
                if taken(x + px, y + py) {
                    continue;
                }
                let through = press(&mut rig, x + px, y + py);
                assert!(!through, "through {px}, {py} of {w} by {h} in {about}");
            }
        }
    });
    assert_eq!(seen.len(), 6, "{seen:?}");
}
