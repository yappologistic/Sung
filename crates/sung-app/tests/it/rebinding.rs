//! The page of keys, and that what is chosen there holds everywhere.

use rune::{Key, Mods};
use sung_model::{Chord, Command, DeskChoice, Setting, Shortcut};
use sung_testkit::State;

use crate::rig::{CTRL, NARROW, Rig, Screen, WIDE};

fn text(letter: &str) -> Key {
    Key::Text(letter.to_owned())
}

fn chord(words: &str) -> Chord {
    words.parse().unwrap()
}

/// What the page asked for, done as the engine does it.
fn answer(rig: &mut Rig) -> Vec<DeskChoice> {
    let asked = rig.asked().into_iter().map(|command| match command {
        Command::Set(Setting::Desk(choice)) => choice,
        other => panic!("{other:?}"),
    });
    let asked: Vec<DeskChoice> = asked.collect();
    rig.engine.change(|now| {
        let mut settings = (*now.settings).clone();
        for choice in &asked {
            settings.apply(Setting::Desk(choice.clone()));
        }
        now.settings = settings.into();
    });
    rig.wait(0.3);
    asked
}

fn choose(rig: &mut Rig, shortcut: Shortcut, words: &[&str]) {
    rig.engine.change(|now| {
        let mut settings = (*now.settings).clone();
        let chords = words.iter().map(|words| chord(words)).collect();
        settings.apply(Setting::Desk(DeskChoice::Keys(shortcut, chords)));
        now.settings = settings.into();
    });
    rig.wait(0.1);
}

#[test]
fn a_row_listens_and_takes_the_key_that_is_pressed() {
    let mut rig = Rig::named("keys", WIDE);
    rig.asked();
    rig.click("key next");
    rig.wait(0.2);
    assert!(rig.says("Press the keys"));
    // It is for the row, and does not do what it does elsewhere.
    rig.key(text("n"));
    let asked = answer(&mut rig);
    assert_eq!(asked, [DeskChoice::Keys(Shortcut::Next, vec![chord("N")])]);
    assert!(!rig.says("Press the keys") && rig.says("N"));
    // From then on it is the key, and the old one is none.
    rig.key(Key::Escape);
    rig.wait(0.5);
    assert!(!rig.has("dialog"));
    rig.key(text("n"));
    assert_eq!(rig.asked(), [Command::Next]);
    rig.ctrl(Key::Right);
    assert_eq!(rig.asked(), []);
}

#[test]
fn a_key_that_another_has_is_told_and_can_be_taken_over() {
    let mut rig = Rig::named("keys", WIDE);
    rig.click("key next");
    rig.asked();
    rig.ctrl(Key::Command('l'));
    assert_eq!(rig.asked(), []);
    assert!(rig.says(&format!("{} is the key for “Queue”", chord("Ctrl+L"))));
    rig.wait(0.3);
    rig.click("take key");
    answer(&mut rig);
    rig.key(Key::Escape);
    rig.wait(0.5);
    rig.ctrl(Key::Command('l'));
    assert_eq!(rig.asked(), [Command::Next]);
    rig.wait(0.5);
    assert!(!rig.has("side"));
}

#[test]
fn a_second_key_stands_beside_the_first_and_either_goes_again() {
    // High enough for the row and what opens under it.
    let mut rig = Rig::named("keys", Screen::new(1200.0, 1100.0));
    rig.click("key mute");
    rig.wait(0.3);
    rig.click("key place 1");
    rig.key(Key::Function(5));
    answer(&mut rig);
    assert!(rig.says("M") && rig.says("F5"));
    rig.click("key mute");
    rig.wait(0.3);
    rig.key(Key::Backspace);
    let both = answer(&mut rig);
    assert_eq!(both, [DeskChoice::Keys(Shortcut::Mute, vec![chord("F5")])]);
    rig.click("key mute");
    rig.wait(0.3);
    rig.click("usual key");
    assert_eq!(
        answer(&mut rig),
        [DeskChoice::UsualKeys(Some(Shortcut::Mute))]
    );
    assert!(!rig.says("F5") && !rig.has("usual keys"));
}

