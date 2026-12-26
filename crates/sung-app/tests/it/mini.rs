//! The mini player: what it shows, what its keys do, and that nothing in it lies on anything.

use std::time::{Duration, Instant};

use rune::Key;
use sung_model::Command;

use crate::rig::{FRAME, MINI, Rig, WIDE};
use sung_testkit::State;

const CONTROLS: [&str; 8] = [
    "mini cover",
    "mini large",
    "bar like",
    "bar previous",
    "bar play",
    "bar next",
    "bar mute",
    "bar seek",
];

#[test]
fn everything_has_its_place_in_it() {
    let mut rig = Rig::mini(State::Playing, false);
    let places = CONTROLS.map(|name| (name, rig.find(name).rect));
    for (i, (name, [x, y, w, h])) in places.iter().enumerate() {
        assert!(*x >= 0.0 && *y >= 0.0, "{name} at {x} {y}");
        assert!(x + w <= MINI.0 && y + h <= MINI.1, "{name} {x} {y} {w} {h}");
        for (other, [ox, oy, ow, oh]) in &places[i + 1..] {
            let wide = (x + w).min(ox + ow) - x.max(*ox);
            let high = (y + h).min(oy + oh) - y.max(*oy);
            // The glyph of the slider's handle stands in the middle of its target.
            assert!(
                wide <= 0.5 || high <= 4.0,
                "{name} on {other}: {wide} by {high}"
            );
        }
    }
}

#[test]
fn its_buttons_and_keys_ask_for_the_music() {
    let mut rig = Rig::mini(State::Playing, false);
    rig.asked();
    rig.click("bar play");
    rig.typed(" ");
    rig.click("bar next");
    rig.ctrl(Key::Left);
    assert_eq!(
        rig.asked(),
        [
            Command::Toggle,
            Command::Toggle,
            Command::Next,
            Command::Previous
        ]
    );
    // What belongs to the large window does nothing in this one.
    for letter in ['k', 'l', 'y', '3', ','] {
        rig.ctrl(Key::Command(letter));
    }
    rig.typed("/");
    assert_eq!(rig.asked(), []);
    assert!(rig.has("mini cover") && !rig.has("dialog"));
}

#[test]
fn it_takes_the_place_of_the_window_and_gives_it_back() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.ctrl(Key::Command('m'));
    assert!(rig.runtime().state.is_mini());
    // From the menu of the song that is on, too.
    let mut rig = Rig::named("song-menu-playing", WIDE);
    rig.click("menu view");
    rig.wait(0.5);
    rig.click("menu mini");
    assert!(rig.runtime().state.is_mini());
    for key in [Key::Escape, Key::Command('m')] {
        let mut rig = Rig::mini(State::Playing, true);
        if key == Key::Escape {
            rig.key(key);
        } else {
            rig.ctrl(key);
        }
        assert!(!rig.runtime().state.is_mini());
    }
}

/// The colours of the cover come when they have been worked out, on another thread. They lie under
/// everything, and nothing makes way for them.
#[test]
fn nothing_moves_when_the_colours_of_the_cover_come() {
    let mut rig = Rig::mini_opening(State::Playing, false);
    rig.runtime().frame(0.0);
    let washed = |rig: &mut Rig| rig.keys().iter().any(|key| key.starts_with("wash "));
    assert!(
        !washed(&mut rig),
        "they were there before they were asked for"
    );
    let places = |rig: &mut Rig| CONTROLS.map(|name| (name, rig.find(name).rect));
    let before = places(&mut rig);
    let begin = Instant::now();
    while !washed(&mut rig) {
        assert!(begin.elapsed() < Duration::from_secs(20), "they never come");
        std::thread::park_timeout(Duration::from_millis(2));
        rig.wait(FRAME);
        assert_eq!(places(&mut rig), before);
    }
    for _ in 0..30 {
        rig.wait(FRAME);
        assert_eq!(places(&mut rig), before);
    }
}

/// What is not remembered is said here too, since it can be on for days.
#[test]
fn private_listening_is_seen_in_it() {
    let mut rig = Rig::mini(State::Playing, false);
    assert!(!rig.has("private"));
    rig.engine.change(|now| {
        let mut player = (*now.player).clone();
        player.private = true;
        now.player = player.into();
    });
    rig.wait(0.1);
    let [x, y, w, h] = rig.find("private").rect;
    assert!(w > 0.0 && x + w < MINI.0 && y + h < MINI.1);
}

/// The large window is hidden meanwhile and does not look at the clock.
#[test]
fn its_time_goes_on_while_a_song_plays() {
    let mut rig = Rig::mini(State::Playing, false);
    let wake = rig.runtime().next_wake();
    assert!(
        wake.is_some_and(|wake| wake <= Duration::from_secs(1)),
        "{wake:?}"
    );
    // Nothing to look at when it stands still, once the fonts are ready.
    let mut rig = Rig::mini(State::Paused, false);
    rig.rest(10.0);
    assert_eq!(rig.runtime().next_wake(), None);
}

#[test]
fn nothing_playing_says_so() {
    let mut rig = Rig::mini(State::Empty, false);
    assert!(
        rig.elements()
            .iter()
            .any(|e| e.text.as_deref() == Some("Nothing is playing"))
    );
}
