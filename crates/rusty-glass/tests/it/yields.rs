//! Bars and choices in less room than they want.

use rune::{Color, Cx, Direction, El, Icon, Key};
use rusty_glass::components::{
    Fab, IconButton, NavigationBar, NavigationRail, SearchBar, Segments, Toolbar,
};
use rusty_glass::material3::Seed;
use rusty_glass::{Env, Group, Stage};

use crate::history::{Bare, FRAME};
use crate::rig::Dice;

static DOT: Icon = Icon {
    name: "dot",
    view: 24.0,
    body: "<circle cx='12' cy='12' r='8'/>",
};
const NAMES: [&str; 5] = ["Everything", "Books", "Unread", "Lent to friends", "Lost"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Kind {
    #[default]
    Bar,
    Rail,
    Segments,
}

/// How an app puts it there.
#[derive(Clone, Copy, Debug, Default)]
enum Place {
    /// In a group that is as wide as the parent.
    #[default]
    Row,
    /// In a group that is as wide as what is in it, centred under other things.
    Column,
    /// Pinned to the foot of the window.
    Pinned,
    /// Beside another, and told to give way.
    Beside,
}

#[derive(Clone, Debug, Default)]
struct App {
    glass: Stage,
    kind: Kind,
    place: Place,
    room: [f32; 2],
    count: usize,
    width: Option<f32>,
    chosen: usize,
    backward: bool,
}

fn choices(app: &App, group: &mut Group) -> El {
    let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
    let choose = |app: &mut App, index, _: &mut rune::Tx| app.chosen = index;
    let names = NAMES.iter().take(app.count);
    match app.kind {
        Kind::Bar => {
            let bar = NavigationBar::new(&scheme, "bar", "Bar", app.chosen);
            let bar = names.fold(bar, |bar, name| bar.item(&DOT, &DOT, *name));
            match app.width {
                Some(width) => bar.item_width(width),
                None => bar,
            }
            .on_choose(group, choose)
        }
        Kind::Rail => {
            let rail = NavigationRail::new(&scheme, "bar", "Bar", app.chosen);
            let rail = names.fold(rail, |rail, name| rail.item(&DOT, &DOT, *name));
            rail.on_choose(group, choose)
        }
        Kind::Segments => {
            let spans = Segments::new(&scheme, "bar", "Bar", app.chosen);
            let spans = names.fold(spans, |spans, name| spans.item(*name));
            match app.width {
                Some(width) => spans.item_width(width),
                None => spans,
            }
            .on_choose(group, choose)
        }
    }
}

fn view(app: &App, cx: &mut Cx<App>) -> El {
    app.glass.set_env(Env::of(cx, Color::BLACK));
    let mut group = app.glass.group("group");
    let choices = choices(app, &mut group);
    let placed = match app.place {
        Place::Row => group.el(rune::row().w_full().h_full().child(choices)),
        Place::Column => rune::col()
            .w_full()
            .h_full()
            .items_center()
            .child(group.el(rune::row().child(choices))),
        Place::Pinned => group.el(rune::row()
            .pin(Some(0.0), None, Some(0.0), Some(0.0))
            .justify_center()
            .child(choices)),
        Place::Beside => group.el(rune::row()
            .w_full()
            .h_full()
            .child(choices.shrink())
            .child(rune::el().size(60.0, 48.0).shrink_by(0.0))),
    };
    let [width, height] = app.room;
    rune::el().w_full().h_full().child(
        rune::el()
            .absolute(0.0, 0.0)
            .size(width, height)
            .dir(if app.backward {
                Direction::Rtl
            } else {
                Direction::Ltr
            })
            .child(placed),
    )
}

const WINDOW: f32 = 900.0;

fn window(app: App) -> Bare<App> {
    let mut rig = Bare::sized((WINDOW, WINDOW), app, view, |app| &app.glass);
    rig.rest();
    rig
}

/// The boxes of the piece, of its choices, and of the marker as it is seen.
fn seen(rig: &Bare<App>) -> ([f32; 4], Vec<[f32; 4]>, [f32; 4]) {
    let all = rig.runtime.elements();
    let piece = all.iter().find(|el| el.key.as_deref() == Some("bar"));
    let choices = (all.iter())
        .filter(|el| el.role == "tab" || el.role == "radio")
        .map(|el| el.rect)
        .collect();
    // A row has two, one for each direction, and one of them is out of sight.
    let mut markers = (all.iter())
        .filter(|el| el.fill.a > 0.99 && el.visible[2] > 0.0 && el.visible[3] > 0.0)
        .map(|el| el.rect);
    let marker = markers.next().unwrap();
    assert!(markers.next().is_none(), "one marker");
    (piece.unwrap().rect, choices, marker)
}

/// In any room and however it is placed: a bar is as long as it wants to be or as long as there is
/// room, and never so short that a finger could not hit its choices. They share it, their words
/// stay in them, and the marker lies on the one that is chosen.
#[test]
fn a_bar_is_as_long_as_there_is_room() {
    let (mut free, mut tight, mut full) = (0, 0, 0);
    let mut rig = window(App {
        count: 1,
        ..App::default()
    });
    for kind in [Kind::Bar, Kind::Rail, Kind::Segments] {
        for place in [Place::Row, Place::Column, Place::Pinned, Place::Beside] {
            let along = usize::from(kind == Kind::Rail);
            let beside = matches!(place, Place::Beside) && along == 0;
            for (count, each) in [(1, 1.0), (2, 2.0), (3, 3.0), (5, 5.0)] {
                for (room, backward, width) in [
                    (30.0, false, None),
                    (170.0, false, None),
                    (211.0, true, None),
                    (263.5, false, Some(60.0)),
                    (301.0, true, None),
                    (420.0, false, Some(130.0)),
                    (800.0, true, None),
                    (301.0, false, None),
                ] {
                    let app = App {
                        glass: rig.runtime.state.glass.clone(),
                        kind,
                        place,
                        count,
                        backward,
                        width,
                        chosen: count - 1,
                        room: if along == 0 {
                            [room, 300.0]
                        } else {
                            [300.0, room]
                        },
                    };
                    let about =
                        format!("{kind:?} {place:?} {count} in {room}, {backward}, {width:?}");
                    rig.runtime.update(|state, _| *state = app);
                    rig.rest();
                    let own = [80.0, 64.0, 96.0][kind as usize];
                    let own = width.filter(|_| along == 0).unwrap_or(own);
                    let room = if beside { room - 60.0 } else { room };
                    let (least, wants) = (48.0 * each + 8.0, own * each + 8.0);
                    let long = room.clamp(least, wants);
                    let (piece, choices, marker) = seen(&rig);
                    assert!(
                        (piece[2 + along] - long).abs() < 1.1,
                        "{about}: {piece:?}, {long}"
                    );
                    *(if room < least {
                        &mut full
                    } else if room < wants {
                        &mut tight
                    } else {
                        &mut free
                    }) += 1;
                    assert_eq!(choices.len(), count);
                    let part = (long - 8.0) / each;
                    let mut from = piece[along] + 4.0;
                    let mut in_order = choices.clone();
                    if backward && along == 0 {
                        in_order.reverse();
                    }
                    for choice in &in_order {
                        assert!((choice[along] - from).abs() < 1.1, "{about}: {choices:?}");
                        assert!(
                            (choice[2 + along] - part).abs() < 1.1,
                            "{about}: {choices:?}"
                        );
                        from = choice[along] + choice[2 + along];
                    }
                    let on = choices[count - 1];
                    for side in [along, 2 + along] {
                        assert!(
                            (marker[side] - on[side]).abs() < 1.1,
                            "{about}: {marker:?}, {on:?}"
                        );
                    }
                    let all = rig.runtime.elements();
                    let words = all.iter().filter(|el| el.role == "text");
                    for text in words.filter(|el| el.visible[2] > 0.0) {
                        let [x, y, w, h] = text.rect;
                        let inside = choices.iter().any(|on| {
                            x > on[0] - 1.0
                                && x + w < on[0] + on[2] + 1.0
                                && y > on[1] - 1.0
                                && y + h < on[1] + on[3] + 1.0
                        });
                        assert!(inside, "{about}: {:?} {:?}", text.text, text.rect);
                    }
                }
            }
        }
    }
    assert!(
        free > 20 && tight > 20 && full > 20,
        "{free} {tight} {full}"
    );
}

/// A hand has the marker under it in a short bar too, whichever way that runs.
#[test]
fn the_marker_of_a_short_bar_is_where_the_hand_is() {
    for (kind, along) in [(Kind::Bar, 0), (Kind::Segments, 0), (Kind::Rail, 1)] {
        for backward in [false, true] {
            let mut rig = window(App {
                kind,
                count: 5,
                room: if along == 0 {
                    [260.0, 300.0]
                } else {
                    [300.0, 260.0]
                },
                backward,
                ..App::default()
            });
            let (_, choices, _) = seen(&rig);
            let middle = |[x, y, w, h]: [f32; 4]| [x + w * 0.5, y + h * 0.5];
            let (from, to) = (middle(choices[0]), middle(choices[4]));
            rig.runtime.pointer_move(from[0], from[1]);
            rig.runtime.pointer_down(from[0], from[1]);
            for step in 1..=20_u8 {
                let share = f32::from(step) / 20.0;
                let at = [0, 1].map(|side| from[side] + (to[side] - from[side]) * share);
                rig.runtime.pointer_move(at[0], at[1]);
                for _ in 0..12 {
                    rig.frame(FRAME);
                }
                let held = middle(seen(&rig).2)[along];
                assert!((held - at[along]).abs() < 3.0, "{kind:?}: {held}, {at:?}");
            }
            rig.runtime.pointer_up(to[0], to[1]);
            rig.rest();
            assert_eq!(rig.runtime.state.chosen, 4);
            for (index, choice) in choices.iter().enumerate() {
                let [x, y] = middle(*choice);
                rig.runtime.pointer_move(x, y);
                rig.runtime.pointer_down(x, y);
                rig.frame(FRAME);
                rig.runtime.pointer_up(x, y);
                rig.rest();
                assert_eq!(rig.runtime.state.chosen, index);
                let marker = middle(seen(&rig).2)[along];
                assert!((marker - middle(*choice)[along]).abs() < 1.1);
            }
        }
    }
}

/// In any room and either direction: the marker stays under the hand where it was taken, also past
/// the ends and while the window changes, and goes to the choice it is let go on. A hand that is
/// taken away by the system leaves it where it was.
#[test]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "a handful of choices"
)]
fn a_marker_can_be_carried_in_any_room() {
    let mut dice = Dice::new(41);
    let [mut short, mut cancelled, mut thrown, mut resized] = [0; 4];
    for round in 0..45 {
        let kind = [Kind::Bar, Kind::Segments, Kind::Rail][round % 3];
        let along = usize::from(kind == Kind::Rail);
        let backward = dice.next() < 0.5;
        let count = 2 + (dice.next() * 3.99) as usize;
        let room_for = |share: f32| {
            let mut room = [500.0, 500.0];
            room[along] = 130.0 + 420.0 * share;
            room
        };
        let room = room_for(dice.next());
        let chosen = ((dice.next() * count as f32) as usize).min(count - 1);
        let app = App {
            kind,
            room,
            count,
            chosen,
            backward,
            ..App::default()
        };
        let mut rig = window(app);
        let (_, mut choices, mut marker) = seen(&rig);
        let middle = |r: [f32; 4]| r[along] + r[along + 2] * 0.5;
        let across = choices[0][1 - along] + choices[0][3 - along] * 0.5;
        let point = |at: f32| {
            if along == 0 {
                [at, across]
            } else {
                [across, at]
            }
        };
        short += usize::from(choices.iter().any(|r| r[along + 2] < 60.0));
        // Taken anywhere on it, and not only in its middle.
        let from = middle(marker) + marker[along + 2] * 0.8 * (dice.next() - 0.5);
        // Of its length, since the row may get shorter while it is held.
        let grip = (from - middle(marker)) / marker[along + 2];
        let tell = format!("{round}: {kind:?} of {count} in {room:?}, {backward}, from {from}");
        let [x, y] = point(from);
        rig.runtime.pointer_move(x, y);
        rig.runtime.pointer_down(x, y);
        let mut last = from;
        for step in 0..5 {
            let [first, end] = [choices[0], choices[count - 1]].map(middle);
            let (low, high) = (first.min(end), first.max(end));
            // Until it has moved it is a press, and Rune tells of no drag.
            if step > 0 && dice.next() < 0.25 {
                let room = room_for(dice.next());
                rig.runtime.update(|app, _| app.room = room);
                rig.rest();
                choices = seen(&rig).1;
                resized += 1;
            }
            let reach = 1.4 * (high - low + 60.0);
            let to = f32::midpoint(low, high) + reach * (dice.next() - 0.5);
            // More than a press that trembles.
            let to = if step == 0 && (to - from).abs() < 24.0 {
                from + 24.0
            } else {
                to
            };
            for part in 1..=4_u8 {
                let [x, y] = point(last + (to - last) * f32::from(part) / 4.0);
                rig.runtime.pointer_move(x, y);
                rig.frame(FRAME);
            }
            last = to;
            for _ in 0..50 {
                rig.frame(FRAME);
            }
            marker = seen(&rig).2;
            let [first, end] = [choices[0], choices[count - 1]].map(middle);
            let (low, high) = (first.min(end), first.max(end));
            let wanted = (last - grip * choices[0][along + 2]).clamp(low, high);
            // It gives way at the ends, by no more than this.
            let off = (middle(marker) - wanted).abs();
            assert!(
                off < 4.5,
                "{tell} to {last}: {off} from {wanted} in {low} to {high}, {grip}, {marker:?}"
            );
            if wanted > low && wanted < high {
                assert!(
                    off < 1.5,
                    "{tell} to {last}: {off} from {wanted} in {low} to {high}, {grip}, {marker:?}"
                );
            }
        }
        let held = last - grip * choices[0][along + 2];
        if dice.next() < 0.25 {
            rig.runtime.cancel_pointer();
            rig.rest();
            assert_eq!(rig.runtime.state.chosen, chosen, "{tell}");
            cancelled += 1;
        } else {
            if dice.next() < 0.4 {
                // Let go on the way, and not at rest.
                let [x, y] = point(last + 6.0);
                rig.runtime.pointer_move(x, y);
                thrown += 1;
            }
            let [x, y] = point(last);
            rig.runtime.pointer_up(x, y);
            rig.rest();
            let on = rig.runtime.state.chosen;
            // The nearest, but for a hand on the very line between two.
            let near = |r: &[f32; 4]| (middle(*r) - held).abs();
            let best = choices.iter().map(near).fold(f32::INFINITY, f32::min);
            assert!(near(&choices[on]) < best + 1.0, "{tell}: {on} at {held}");
        }
        let (on, marker) = (choices[rig.runtime.state.chosen], seen(&rig).2);
        for side in [along, along + 2] {
            let off = (marker[side] - on[side]).abs();
            assert!(off < 1.1, "{tell}: {marker:?}, {on:?}");
        }
    }
    let seen = [short, cancelled, thrown, resized];
    assert!(seen.iter().all(|count| *count > 5), "{seen:?}");
}

