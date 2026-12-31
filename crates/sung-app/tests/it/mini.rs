//! The mini player: what it shows, what its keys do, and that nothing in it lies on anything.

use std::sync::Arc;
use std::time::{Duration, Instant};

use rune::Key;
use sung_model::{Command, Loadable, MiniShape, Setting, Settings, Staged};
use sung_theme::metrics;

use crate::rig::{FRAME, MINI, MINI_KEYS, Rig, WIDE};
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
    rig.chord(Key::Command('m'), MINI_KEYS);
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
            rig.chord(key, MINI_KEYS);
        }
        assert!(!rig.runtime().state.is_mini());
    }
}

/// The large window has the keyboard until the desktop has hidden it. A second press that came to it
/// closed it, and Sung with it.
#[test]
fn pressing_the_key_twice_at_once_leaves_the_window_open() {
    let mut rig = Rig::new(State::Paused, WIDE);
    rig.chord(Key::Command('m'), MINI_KEYS);
    rig.chord(Key::Command('m'), MINI_KEYS);
    assert!(!rig.runtime().state.is_mini());
    let asked = rig.runtime().take_shell_request();
    assert!(asked.is_none(), "the window is to {asked:?}");
    // The small one is still going, and Rune opens no second one beside it: nothing would be left.
    rig.chord(Key::Command('m'), MINI_KEYS);
    assert!(!rig.runtime().state.is_mini());
}

/// The mini player is there for a moment after it was told to go, and a double click or a second
/// Escape brought it back.
#[test]
fn asking_twice_for_the_large_window_brings_it_once() {
    let mut rig = Rig::mini(State::Playing, true);
    rig.key(Key::Escape);
    rig.key(Key::Escape);
    assert!(!rig.runtime().state.is_mini());
    for shape in [MiniShape::Card, MiniShape::Square, MiniShape::Strip] {
        let mut rig = shaped(shape);
        rig.click("mini large");
        rig.click("mini large");
        assert!(!rig.runtime().state.is_mini(), "{shape:?}");
    }
}

