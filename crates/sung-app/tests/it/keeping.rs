//! What happens when the window is closed.

use std::sync::Arc;

use rune::Key;
use sung_model::{Command, DeskChoice, Setting};
use sung_testkit::State;

use crate::rig::{FRAME, MINI_KEYS, NARROW, Rig, TALL, WIDE};

fn choose(rig: &mut Rig, choices: &[DeskChoice]) {
    rig.engine.change(|now| {
        let mut settings = (*now.settings).clone();
        for choice in choices {
            settings.apply(Setting::Desk(choice.clone()));
        }
        now.settings = settings.into();
    });
    rig.wait(0.1);
}

fn closes(rig: &mut Rig) -> bool {
    let may = rig.runtime().state.may_close();
    rig.wait(0.5);
    may
}

#[test]
fn it_goes_on_only_when_that_was_chosen_and_music_plays() {
    // On a Mac a closed window ends no program.
    let is_mac = cfg!(target_os = "macos");
    for (state, goes_on) in [
        (State::Playing, true),
        (State::Buffering, true),
        (State::Paused, is_mac),
        (State::Empty, is_mac),
    ] {
        let mut rig = Rig::new(state, WIDE);
        choose(&mut rig, &[DeskChoice::Background(false)]);
        assert!(closes(&mut rig) && !rig.runtime().state.stays());
        choose(&mut rig, &[DeskChoice::Background(true)]);
        assert!(closes(&mut rig), "{state:?}");
        assert_eq!(rig.runtime().state.stays(), goes_on, "{state:?}");
    }
}

#[test]
fn it_asks_first_only_while_closing_would_stop_the_music() {
    let mut rig = Rig::new(State::Playing, NARROW);
    choose(
        &mut rig,
        &[DeskChoice::Background(false), DeskChoice::AskClosing(true)],
    );
    assert!(!closes(&mut rig));
    assert!(rig.has("dialog") && rig.says("Close Sung?"));
    // The button that changes nothing has the keyboard.
    assert_eq!(rig.focus().as_deref(), Some("cancel"));
    rig.key(Key::Enter);
    rig.wait(0.5);
    assert!(!rig.has("dialog"));
    // The key for it asks as well.
    rig.ctrl(Key::Command('q'));
    rig.wait(0.5);
    assert!(rig.has("dialog"));
    rig.key(Key::Escape);
    rig.wait(0.5);
    // With the music going on there is nothing to lose.
    choose(&mut rig, &[DeskChoice::Background(true)]);
    assert!(closes(&mut rig) && !rig.has("dialog"));
    // But the key ends it all the same.
    rig.ctrl(Key::Command('q'));
    rig.wait(0.5);
    assert!(rig.has("dialog"));

    let mut rig = Rig::new(State::Paused, WIDE);
    choose(&mut rig, &[DeskChoice::AskClosing(true)]);
    assert!(closes(&mut rig) && !rig.has("dialog"));
}

#[test]
fn both_are_chosen_in_settings() {
    let mut rig = Rig::named("settings", WIDE);
    rig.click("section Desktop");
    rig.rest(1.5);
    for (title, choice) in [
        (
            "Keep playing when the window is closed",
            DeskChoice::Background(true),
        ),
        (
            "Ask before closing while music plays",
            DeskChoice::AskClosing(true),
        ),
    ] {
        let key = format!("set {title}");
        if choice == DeskChoice::Background(true) {
            choose(&mut rig, &[DeskChoice::Background(false)]);
        }
        assert_eq!(rig.is_on(&key), Some(false));
        rig.asked();
        rig.click(&key);
        assert_eq!(rig.asked(), [Command::Set(Setting::Desk(choice.clone()))]);
        choose(&mut rig, &[choice]);
        assert_eq!(rig.is_on(&key), Some(true));
    }
}

/// Everything that was let go of with the window is there again when it is.
#[test]
fn a_window_that_comes_back_is_as_it_was() {
    let mut rig = Rig::named("album", WIDE);
    let mut keys = rig.keys();
    rig.runtime().state.rest();
    rig.wait(1.0);
    let mut again = rig.keys();
    keys.sort();
    again.sort();
    assert_eq!(keys, again);
}

/// All the settings of the desktop in sight.
fn settings() -> Rig {
    let mut rig = Rig::new(State::Playing, TALL);
    rig.ctrl(Key::Command(','));
    rig.wait(1.0);
    rig.asked();
    rig
}

fn set(choice: DeskChoice) -> Command {
    Command::Set(Setting::Desk(choice))
}