/// The very first frame is right already, and not only once a bar was told how long it is: it may
/// be the only one, as in a picture of the window.
#[test]
fn a_short_bar_begins_with_its_marker_in_place() {
    for kind in [Kind::Bar, Kind::Rail, Kind::Segments] {
        for backward in [false, true] {
            for chosen in 0..5 {
                let app = App {
                    kind,
                    backward,
                    chosen,
                    count: 5,
                    room: if kind == Kind::Rail {
                        [300.0, 270.0]
                    } else {
                        [270.0, 300.0]
                    },
                    ..App::default()
                };
                let mut rig = Bare::sized((WINDOW, WINDOW), app, view, |app| &app.glass);
                rig.frame(FRAME);
                let (_, choices, marker) = seen(&rig);
                let on = choices[chosen];
                for side in [0, 2] {
                    let off = (marker[side] - on[side]).abs();
                    assert!(off < 1.1, "{kind:?} {backward}: {marker:?} on {on:?}");
                }
            }
        }
    }
}

/// While the window is dragged smaller the marker is with its choice in every frame.
#[test]
fn a_marker_follows_a_window_that_changes() {
    let mut rig = window(App {
        count: 4,
        chosen: 3,
        room: [328.0, 300.0],
        ..App::default()
    });
    for step in 0..30_u8 {
        let width = 328.0 - 4.0 * f32::from(step);
        rig.runtime.update(|app, _| app.room[0] = width);
        rig.frame(FRAME);
        let (_, choices, marker) = seen(&rig);
        let off = (marker[0] - choices[3][0]).abs();
        assert!(off < 1.1, "{width}: {marker:?}, {choices:?}");
    }
}

