//! Lines that could be broken with no test noticing. They run without a graphics card.

use rune::{Color, Cx, El, Icon, Key, TextEdit};
use rusty_glass::components::{
    ButtonGroup, Fab, FabMenu, IconButton, Menu, MenuItem, NavigationBar, SearchBar, Segments,
    Size, Slider, Snackbar, SplitButton, Switch, Toolbar,
};
use rusty_glass::material3::Scheme;
use rusty_glass::{Edge, Glass, Group, Stage, scroll_edge};

use crate::audit::{SIGN, at, focused, rect, scheme};
use crate::history::{Bare, FRAME, SIZE};
use crate::rig::grey;

type Show = fn(&State, &Scheme, &mut Group) -> El;

/// What is in the window, and what can happen to it.
#[derive(Default)]
struct State {
    stage: Stage,
    show: Option<Show>,
    on: bool,
    value: f32,
    chosen: u8,
    words: TextEdit,
}

/// Everything stands 20 points from the corner of the window.
fn view(state: &State, _: &mut Cx<State>) -> El {
    let page = rune::el().w_full().h_full().fill(grey(0.6));
    let Some(show) = state.show else { return page };
    let mut group = state.stage.group("all");
    let shown = show(state, &scheme(false), &mut group);
    page.child(rune::row().absolute(20.0, 20.0).child(group.el(shown)))
}

fn window(on: bool, show: Show) -> Bare<State> {
    let state = State {
        on,
        show: Some(show),
        ..State::default()
    };
    let mut rig = Bare::new(state, view, |state| &state.stage);
    rig.rest();
    rig
}

fn sign<'a>(scheme: &'a Scheme, name: &str) -> IconButton<'a> {
    IconButton::new(scheme, name, &SIGN, name).on_press(|_: &mut State| {})
}

fn middle([x, y, w, h]: [f32; 4]) -> [f32; 2] {
    [x + w * 0.5, y + h * 0.5]
}

fn far([a, b]: [[u8; 3]; 2]) -> u8 {
    a.iter().zip(b).map(|(a, b)| a.abs_diff(b)).max().unwrap()
}

#[test]
fn the_keyboard_comes_to_the_choice_in_force() {
    let mut rig = window(false, |_, scheme, group| {
        let mut choices = Segments::new(scheme, "span", "Span", 2).item_width(60.0);
        for name in ["day", "week", "month"] {
            choices = choices.item(name);
        }
        choices.on_choose(group, |_: &mut State, _, _| {})
    });
    rig.key(Key::Tab);
    rig.rest();
    assert_eq!(focused(&rig).as_deref(), Some("month"));
}

/// With the keyboard, because a click on the bar gives it the caret in any case.
#[test]
fn a_field_that_was_emptied_has_the_caret() {
    let mut rig = window(false, |state, scheme, group| {
        SearchBar::new(scheme, "find", "Find", &state.words)
            .width(300.0)
            .on_edit(|state: &mut State| &mut state.words)
            .leading(sign(scheme, "back"))
            .clear("Empty it")
            .el(group)
    });
    rig.runtime
        .update(|state, _| state.words = TextEdit::new("words"));
    rig.rest();
    for _ in 0..3 {
        if focused(&rig).as_deref() != Some("Empty it") {
            rig.key(Key::Tab);
            rig.rest();
        }
    }
    assert_eq!(focused(&rig).as_deref(), Some("Empty it"));
    rig.key(Key::Enter);
    rig.rest();
    assert_eq!(&*rig.runtime.state.words.text, "");
    assert_eq!(focused(&rig).as_deref(), Some("Find"));
}