/// The colours of the cover come when they have been worked out, on another thread. They lie under
/// everything, and nothing makes way for them.
#[test]
fn nothing_moves_when_the_colours_of_the_cover_come() {
    let washed = |rig: &mut Rig| rig.keys().iter().any(|key| key.starts_with("wash "));
    let open = |_| {
        let mut rig = Rig::mini_opening(State::Playing, false);
        rig.runtime().frame(0.0);
        rig
    };
    // Now and then the other thread is done within the first frame.
    let mut rig = (0..50)
        .map(open)
        .find_map(|mut rig| (!washed(&mut rig)).then_some(rig))
        .expect("they are there before they are asked for");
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

fn shaped(shape: MiniShape) -> Rig {
    let set: fn(&mut Settings) = match shape {
        MiniShape::Card => |now| now.stage.mini = MiniShape::Card,
        MiniShape::Square => |now| now.stage.mini = MiniShape::Square,
        MiniShape::Strip => |now| now.stage.mini = MiniShape::Strip,
        MiniShape::Words => |now| now.stage.mini = MiniShape::Words,
    };
    Rig::mini_with(set, size_of(shape))
}

fn size_of(shape: MiniShape) -> (f32, f32) {
    match shape {
        MiniShape::Card => metrics::MINI,
        MiniShape::Square => metrics::MINI_SQUARE,
        MiniShape::Strip => metrics::MINI_STRIP,
        MiniShape::Words => metrics::MINI_WORDS,
    }
}

/// Whatever shape it has, it plays, pauses and goes back, by hand and by key, and all of it is in
/// its window.
#[test]
fn every_shape_can_be_used() {
    for shape in MiniShape::ALL {
        let mut rig = shaped(*shape);
        let (wide, high) = size_of(*shape);
        for name in ["bar previous", "bar play", "bar next", "mini large"] {
            let [x, y, w, h] = rig.find(name).rect;
            let inside = x >= 0.0 && y >= 0.0 && x + w <= wide && y + h <= high;
            assert!(inside, "{name} in {shape:?}: {x} {y} {w} {h}");
        }
        rig.asked();
        rig.click("bar play");
        rig.typed(" ");
        assert_eq!(rig.asked(), [Command::Toggle, Command::Toggle]);
        rig.typed("s");
        let next = Command::Set(Setting::Stage(Staged::Mini(shape.next())));
        assert_eq!(rig.asked(), [next]);
        rig.click("mini large");
        assert!(!rig.runtime().state.is_mini());
    }
}

/// The words are as large as fits above the buttons. A title of two lines once ran on beneath them.
#[test]
fn the_words_end_above_the_buttons() {
    let mut rig = shaped(MiniShape::Words);
    for words in [1, 2, 4, 7, 10, 20, 60] {
        let title = vec!["Particular"; words].join(" ");
        let named = title.clone();
        rig.engine.change(move |now| {
            now.lyrics = Loadable::Ready(None).into();
            let player = Arc::make_mut(&mut now.player);
            let track = Arc::make_mut(player.track.as_mut().unwrap());
            track.title = named.into();
        });
        rig.wait(1.0);
        let row = rig.find("bar play").rect[1];
        let all = rig.elements();
        let [_, y, _, h] = all
            .iter()
            .find(|element| element.text.as_deref() == Some(&*title))
            .unwrap_or_else(|| panic!("no title of {words} words"))
            .rect;
        assert!(y >= 0.0 && y + h <= row, "{words}: {y} + {h}, over {row}");
    }
}

/// The buttons over a cover are out until the pointer has been there and gone, and again while it
/// is back.
#[test]
fn the_buttons_come_out_for_the_pointer() {
    for shape in [MiniShape::Square, MiniShape::Words] {
        let mut rig = shaped(shape);
        let out = |rig: &mut Rig| {
            rig.wait(0.8);
            rig.offers("bar play")
        };
        assert!(out(&mut rig), "{shape:?}");
        rig.runtime().pointer_move(50.0, 50.0);
        assert!(out(&mut rig));
        rig.runtime().pointer_leave();
        assert!(!out(&mut rig), "{shape:?}");
        // Whoever uses the keyboard finds them too.
        rig.key(Key::Tab);
        assert!(out(&mut rig), "{shape:?}");
    }
}

/// Its menu is the choice of shapes, and Escape closes that before it closes anything else.
#[test]
fn the_shape_is_chosen_with_the_other_button() {
    for (at, shape) in MiniShape::ALL.iter().enumerate() {
        let mut rig = shaped(*shape);
        rig.asked();
        rig.runtime().secondary_down(20.0, 20.0);
        rig.runtime().secondary_up(20.0, 20.0);
        rig.wait(0.6);
        assert_eq!(rig.is_on(&format!("mini shape/{at}")), Some(true));
        rig.key(Key::Escape);
        rig.wait(0.6);
        assert!(!rig.has("mini shapes") && rig.runtime().state.is_mini());
        rig.runtime().secondary_down(20.0, 20.0);
        rig.runtime().secondary_up(20.0, 20.0);
        rig.wait(0.6);
        rig.click("mini shape/2");
        let strip = Command::Set(Setting::Stage(Staged::Mini(MiniShape::Strip)));
        assert_eq!(rig.asked(), [strip]);
        rig.wait(0.6);
        assert!(!rig.has("mini shapes"));
    }
}

/// A size chosen in one shape is that one's alone.
#[test]
fn each_shape_keeps_its_own_size() {
    let mut rig = shaped(MiniShape::Square);
    rig.asked();
    rig.ctrl(Key::Command('+'));
    let asked = rig.asked();
    let [Command::Set(Setting::Stage(Staged::MiniSize(MiniShape::Square, percent)))] = asked[..]
    else {
        panic!("{asked:?}");
    };
    assert!(percent > 100);
    rig.ctrl(Key::Command('0'));
    let own = Staged::MiniSize(MiniShape::Square, 0);
    assert_eq!(rig.asked(), [Command::Set(Setting::Stage(own))]);
}

/// Another shape chosen while it is open is there at once, and so is the size that was last chosen
/// for that one.
#[test]
fn a_shape_comes_with_its_own_size() {
    let mut rig = shaped(MiniShape::Square);
    let stage = |rig: &mut Rig, choice: Staged| {
        rig.engine.change(|now| {
            Arc::make_mut(&mut now.settings).apply(Setting::Stage(choice));
        });
        rig.wait(0.5);
    };
    let drawn = |rig: &mut Rig| {
        let names = MiniShape::ALL.iter().map(|shape| shape.name());
        let name = names.into_iter().find(|name| rig.has(name));
        (name.unwrap(), rig.runtime().zoom())
    };
    stage(&mut rig, Staged::MiniSize(MiniShape::Strip, 150));
    assert_eq!(drawn(&mut rig), ("Square", 1.0));
    stage(&mut rig, Staged::Mini(MiniShape::Strip));
    assert_eq!(drawn(&mut rig), ("Strip", 1.5));
    stage(&mut rig, Staged::Mini(MiniShape::Words));
    assert_eq!(drawn(&mut rig), ("Words", 1.0));
}
