//! Quick actions, by the keyboard and by the pointer.

use rune::{Key, Mods};
use sung_model::Command;
use sung_testkit::State;

use crate::rig::{NARROW, Rig, WIDE};

const KEYS: Mods = Mods {
    ctrl: true,
    shift: true,
    ..Mods::NONE
};

fn open(rig: &mut Rig) {
    rig.chord(Key::Command('p'), KEYS);
    rig.wait(0.5);
    assert!(rig.has("find action"));
    assert_eq!(rig.focus().as_deref(), Some("find action"));
    rig.asked();
}

/// The rows from the top, by their keys.
fn rows(rig: &mut Rig) -> Vec<String> {
    let mut rows: Vec<_> = rig
        .elements()
        .into_iter()
        .filter(|el| el.role == "option" && !el.exiting)
        .map(|el| (el.rect[1], el.key.unwrap_or_default()))
        .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    rows.into_iter().map(|(_, key)| key).collect()
}

#[test]
fn a_few_letters_and_enter_do_it() {
    for screen in [WIDE, NARROW] {
        for (typed, asked) in [
            ("next", Some(Command::Next)),
            ("PREV", Some(Command::Previous)),
            ("song  next", Some(Command::Next)),
            ("no such thing", None),
        ] {
            let mut rig = Rig::new(State::Playing, screen);
            open(&mut rig);
            rig.typed(typed);
            rig.wait(0.1);
            rig.key(Key::Enter);
            rig.wait(0.5);
            assert_eq!(rig.asked(), Vec::from_iter(asked.clone()), "{typed}");
            assert_eq!(rig.has("find action"), asked.is_none(), "{typed}");
        }
    }
}

/// The arrows go through what was found and stop at its ends; other words begin again.
#[test]
fn the_arrows_choose_and_the_field_keeps_the_keyboard() {
    let mut rig = Rig::new(State::Playing, WIDE);
    open(&mut rig);
    rig.key(Key::Up);
    rig.key(Key::Down);
    rig.key(Key::Down);
    assert_eq!(rows(&mut rig)[2], "act previous");
    assert_eq!(rig.focus().as_deref(), Some("find action"));
    rig.key(Key::Enter);
    rig.wait(0.1);
    assert_eq!(rig.asked(), [Command::Previous]);
    open(&mut rig);
    for _ in 0..200 {
        rig.key(Key::Down);
    }
    rig.wait(0.5);
    let last = rows(&mut rig).pop().unwrap();
    let [_, y, _, high] = rig.find(&last).rect;
    let [_, top, _, seen] = rig.find("found actions").rect;
    assert!(
        y >= top && y + high <= top + seen + 0.5,
        "{last}: {y} {high} in {top} {seen}"
    );
    rig.typed("next song");
    rig.wait(0.1);
    rig.key(Key::Enter);
    rig.wait(0.1);
    assert_eq!(rig.asked(), [Command::Next]);
}

/// What begins with the words comes before what only has them, and a playlist is opened.
#[test]
fn a_playlist_is_found_by_its_name() {
    let mut rig = Rig::new(State::Playing, WIDE);
    let title = sung_testkit::collection(sung_model::CollectionKind::Playlist, 0).title;
    open(&mut rig);
    rig.typed(&title);
    rig.wait(0.2);
    let rows = rows(&mut rig);
    assert_eq!(rows.len(), 1, "{rows:?}");
    rig.click(&rows[0]);
    rig.wait(1.0);
    assert!(!rig.has("find action"));
    assert!(rig.says(&title) && rig.has("back"));
}

/// There is no bar with a button before the first song, but there is Play here, and its key.
#[test]
fn with_an_empty_queue_it_can_still_be_asked_to_play() {
    let mut rig = Rig::new(State::Idle, WIDE);
    assert!(!rig.has("bar play"));
    rig.key(Key::Text(" ".into()));
    assert_eq!(rig.asked(), [Command::Toggle]);
    open(&mut rig);
    rig.typed("play");
    rig.wait(0.1);
    assert_eq!(rows(&mut rig)[0], "act play");
    rig.click("act play");
    rig.wait(0.5);
    assert_eq!(rig.asked(), [Command::Toggle]);
    assert!(!rig.has("find action"));
}

/// Nothing is listed that leads nowhere now.
#[test]
fn what_cannot_be_done_is_not_listed() {
    let mut rig = Rig::new(State::Empty, WIDE);
    open(&mut rig);
    let rows = rows(&mut rig);
    assert!(rows.contains(&"act settings".to_owned()));
    for key in ["act play", "act next", "act like", "act full"] {
        assert!(!rows.contains(&key.to_owned()), "{key}");
    }
    assert!(!rows.iter().any(|row| row.starts_with("act Stage")));
    // These are there with or without a song.
    for key in ["act Weather: Snow", "act Mini player: Strip"] {
        assert!(rows.contains(&key.to_owned()), "{key}");
    }
}

/// The dialog is gone by the time the page is left, and what had the keyboard before it is not.
#[test]
fn a_page_opened_here_leads_back_to_where_the_keyboard_was() {
    let mut rig = Rig::new(State::Playing, WIDE);
    for _ in 0..4 {
        rig.key(Key::Tab);
    }
    let before = rig.focus();
    assert!(before.is_some());
    open(&mut rig);
    rig.typed("settings");
    rig.wait(0.1);
    rig.key(Key::Enter);
    rig.wait(0.5);
    assert_eq!(rig.focus().as_deref(), Some("back"));
    rig.key(Key::Escape);
    rig.wait(0.5);
    assert_eq!(rig.focus(), before);
}