/// `ButtonGroupSmallTokens` and its like: 18, 12 and 8 points between what is seen of two buttons,
/// however much room there is around them for a finger.
#[test]
fn buttons_of_a_group_stand_as_far_apart_as_material_has_them() {
    let across = |rig: &Bare<State>| {
        let [a, b] = ["one", "two"].map(|name| middle(rect(rig, "button", name))[0]);
        b - a
    };
    // An extra small button is 32 points wide and a small one 40.
    let small = window(false, |_, scheme, group| {
        let all = ButtonGroup::new("Both").size(Size::ExtraSmall);
        let all = all.item(sign(scheme, "one")).item(sign(scheme, "two"));
        all.el(group)
    });
    assert!((across(&small) - 50.0).abs() < 0.1, "{}", across(&small));
    let more = window(false, |_, scheme, group| {
        let all = ButtonGroup::new("Both").size(Size::Small);
        let all = all.item(sign(scheme, "one")).item(sign(scheme, "two"));
        all.el(group)
    });
    assert!((across(&more) - 52.0).abs() < 0.1, "{}", across(&more));
}

#[test]
fn the_second_half_of_a_split_button_is_round_while_it_is_open() {
    let mut rig = window(false, |state, scheme, group| {
        SplitButton::new(scheme, "save", "Save", "More")
            .size(Size::Large)
            .expanded(state.on)
            .on_press(|_: &mut State| {})
            .on_more(|_: &mut State| {})
            .el(group)
    });
    let [x, y, _, _] = rect(&rig, "button", "More");
    // Inside of the small corner, and outside of a round one.
    let corner = |rig: &mut Bare<State>| at(&rig.paint(0.0, true), x + 6.0, y + 6.0);
    let shut = corner(&mut rig);
    rig.runtime.update(|state, _| state.on = true);
    rig.rest();
    let open = corner(&mut rig);
    assert!(far([shut, open]) > 20, "{shut:?} and {open:?}");
}

#[test]
fn a_piece_that_is_no_button_any_more_is_not_held() {
    let mut rig = window(true, |state, _, group| {
        let glass = Glass::regular(grey(0.97), grey(0.1));
        let mut piece = group.piece("piece", glass).size(80.0, 80.0).radius(20.0);
        if state.on {
            piece = piece.on_press(|_: &mut State| {});
        }
        piece.el()
    });
    // Pressed glass is larger. This is just outside of it at rest.
    let beside = |rig: &mut Bare<State>| at(&rig.paint(0.0, true), 101.0, 60.0);
    let before = beside(&mut rig);
    rig.runtime.pointer_move(60.0, 60.0);
    rig.runtime.pointer_down(60.0, 60.0);
    rig.rest();
    assert!(far([before, beside(&mut rig)]) > 8, "it does not grow");
    rig.runtime.update(|state, _| state.on = false);
    rig.rest();
    assert!(far([before, beside(&mut rig)]) < 3, "it stays held");
}

#[test]
fn a_handle_is_where_the_hand_is_in_the_next_frame() {
    let mut rig = window(false, |state, scheme, group| {
        Toolbar::new(scheme, "bar", "Bar")
            .child(move |ground| {
                Slider::new("level", "Level", state.value)
                    .width(240.0)
                    .on_change(|state: &mut State, value, _| state.value = value)
                    .on(ground)
            })
            .el(group)
    });
    let [x, y, w, h] = rect(&rig, "slider", "Level");
    let y = y + h * 0.5;
    // A handle that is held gets narrower, about its middle.
    let place = |rig: &Bare<State>| {
        let elements = rig.runtime.elements();
        let handle = elements
            .iter()
            .find(|el| el.rect[3].to_bits() == 44.0_f32.to_bits());
        let [x, _, w, _] = handle.unwrap().rect;
        x + w * 0.5
    };
    // A press brings it there as a drag does.
    for (across, down) in [(60.0, true), (w - 60.0, false)] {
        rig.runtime.pointer_move(x + across, y);
        if down {
            rig.runtime.pointer_down(x + across, y);
        }
        rig.frame(FRAME);
        let next = place(&rig);
        rig.rest();
        assert!((next - place(&rig)).abs() < 0.1, "it is still on its way");
    }
    // The keys let it glide.
    rig.runtime.pointer_up(x + w - 60.0, y);
    rig.rest();
    rig.key(Key::Home);
    rig.frame(FRAME);
    let next = place(&rig);
    rig.rest();
    assert!((next - place(&rig)).abs() > 1.0);
}