/// A bar of tools and the action beside it are never longer than the window. What it has no room
/// for is under its end, and the keys bring it into sight.
#[test]
fn the_tools_of_a_short_bar_can_all_be_reached() {
    const TOOLS: [&str; 8] = ["a", "b", "c", "d", "e", "f", "g", "h"];
    #[derive(Debug, Default)]
    struct App {
        glass: Stage,
        vertical: bool,
        pressed: Vec<&'static str>,
    }
    fn view(app: &App, cx: &mut Cx<App>) -> El {
        app.glass.set_env(Env::of(cx, Color::BLACK));
        let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
        let mut group = app.glass.group("group");
        let add = Fab::new(&scheme, "add", &DOT, "Add").on_press(|_: &mut App| {});
        let mut bar = Toolbar::new(&scheme, "bar", "Bar").action(add, true);
        for tool in TOOLS {
            let press = move |app: &mut App| app.pressed.push(tool);
            bar = bar.item(IconButton::new(&scheme, tool, &DOT, tool).on_press(press));
        }
        let bar = if app.vertical { bar.vertical() } else { bar };
        let bar = bar.el(&mut group);
        group.el(rune::row().w_full().h_full().child(bar))
    }
    for vertical in [false, true] {
        for along in [140.0, 300.0, 700.0] {
            let size = if vertical {
                (300.0, along)
            } else {
                (along, 300.0)
            };
            let app = App {
                vertical,
                ..App::default()
            };
            let mut rig = Bare::sized(size, app, view, |app| &app.glass);
            rig.rest();
            let side = usize::from(vertical);
            let add = rig.runtime.find_by_role("button", "Add").unwrap().rect;
            assert!(
                add[side] + add[2 + side] < along + 0.1,
                "{add:?} in {along}"
            );
            let bar = rig.runtime.elements();
            let bar = bar.iter().find(|el| el.key.as_deref() == Some("bar"));
            let bar = bar.unwrap().rect;
            assert!(bar[side] > -0.1 && bar[side] + bar[2 + side] < add[side]);
            if along > 600.0 {
                // Eight targets, seven gaps and the ends.
                assert!((bar[2 + side] - 428.0).abs() < 0.1, "{bar:?}");
            }
            rig.key(Key::Tab);
            for tool in TOOLS {
                rig.rest();
                let button = rig.runtime.find_by_role("button", tool).unwrap();
                assert!(button.focused, "{tool}");
                let (from, long) = (button.rect[side], button.rect[2 + side]);
                assert!(
                    from > bar[side] - 0.5 && from + long < bar[side] + bar[2 + side] + 0.5,
                    "{tool} at {from} is not on the bar {bar:?}"
                );
                rig.key(Key::Enter);
                rig.key(if vertical { Key::Down } else { Key::Right });
            }
            rig.rest();
            assert_eq!(rig.runtime.state.pressed, TOOLS);
        }
    }
}