#[test]
fn what_the_desktop_and_a_text_field_need_is_refused() {
    let mut rig = Rig::named("keys", WIDE);
    rig.click("key next");
    rig.asked();
    let ctrl_alt = Mods { alt: true, ..CTRL };
    // The key of the system, which on a Mac is Ctrl.
    let is_mac = cfg!(target_os = "macos");
    let logo = Mods {
        logo: !is_mac,
        ctrl: is_mac,
        ..Mods::default()
    };
    for (key, mods, told) in [
        (
            Key::Command('t'),
            ctrl_alt,
            "The desktop may keep that for itself",
        ),
        (text("k"), logo, "The desktop may keep that for itself"),
        (Key::Command('v'), CTRL, "That is needed for writing"),
        (
            text("5"),
            Mods::default(),
            "That does something else already",
        ),
        (Key::Home, Mods::default(), "That key cannot be used"),
    ] {
        rig.chord(key, mods);
        assert!(rig.says(told), "{told}");
    }
    assert_eq!(rig.asked(), []);
    // Escape stops the listening first and closes the page after that.
    rig.key(Key::Escape);
    rig.wait(0.5);
    assert!(rig.has("dialog") && !rig.says("Press the keys"));
    rig.key(Key::Escape);
    rig.wait(0.5);
    assert!(!rig.has("dialog"));
}

/// With the keyboard alone: down to a row, into it, to its buttons and out.
#[test]
fn a_key_is_chosen_with_the_keyboard_alone() {
    let mut rig = Rig::new(State::Playing, NARROW);
    rig.key(Key::Function(1));
    rig.wait(0.5);
    for _ in 0..80 {
        if rig.focus().as_deref() == Some("key like") {
            break;
        }
        rig.key(Key::Tab);
    }
    assert_eq!(rig.focus().as_deref(), Some("key like"));
    rig.asked();
    rig.key(Key::Enter);
    rig.wait(0.3);
    rig.chord(
        Key::Text("L".to_owned()),
        Mods {
            shift: true,
            ..Mods::default()
        },
    );
    let asked = answer(&mut rig);
    assert_eq!(
        asked,
        [DeskChoice::Keys(Shortcut::Like, vec![chord("Shift+L")])]
    );
    assert_eq!(rig.focus().as_deref(), Some("key like"));
    // While it listens Tab still leads round, here to what takes the key from another.
    rig.key(Key::Enter);
    rig.wait(0.3);
    rig.key(text("m"));
    for _ in 0..8 {
        if rig.focus().as_deref() == Some("take key") {
            break;
        }
        rig.key(Key::Tab);
    }
    rig.key(Key::Enter);
    assert_eq!(
        answer(&mut rig),
        [DeskChoice::Keys(Shortcut::Like, vec![chord("M")])]
    );
}

#[test]
fn every_place_that_shows_a_key_shows_the_persons_own() {
    let mut rig = Rig::named("actions", WIDE);
    let usual = chord("Ctrl+Right").to_string();
    assert!(rig.says(&usual));
    choose(&mut rig, Shortcut::Next, &["F7"]);
    assert!(rig.says("F7") && !rig.says(&usual));
    choose(&mut rig, Shortcut::Next, &[]);
    assert!(!rig.says("F7"));
}

/// The keys of the mini player are the same, and those for what it does not show do nothing.
#[test]
fn the_mini_player_goes_by_them_too() {
    let mut rig = Rig::mini(State::Playing, false);
    choose(&mut rig, Shortcut::Next, &["Ctrl+N", "F7"]);
    rig.ctrl(Key::Command('n'));
    rig.key(Key::Function(7));
    assert_eq!(rig.asked(), [Command::Next, Command::Next]);
    rig.ctrl(Key::Right);
    rig.ctrl(Key::Command('l'));
    assert_eq!(rig.asked(), []);
}

/// Shift with a letter does what the letter does, until it has something of its own to do.
#[test]
fn shift_makes_another_key_of_a_letter_only_once_it_is_chosen() {
    let mut rig = Rig::new(State::Playing, WIDE);
    let shift = Mods {
        shift: true,
        ..Mods::default()
    };
    rig.chord(text("M"), shift);
    assert_eq!(rig.asked(), [Command::Mute(true)]);
    choose(&mut rig, Shortcut::Next, &["Shift+M"]);
    rig.chord(text("M"), shift);
    assert_eq!(rig.asked(), [Command::Next]);
    rig.key(text("m"));
    assert_eq!(rig.asked(), [Command::Mute(true)]);
}

#[test]
fn settings_lead_to_the_page() {
    let mut rig = Rig::named("settings", WIDE);
    rig.key(text("?"));
    rig.wait(0.5);
    assert!(rig.has("key next"));
}