#[test]
fn a_message_has_two_lines_at_most() {
    let rig = window(false, |_, scheme, group| {
        let words = "more words than two lines of this can hold ".repeat(5);
        Snackbar::new(scheme, "said", words, true)
            .width(300.0)
            .el(group)
    });
    let all = rig.runtime.elements();
    let words = all.iter().find(|el| el.text.is_some()).unwrap();
    // Two lines of 20 points, and 14 above and below them.
    let high = words.rect[3];
    assert!((high - 68.0).abs() < 0.5, "{high}");
}

/// The outline is what tells the shape of a switch that is off, whatever lies behind the glass.
#[test]
fn a_switch_that_is_off_has_an_outline() {
    let mut rig = window(false, |state, scheme, group| {
        Toolbar::new(scheme, "bar", "Bar")
            .child(|ground| {
                Switch::new("wifi", "Wifi", state.on)
                    .on_press(|_: &mut State| {})
                    .on(ground)
            })
            .el(group)
    });
    let [x, y, w, h] = rect(&rig, "switch", "Wifi");
    let picture = rig.paint(0.0, true);
    // The track is 32 points high.
    let top = y + h * 0.5 - 16.0;
    let middle = x + w * 0.5;
    let [line, inside] = [1.0, 6.0].map(|down| at(&picture, middle, top + down));
    assert!(far([line, inside]) > 40, "{line:?} and {inside:?}");
}

#[test]
fn a_toolbar_that_goes_takes_its_action_along() {
    let rig = window(false, |_, scheme, group| {
        let action = Fab::new(scheme, "new", &SIGN, "New").on_press(|_: &mut State| {});
        Toolbar::new(scheme, "bar", "Bar")
            .item(sign(scheme, "tool"))
            .action(action, true)
            .shown(false)
            .el(group)
    });
    let left: Vec<_> = rig.runtime.elements();
    let left = left.iter().filter(|el| el.focusable && !el.inert);
    let left: Vec<_> = left.map(|el| el.accessible_name.clone()).collect();
    assert!(left.is_empty(), "{left:?}");
}

/// The nearest one leaves the button first, and goes home last.
#[test]
fn actions_come_out_of_their_button_from_the_nearest_on() {
    let mut rig = window(false, |state, scheme, group| {
        let mut menu = FabMenu::new(scheme, "new", &SIGN, "New", state.on);
        for name in ["far", "between", "near"] {
            menu = menu.item(&SIGN, name);
        }
        menu.on_toggle(|_: &mut State| {})
            .on_choose(|_: &mut State, _, _| {})
            .el(group)
    });
    rig.runtime.update(|state, _| state.on = true);
    let film: Vec<_> = (0..90)
        .map(|_| {
            rig.frame(FRAME);
            rig.paint(0.0, true)
        })
        .collect();
    rig.rest();
    let end = rig.paint(0.0, true);
    // The last frame in which the words are not yet as they stay.
    let ready = |name: &str| {
        let [x, y, w, h] = rect(&rig, "menuitem", name);
        let row = (0..60_u8).map(|step| x + w * f32::from(step) / 60.0);
        let row: Vec<f32> = row.collect();
        let moves = |now: &Vec<u8>| {
            let mut row = row.iter();
            row.any(|x| far([now, &end].map(|all| at(all, *x, y + h * 0.5))) > 40)
        };
        film.iter().rposition(moves).unwrap()
    };
    let [first, second, last] = ["near", "between", "far"].map(ready);
    assert!(first < second && second < last, "{first}, {second}, {last}");
}