/// So does the field to search in, with what is on it.
#[test]
fn a_search_bar_is_as_wide_as_there_is_room() {
    #[derive(Debug, Default)]
    struct App {
        glass: Stage,
        words: rune::TextEdit,
    }
    fn view(app: &App, cx: &mut Cx<App>) -> El {
        app.glass.set_env(Env::of(cx, Color::BLACK));
        let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
        let mut group = app.glass.group("group");
        let more = IconButton::new(&scheme, "more", &DOT, "More").on_press(|_: &mut App| {});
        let bar = SearchBar::new(&scheme, "bar", "Search", &app.words)
            .on_edit(|app: &mut App| &mut app.words)
            .clear("Clear")
            .trailing(more)
            .el(&mut group);
        group.el(rune::row().w_full().h_full().child(bar))
    }
    for (window, wide) in [
        // The sign, a finger's width of words, two buttons, and 4 points before, between and after.
        (150.0, 4.0 * 48.0 + 3.0 * 4.0),
        (240.0, 240.0),
        (359.5, 359.5),
        (700.0, 360.0),
    ] {
        let app = App {
            words: rune::TextEdit::new("Something rather long to look for in all of it"),
            ..App::default()
        };
        let mut rig = Bare::sized((window, 300.0), app, view, |app| &app.glass);
        rig.rest();
        let all = rig.runtime.elements();
        let bar = all.iter().find(|el| el.role == "search").unwrap().rect;
        assert!((bar[2] - wide).abs() < 0.6, "{bar:?} in {window}");
        let mut before = 0.0;
        for (role, name) in [
            ("searchbox", "Search"),
            ("button", "Clear"),
            ("button", "More"),
        ] {
            let [x, _, w, _] = rig.runtime.find_by_role(role, name).unwrap().rect;
            assert!(x > before - 0.1 && w > 20.0, "{name}: {x} {w} in {window}");
            before = x + w;
        }
        assert!(before < bar[0] + bar[2] - 3.9);
    }
}

