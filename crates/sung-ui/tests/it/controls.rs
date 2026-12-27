//! Buttons, choices and rows.

use rune::{El, Key, col};
use sung_assets::HEART;
use sung_theme::Theme;
use sung_ui::{
    Button, IconButton, Inks, Item, Look, Row, menu, menu_height, menu_height_in, segmented,
};

use crate::rig::{Rig, State};

fn buttons(_: &State, t: &Theme) -> El {
    col()
        .child(
            Button::new(t, "copy", "Copy", Look::Filled)
                .build()
                .on_press(|state: &mut State| state.said.push("copy".into())),
        )
        .child(
            IconButton::new(t, "like", &HEART, "Like")
                .build()
                .on_press(|state: &mut State| state.said.push("like".into())),
        )
        .child(
            IconButton::new(t, "off", &HEART, "Cannot")
                .enabled(false)
                .build(),
        )
}

#[test]
fn buttons_answer_to_pointer_and_keys_and_are_large_enough() {
    let mut rig = Rig::new(buttons);
    rig.click("copy");
    rig.key(Key::Tab);
    assert_eq!(rig.focus().as_deref(), Some("like"));
    rig.key(Key::Enter);
    rig.key(Key::Text(" ".into()));
    assert_eq!(rig.said(), ["copy", "like", "like"]);
    for key in ["copy", "like", "off"] {
        let [_, _, w, h] = rig.find(key).rect;
        assert!(w >= 48.0 && h >= 48.0, "{key} is {w} by {h}");
    }
}

#[test]
fn a_disabled_button_says_so_and_is_passed_over() {
    let mut rig = Rig::new(buttons);
    assert!(rig.find("off").disabled);
    for _ in 0..4 {
        rig.key(Key::Tab);
        assert_ne!(rig.focus().as_deref(), Some("off"));
    }
}

fn choice(_: &State, t: &Theme) -> El {
    segmented(
        t,
        "theme",
        "Theme",
        &["System", "Light", "Dark"],
        1,
        |el, i| el.on_press(move |state: &mut State| state.said.push(i.to_string())),
    )
}

#[test]
fn a_choice_is_picked_by_pointer_and_by_arrows() {
    let mut rig = Rig::new(choice);
    rig.click("theme/2");
    assert_eq!(rig.said(), ["2"]);
    rig.key(Key::Left);
    rig.key(Key::Enter);
    assert_eq!(rig.said().last().map(String::as_str), Some("1"));
}

fn lines(_: &State, t: &Theme) -> El {
    let items = vec![
        Item::new("one", &HEART, "One"),
        Item::new("two", &HEART, "Two").enabled(false),
        Item::new("three", &HEART, "Three"),
    ];
    menu(&inks(t), "menu", "Song", items, 48.0, |el, i| {
        el.on_press(move |state: &mut State| state.said.push(i.to_string()))
    })
}

fn inks(t: &Theme) -> Inks {
    Inks {
        full: t.on_surface,
        quiet: t.on_surface_variant,
        line: t.outline_variant,
        hover: t.surface_container,
        press: t.surface_container_high,
        chosen: (t.secondary_container, t.on_secondary_container),
        shows_focus: false,
    }
}

#[test]
fn a_menu_is_as_high_as_it_says() {
    fn items() -> Vec<Item> {
        vec![
            Item::new("one", &HEART, "One"),
            Item::new("two", &HEART, "Two").apart(),
            Item::new("three", &HEART, "Three").apart(),
        ]
    }
    let rig = Rig::new(|_, t| menu(&inks(t), "menu", "Song", items(), 48.0, |el, _| el));
    let high = rig.find("menu").rect[3];
    assert!((high - menu_height(&items(), 48.0)).abs() < 0.01, "{high}");
}

/// Without a cut line there is nothing to say that a menu goes on.
#[test]
fn a_menu_without_room_ends_in_a_line() {
    let lines: Vec<Item> = (0..6)
        .map(|i| Item::new(format!("{i}"), &HEART, "Line"))
        .collect();
    let whole = menu_height(&lines, 48.0);
    assert_eq!(menu_height_in(&lines, 48.0, whole), whole);
    let around = 0.5 * (whole - 6.0 * 48.0);
    for room in [100.0, 120.0, 150.0, 200.0, whole - 1.0] {
        let high = menu_height_in(&lines, 48.0, room);
        assert!(high <= room && high > room - 48.0, "{high} of {room}");
        assert_eq!((high - around).rem_euclid(48.0), 36.0, "{high} of {room}");
    }
    assert_eq!(menu_height_in(&lines, 48.0, 10.0), 10.0);
}