/// A page that fades out at its edge takes the glass on it along.
#[test]
fn glass_fades_with_what_holds_it() {
    let mut rig = window(false, |_, _, group| {
        let glass = Glass::regular(grey(0.1), grey(0.95));
        let piece = group.piece("piece", glass).size(120.0, 120.0).el();
        rune::el()
            .size(120.0, 120.0)
            .clip_fade(40.0, 0.0, 0.0, 0.0)
            .child(piece)
    });
    let picture = rig.paint(0.0, true);
    let [page, edge, inside] =
        [[300.0, 200.0], [26.0, 80.0], [80.0, 80.0]].map(|[x, y]| at(&picture, x, y));
    assert!(far([page, inside]) > 40);
    assert!(
        far([page, edge]) < far([page, inside]) / 2,
        "{edge:?} on {page:?}"
    );
}

/// The corner of a round page cuts the glass on it like all else.
#[test]
fn glass_ends_at_the_round_corner_of_what_holds_it() {
    let mut rig = window(false, |_, _, group| {
        let glass = Glass::regular(grey(0.1), grey(0.95));
        let piece = group.piece("piece", glass).size(120.0, 120.0).el();
        rune::el()
            .size(120.0, 120.0)
            .clip_rounded(60.0)
            .child(piece)
    });
    assert!(SIZE.0 > 140.0);
    let picture = rig.paint(0.0, true);
    let [page, corner, inside] =
        [[300.0, 200.0], [26.0, 26.0], [80.0, 80.0]].map(|[x, y]| at(&picture, x, y));
    assert!(far([page, corner]) < 3, "{corner:?} on {page:?}");
    assert!(far([page, inside]) > 40);
}

/// The end of a list above is that below, upside down.
#[test]
fn a_soft_end_is_the_same_at_either_end() {
    let view = |state: &State, _: &mut Cx<State>| {
        let edge = if state.on { Edge::Top } else { Edge::Bottom };
        let page = rune::el().w_full().h_full().fill(Color::BLACK);
        page.child(scroll_edge(edge, Color::WHITE, 120.0, 20.0))
    };
    let ends = [true, false].map(|on| {
        let state = State {
            on,
            ..State::default()
        };
        let mut rig = Bare::new(state, view, |state| &state.stage);
        rig.rest();
        rig.paint(0.0, true)
    });
    let [top, bottom] = ends.map(|picture| {
        let rows = (0..240_u8).map(|y| at(&picture, 180.0, f32::from(y))[0]);
        rows.collect::<Vec<_>>()
    });
    assert!(top[0] > 253 && top[130] < 2, "{} {}", top[0], top[130]);
    for (y, (above, below)) in top.iter().zip(bottom.iter().rev()).enumerate() {
        assert!(above.abs_diff(*below) <= 2, "{above} and {below} at {y}");
    }
}

/// Before it is pressed, glass that answers is a little denser and has more light on its rim.
#[test]
fn glass_answers_the_pointer_in_its_middle_and_on_its_rim() {
    let mut rig = window(false, |_, scheme, group| {
        let piece = group.piece("one", scheme.glass()).size(100.0, 80.0).pill();
        piece.label("one").on_press(|_: &mut State| {}).el()
    });
    let [x, y, w, h] = rect(&rig, "button", "one");
    let points = [[x + w * 0.5, y + h * 0.5], [x + w * 0.5, y + 1.0]];
    let look = |rig: &mut Bare<State>| {
        let picture = rig.paint(0.0, true);
        points.map(|[x, y]| at(&picture, x, y))
    };
    let rest = look(&mut rig);
    rig.runtime.pointer_move(x + w * 0.5, y + h * 0.5);
    rig.rest();
    let over = look(&mut rig);
    for (part, (rest, over)) in ["middle", "rim"].iter().zip(rest.iter().zip(over)) {
        assert_ne!(*rest, over, "the {part}");
    }
}