/// From one choice to another it only goes there, long and short, and lies over both on its way.
/// The layout puts it on the new one at once, and that must not be seen.
#[test]
fn a_marker_goes_straight_to_the_next_choice() {
    for (kind, along) in [(Kind::Bar, 0), (Kind::Segments, 0), (Kind::Rail, 1)] {
        for (room, backward) in [(270.0, false), (270.0, true), (700.0, false), (700.0, true)] {
            let mut rig = window(App {
                kind,
                backward,
                count: 5,
                room: if along == 0 {
                    [room, 300.0]
                } else {
                    [300.0, room]
                },
                ..App::default()
            });
            for (from, to) in [(0, 3), (3, 1), (1, 4), (4, 0)] {
                let (_, choices, before) = seen(&rig);
                let [x, y, w, h] = choices[to];
                let (x, y) = (x + w * 0.5, y + h * 0.5);
                rig.runtime.pointer_move(x, y);
                rig.runtime.pointer_down(x, y);
                rig.frame(FRAME);
                rig.runtime.pointer_up(x, y);
                let ends = |[x, y, w, h]: [f32; 4]| {
                    let (from, long) = ([x, y][along], [w, h][along]);
                    [from, from + long]
                };
                let onward = ends(choices[to])[0] > ends(choices[from])[0];
                let mut last = ends(before);
                for frame in 0..60 {
                    rig.frame(FRAME);
                    let now = ends(seen(&rig).2);
                    for (now, last) in now.into_iter().zip(last) {
                        // It grows as it is pressed, and swings a little where it stops.
                        let on = if onward { now - last } else { last - now };
                        assert!(
                            on > -3.0 && on < 100.0,
                            "{kind:?} in {room}, {backward}, {from} to {to}: {last} to {now} at {frame}"
                        );
                    }
                    last = now;
                }
                rig.rest();
                let (marker, on) = (ends(seen(&rig).2), ends(choices[to]));
                assert!((marker[0] - on[0]).abs() < 1.1 && (marker[1] - on[1]).abs() < 1.1);
            }
        }
    }
}