#[test]
fn settings_of_earlier_are_gone_back_to() {
    // At the very first start there are none.
    let mut rig = settings();
    rig.engine.change(|now| now.kept_settings = [].into());
    rig.wait(0.1);
    assert!(!rig.offers("show earlier"));
    // 3 February and 1 July 2026.
    let times = [1_782_900_000_000, 1_770_100_000_000];
    rig.engine.change(|now| now.kept_settings = times.into());
    rig.wait(0.1);
    rig.click("show earlier");
    rig.wait(0.5);
    let words = |rig: &mut Rig, key: &str| rig.find(key).label.unwrap_or_default();
    assert!(words(&mut rig, "earlier 0").contains("July 2026, "));
    assert!(words(&mut rig, "earlier 1").contains("February 2026, "));
    // The keyboard is on the button that changes nothing.
    assert_eq!(rig.focus().as_deref(), Some("cancel"));
    rig.click("earlier 1");
    assert_eq!(rig.asked(), [Command::SettingsOf(times[1])]);
    rig.wait(0.5);
    assert!(!rig.has("dialog"));
}

#[test]
fn all_settings_go_back_after_a_question() {
    let mut rig = settings();
    // With every option as usual there is nothing to do.
    rig.engine.change(|now| now.settings = Arc::default());
    rig.wait(0.1);
    assert!(!rig.offers("usual settings"));
    choose(&mut rig, &[DeskChoice::Awake(true)]);
    rig.wait(0.1);
    rig.click("usual settings");
    rig.wait(0.5);
    // The keyboard is on the button that changes nothing.
    assert_eq!(rig.focus().as_deref(), Some("cancel"));
    rig.key(Key::Enter);
    rig.wait(0.5);
    assert!(rig.asked().is_empty() && !rig.has("dialog"));
    rig.click("usual settings");
    rig.wait(0.5);
    rig.click("yes");
    assert_eq!(rig.asked(), [Command::UsualSettings]);
}

#[test]
fn an_export_leaves_the_settings_out_if_that_is_wished_for() {
    let mut rig = settings();
    let with = "Likes, playlists, pins and settings in one file";
    assert!(rig.says(with));
    rig.click("set Export settings with the library");
    assert_eq!(rig.asked(), [set(DeskChoice::BareExport(true))]);
    choose(&mut rig, &[DeskChoice::BareExport(true)]);
    assert!(!rig.says(with));
}

#[test]
fn a_proxy_is_typed_corrected_and_taken_away() {
    let mut rig = settings();
    rig.click("change proxy");
    rig.wait(0.5);
    assert_eq!(rig.focus().as_deref(), Some("proxy"));
    rig.typed("ftp://10.0.0.2");
    rig.key(Key::Enter);
    rig.wait(0.5);
    assert!(rig.has("dialog") && rig.find("save proxy").disabled);
    assert_eq!(rig.asked(), []);
    rig.key(Key::Escape);
    rig.wait(0.5);
    rig.click("change proxy");
    rig.wait(0.5);
    rig.typed("socks5://ann:a-secret@10.0.0.2");
    rig.click("save proxy");
    let way = DeskChoice::Proxy(Some("socks5://ann:a-secret@10.0.0.2:1080".into()));
    assert_eq!(rig.asked(), [set(way.clone())]);
    choose(&mut rig, &[way]);
    rig.wait(0.5);
    // Without the password, for whoever looks over a shoulder.
    assert!(rig.says("socks5://10.0.0.2:1080 for every request"));
    rig.click("change proxy");
    rig.wait(0.5);
    rig.ctrl(Key::Command('a'));
    rig.key(Key::Backspace);
    rig.key(Key::Enter);
    assert_eq!(rig.asked(), [set(DeskChoice::Proxy(None))]);
    // One that was written by hand and is none, with what may be a password.
    choose(&mut rig, &[DeskChoice::Proxy(Some("ann:a-secret".into()))]);
    rig.wait(0.5);
    assert!(rig.says("This is no address, so nothing is asked of the internet"));
    assert!(!rig.says("a-secret"));
}

/// What Rune loses when a hidden window is drawn again comes back with elements that are there for
/// one drawing. In the desktop the buttons at the top were gone without them, once the lyrics had
/// been opened and the window closed. Rune itself cannot show that here: built for tests, it stops
/// at the numbers that do not fit.
#[test]
fn a_window_that_was_hidden_is_drawn_with_room_for_what_stayed_behind() {
    let mut rig = Rig::new(State::Playing, WIDE);
    let usual = rig.runtime().core().tree.live_len();
    // One that only had nothing to draw has lost nothing.
    assert!(!rig.runtime().state.rested());
    rig.runtime().invalidate();
    rig.runtime().frame(FRAME);
    assert!(!rig.has("returned"));

    rig.chord(Key::Command('m'), MINI_KEYS);
    rig.runtime().state.rested();
    rig.runtime().invalidate();
    let mut most = 0;
    for _ in 0..3 {
        rig.runtime().frame(FRAME);
        most = most.max(rig.runtime().core().tree.live_len());
    }
    assert!(most > 2 * usual, "{most} elements, {usual} before");
    rig.wait(0.5);
    let left = rig.runtime().core().tree.live_len();
    assert!(
        !rig.has("returned") && left < usual + 50,
        "{left} of {usual}"
    );
}