/// Where the marker of three choices is from and to, on a line through it above the words.
fn marked(rig: &mut Bare<State>) -> Option<[f32; 2]> {
    let [_, y, _, h] = rect(rig, "radio", "one");
    let picture = rig.paint(0.0, true);
    let dark = |x: &u16| at(&picture, f32::from(*x), y + h * 0.25)[0] < 110;
    let found: Vec<u16> = (0..360).filter(dark).collect();
    Some([f32::from(*found.first()?), f32::from(*found.last()?)])
}

/// The edge in front runs ahead, so on its way the marker is longer, whichever way it goes. It
/// stays on its glass, and one that was away appears where it is wanted.
#[test]
fn a_marker_stretches_toward_its_place_and_appears_in_it() {
    let mut rig = window(false, |state, scheme, group| {
        let mut choices = Segments::new(scheme, "span", "Span", usize::from(state.chosen));
        for name in ["one", "two", "three"] {
            choices = choices.item(name);
        }
        choices.on_choose(group, |_: &mut State, _, _| {})
    });
    let long = |[from, to]: [f32; 2]| to - from;
    let first = marked(&mut rig).unwrap();
    for (chosen, place) in [(2, "three"), (0, "one")] {
        rig.runtime.update(|state, _| state.chosen = chosen);
        let mut most = 0.0_f32;
        for _ in 0..60 {
            rig.frame(FRAME);
            let now = marked(&mut rig).unwrap();
            most = most.max(long(now));
            assert!(
                now[0] > first[0] - 5.0 && now[1] < first[1] + 197.0,
                "{now:?}"
            );
        }
        assert!(most > long(first) + 12.0, "to {place}: {most}");
    }
    rig.runtime.update(|state, _| state.chosen = 9);
    rig.rest();
    rig.runtime.update(|state, _| state.chosen = 2);
    // It fades in, so the first frames are without one.
    let mut from = Vec::new();
    for _ in 0..40 {
        rig.frame(FRAME);
        from.extend(marked(&mut rig).map(|[from, _]| from));
    }
    let at_rest = first[0] + 192.0;
    assert!(
        from.len() > 20 && from.iter().all(|x| (x - at_rest).abs() < 8.0),
        "{from:?}"
    );
}

/// A place that is chosen has the icon for it.
#[test]
fn the_place_one_is_at_has_the_icon_for_it() {
    static HOLLOW: Icon = Icon {
        name: "hollow",
        view: 24.0,
        body: r#"<path d="M4 4h16v2H4z"/>"#,
    };
    let mut rig = window(false, |state, scheme, group| {
        let mut bar = NavigationBar::new(scheme, "bar", "Bar", usize::from(state.on));
        for name in ["one", "two"] {
            bar = bar.item(&HOLLOW, &SIGN, name);
        }
        bar.on_choose(group, |_: &mut State, _, _| {})
    });
    let mut signs = |on: bool| {
        rig.runtime.update(|state, _| state.on = on);
        rig.rest();
        let places = ["one", "two"].map(|name| rect(&rig, "tab", name));
        let picture = rig.paint(0.0, true);
        // The middle of the icon against what is beside it.
        places.map(|[x, y, w, _]| {
            let sign = |beside: f32| at(&picture, x + w * 0.5 + beside, y + 18.0);
            far([sign(0.0), sign(18.0)]) > 60
        })
    };
    assert_eq!(signs(false), [true, false]);
    assert_eq!(signs(true), [false, true]);
}

/// The keys that do the same are written beside a line, and a screen reader says them after it.
#[test]
fn the_hint_of_a_line_is_said() {
    let rig = window(true, |state, scheme, group| {
        Menu::new(scheme, "menu", sign(scheme, "more"), state.on)
            .item(MenuItem::new("Undo").hint("Ctrl+Z"))
            .on_choose(|_: &mut State, _, _| {})
            .el(group)
    });
    let nodes = rig.runtime.accessibility_tree().nodes;
    let line = nodes.iter().find(|(_, node)| node.label() == Some("Undo"));
    assert_eq!(line.unwrap().1.description(), Some("Ctrl+Z"));
}