#[test]
fn arrows_in_a_menu_pass_over_what_cannot_be_used() {
    let mut rig = Rig::new(lines);
    rig.key(Key::Tab);
    assert_eq!(rig.focus().as_deref(), Some("one"));
    rig.key(Key::Down);
    assert_eq!(rig.focus().as_deref(), Some("three"));
    rig.click("two");
    assert_eq!(rig.said(), Vec::<String>::new());
}

fn row(_: &State, t: &Theme) -> El {
    Row::new(
        t,
        "row",
        "A title that is far longer than the room there is for it, so it is cut",
    )
    .detail("Somebody")
    .trailing(
        IconButton::new(t, "row/like", &HEART, "Like")
            .build()
            .on_press(|state: &mut State| state.said.push("like".into())),
    )
    .build()
    .w(240.0)
    .on_press(|state: &mut State| state.said.push("row".into()))
}

#[test]
fn the_button_in_a_row_is_not_the_row() {
    let mut rig = Rig::new(row);
    rig.click("row/like");
    assert_eq!(rig.said(), ["like"]);
    rig.drag("row", 0.2, 0.2);
    assert_eq!(rig.said(), ["row"]);
    let [x, _, w, _] = rig.find("row").rect;
    let button = rig.find("row/like").rect;
    assert!(
        button[0] + button[2] <= x + w + 12.0,
        "a long title pushes it out"
    );
}

fn press_down(rig: &mut Rig, key: &str) -> Vec<rune::ElementInfo> {
    rig.press(key);
    rig.wait(0.4);
    rig.inside(key)
}

#[test]
fn a_held_button_tightens_its_corners_and_keeps_its_size() {
    for (key, corner) in [("copy", 8.0), ("like", 8.0)] {
        let mut rig = Rig::new(buttons);
        let square = |all: &[rune::ElementInfo]| {
            all.iter().any(|el| {
                (el.radius - corner).abs() < 0.01 && el.effective_fill.is_some_and(|c| c.a > 0.05)
            })
        };
        rig.wait(0.2);
        assert!(!square(&rig.inside(key)), "{key} rests as a pill");
        let held = press_down(&mut rig, key);
        assert!(square(&held), "{key} keeps its round ends");
        assert!(
            held.iter().all(|el| (el.scale - 1.0).abs() < 1e-4),
            "{key} shrinks"
        );
    }
}

fn chosen(high: bool) -> Theme {
    Theme::neutral(false, high)
}

fn plain_choices(_: &State, _: &Theme) -> El {
    choices(&chosen(false))
}

fn strong_choices(_: &State, _: &Theme) -> El {
    choices(&chosen(true))
}

fn choices(t: &Theme) -> El {
    col()
        .w(200.0)
        .child(
            IconButton::new(t, "shuffle", &HEART, "Shuffle")
                .on(true)
                .build(),
        )
        .child(sung_ui::bar_marker(t, 0, 1, 100.0))
        .child(sung_ui::rail_marker(t, 0.0, 80.0, false))
}

/// The strongest fill a control has against the white it stands on.
fn stands_out(rig: &Rig, key: &str) -> f32 {
    use sung_theme::contrast::{over, ratio};
    let page = Theme::neutral(false, false).surface;
    let all = rig.inside(key);
    // The dot under a glyph is a sign of its own.
    let fills = all.iter().filter(|el| el.rect[2] > 10.0);
    fills
        .filter_map(|el| el.effective_fill)
        .map(|fill| ratio(over(fill, page), page))
        .fold(1.0, f32::max)
}

#[test]
fn what_is_chosen_is_unmistakable_with_high_contrast() {
    for key in ["shuffle", "nav marker", "rail marker"] {
        let quiet = stands_out(&Rig::new(plain_choices), key);
        assert!((1.1..3.0).contains(&quiet), "{key}: {quiet}");
        let loud = stands_out(&Rig::new(strong_choices), key);
        assert!(loud >= sung_theme::contrast::TEXT, "{key}: {loud}");
    }
}
