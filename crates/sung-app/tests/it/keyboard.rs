//! What the keys do.

use std::time::Duration;

use rune::{Key, Mods};
use sung_model::{CollectionKind, Command, Edit, PageRequest, Repeat, SearchFilter};
use sung_testkit::State;

use crate::rig::{FRAME, NARROW, Rig, Screen, WIDE};

fn alt() -> Mods {
    Mods {
        alt: true,
        ..Mods::default()
    }
}

fn shift() -> Mods {
    Mods {
        shift: true,
        ..Mods::default()
    }
}

fn text(letter: &str) -> Key {
    Key::Text(letter.to_owned())
}

#[test]
fn the_player_answers_from_anywhere() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.key(text(" "));
    assert_eq!(rig.asked(), [Command::Toggle]);
    rig.ctrl(Key::Right);
    assert_eq!(rig.asked(), [Command::Next]);
    rig.ctrl(Key::Left);
    assert_eq!(rig.asked(), [Command::Previous]);
    rig.key(text("m"));
    assert_eq!(rig.asked(), [Command::Mute(true)]);
    rig.ctrl(Key::Command('z'));
    assert_eq!(rig.asked(), [Command::Undo]);
    // The song is 228 seconds long and at 85.
    rig.key(Key::Right);
    assert_eq!(rig.asked(), [Command::Seek(Duration::from_secs(95))]);
    rig.key(text("5"));
    assert_eq!(rig.asked(), [Command::Seek(Duration::from_secs(114))]);
}

#[test]
fn return_and_space_press_the_button_in_focus() {
    let mut rig = Rig::new(State::Playing, WIDE);
    for _ in 0..80 {
        if rig.focus().as_deref() == Some("bar next") {
            break;
        }
        rig.key(Key::Tab);
    }
    assert_eq!(rig.focus().as_deref(), Some("bar next"));
    rig.key(Key::Enter);
    assert_eq!(rig.asked(), [Command::Next]);
    rig.key(text(" "));
    assert_eq!(rig.asked(), [Command::Next]);
}

#[test]
fn space_still_plays_after_a_click_on_something_else() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.click("bar next");
    assert_eq!(rig.asked(), [Command::Next]);
    rig.key(text(" "));
    assert_eq!(rig.asked(), [Command::Toggle]);
    rig.click("bar volume");
    rig.key(Key::Escape);
    rig.key(text(" "));
    assert_eq!(rig.asked(), [Command::Toggle]);
}

#[test]
fn seeking_builds_on_what_was_asked_and_stops_at_the_ends() {
    let mut rig = Rig::new(State::Paused, WIDE);
    for _ in 0..3 {
        rig.key(Key::Left);
    }
    let last = rig.asked().pop();
    assert_eq!(last, Some(Command::Seek(Duration::from_secs(55))));
    for _ in 0..30 {
        rig.key(Key::Left);
    }
    assert_eq!(rig.asked().pop(), Some(Command::Seek(Duration::ZERO)));
}

#[test]
fn the_volume_goes_by_twentieths() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.ctrl(Key::Up);
    rig.ctrl(Key::Up);
    let asked = rig.asked();
    let Some(Command::Volume(volume)) = asked.last() else {
        panic!("{asked:?}");
    };
    assert!((volume - 0.8).abs() < 0.001, "{volume}");
}

#[test]
fn typing_in_the_search_field_does_not_reach_the_player() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.key(text("/"));
    rig.wait(0.3);
    assert_eq!(rig.focus().as_deref(), Some("search"));
    rig.typed("m 5");
    assert_eq!(rig.asked(), []);
}

/// Each letter asks, online and in the music that is on this computer, and withdraws what the one
/// before it asked.
#[test]
fn a_search_follows_the_letters_and_ends_what_it_leaves_behind() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.ctrl(Key::Command('k'));
    rig.wait(0.3);
    rig.engine.forget();
    let search = |query: &str| {
        let online = PageRequest::Search {
            query: query.into(),
            filter: SearchFilter::All,
        };
        let own = PageRequest::Own {
            query: query.into(),
        };
        [online, own]
    };
    // What was opened and not closed.
    let open = |rig: &Rig| {
        let mut open: Vec<PageRequest> = Vec::new();
        for asked in rig.engine.asked().iter() {
            match asked {
                Command::Open(page) => open.push(page.clone()),
                Command::Close(page) => open.retain(|open| open != page),
                other => panic!("{other:?}"),
            }
        }
        open
    };
    let is_only = |open: &[PageRequest], wanted: &[PageRequest]| {
        open.len() == wanted.len() && wanted.iter().all(|page| open.contains(page))
    };
    rig.typed("glass");
    rig.wait(0.1);
    let first = search("glass");
    assert!(is_only(&open(&rig), &first), "{:?}", open(&rig));
    rig.typed("es");
    rig.wait(0.4);
    // The first answer stays on screen until the second is there.
    let both = [first, search("glasses")].concat();
    assert!(is_only(&open(&rig), &both), "{:?}", open(&rig));
    assert!(rig.has("top result"));
}

#[test]
fn escape_closes_one_thing_at_a_time() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.click("tile");
    rig.ctrl(Key::Command('l'));
    rig.key(Key::Function(11));
    rig.wait(0.6);
    assert!(rig.has("now playing") && rig.has("back"));
    rig.key(Key::Escape);
    rig.wait(0.6);
    assert!(!rig.has("now playing") && rig.has("side"));
    rig.key(Key::Escape);
    rig.wait(0.6);
    assert!(!rig.has("side") && rig.offers("back"));
    rig.key(Key::Escape);
    rig.wait(0.6);
    assert!(!rig.offers("back") && rig.has("tile"));
}

#[test]
fn going_back_returns_to_the_cover_that_led_away() {
    let mut rig = Rig::new(State::Playing, WIDE);
    for _ in 0..40 {
        rig.key(Key::Tab);
        if rig.focus().is_some_and(|key| key.starts_with("tile ")) {
            break;
        }
    }
    let from = rig.focus().unwrap();
    rig.key(Key::Enter);
    rig.wait(0.6);
    assert!(rig.offers("back"), "{from} opened nothing");
    rig.chord(Key::Left, alt());
    rig.wait(0.6);
    assert_eq!(rig.focus(), Some(from));
}

#[test]
fn tab_reaches_every_part_of_the_window_and_comes_round() {
    for screen in [WIDE, NARROW] {
        let mut rig = Rig::new(State::Playing, screen);
        let mut seen = Vec::new();
        for _ in 0..80 {
            rig.key(Key::Tab);
            let at = rig.focus().unwrap_or_default();
            if seen.first() == Some(&at) {
                break;
            }
            seen.push(at);
        }
        assert!(seen.len() < 80, "it never came round: {seen:?}");
        let reached = |name: &str| seen.iter().position(|key| key.starts_with(name));
        // Reading down a compact page folds the navigation.
        let nav = if screen.size.0 < 600.0 {
            "unfold"
        } else {
            "rail "
        };
        for part in [nav, "tile ", "player song", "bar play", "bar next"] {
            assert!(reached(part).is_some(), "{part} at {screen:?}: {seen:?}");
        }
        assert!(reached("tile ") < reached("player song"), "{seen:?}");
        // The volume is folded into the bar and cannot be used.
        assert_eq!(reached("bar mute"), None);
        assert_eq!(reached("bar volume level"), None);
    }
}

#[test]
fn a_page_over_the_window_keeps_the_keyboard() {
    let mut rig = Rig::named("playing", WIDE);
    for _ in 0..60 {
        rig.key(Key::Tab);
        let at = rig.focus().unwrap_or_default();
        assert!(
            !at.starts_with("rail") && !at.starts_with("tile") && !at.starts_with("bar "),
            "{at} is under the page"
        );
    }
}

#[test]
fn arrows_walk_a_list_and_enter_plays_from_there() {
    let mut rig = Rig::named("songs", WIDE);
    for _ in 0..40 {
        rig.key(Key::Tab);
        if rig.focus().is_some_and(|key| key.starts_with("song ")) {
            break;
        }
    }
    rig.asked();
    rig.key(Key::Down);
    rig.key(Key::Down);
    assert_eq!(rig.focus().as_deref(), Some("song youtube:song2"));
    rig.key(Key::Enter);
    let asked = rig.asked();
    let [
        Command::Play {
            tracks, start: 2, ..
        },
    ] = &asked[..]
    else {
        panic!("{asked:?}");
    };
    assert_eq!(tracks.len(), 31);
    rig.chord(
        Key::Enter,
        Mods {
            ctrl: true,
            ..Mods::default()
        },
    );
    assert!(
        matches!(&rig.asked()[..], [Command::Enqueue(songs)] if &*songs[0].id.0 == "youtube:song2")
    );
    rig.chord(Key::Enter, shift());
    assert!(
        matches!(&rig.asked()[..], [Command::PlayNext(songs)] if &*songs[0].id.0 == "youtube:song2")
    );
}

#[test]
fn songs_move_and_leave_by_key() {
    let mut rig = Rig::named("queue", WIDE);
    rig.click("queue 3");
    rig.asked();
    rig.hold("queue 3");
    rig.chord(Key::Down, alt());
    assert_eq!(rig.asked(), [Command::MoveItem { key: 3, to: 3 }]);
    // From where the first key put it, though the engine has not answered.
    rig.chord(Key::Up, alt());
    assert_eq!(rig.asked(), [Command::MoveItem { key: 3, to: 2 }]);
    rig.key(Key::Delete);
    assert_eq!(rig.asked(), [Command::RemoveItem(3)]);

    let mut rig = Rig::named("playlist", WIDE);
    let song = rig
        .keys()
        .into_iter()
        .find(|key| key.starts_with("song "))
        .unwrap();
    rig.hold(&song);
    rig.key(Key::Delete);
    let asked = rig.asked();
    assert!(
        matches!(&asked[..], [Command::Edit(Edit::RemoveFromPlaylist { id, index: 0, .. })]
            if id.kind == CollectionKind::Playlist),
        "{asked:?}"
    );
}

#[test]
fn repeat_goes_round() {
    let mut rig = Rig::new(State::Playing, WIDE);
    for (now, next) in [
        (Repeat::Off, Repeat::All),
        (Repeat::All, Repeat::One),
        (Repeat::One, Repeat::Off),
    ] {
        rig.engine.change(|snapshot| {
            let mut player = (*snapshot.player).clone();
            player.repeat = now;
            snapshot.player = player.into();
        });
        rig.wait(FRAME);
        rig.click("bar repeat");
        assert_eq!(rig.asked(), [Command::Repeat(next)]);
    }
}

/// Where a dialog has more to scroll to it fades, and what the keyboard goes to is not to be read
/// through that.
#[test]
fn a_field_in_a_dialog_stands_clear_of_where_it_fades() {
    let mut rig = Rig::named("rules-new", NARROW);
    let end = rig.find("cancel").rect[1] - 16.0;
    for _ in 0..40 {
        rig.key(Key::Tab);
        if rig.focus().as_deref() == Some("rule Longest") {
            break;
        }
    }
    rig.wait(0.5);
    let field = rig.find("rule Longest");
    assert!(field.focused);
    assert!(field.rect[1] + field.rect[3] <= end - 64.0, "{field:?}");
}

#[test]
fn every_key_is_told_in_full() {
    for screen in [WIDE, NARROW] {
        let mut rig = Rig::named("keys", screen);
        let cut = rig.elements().into_iter().filter(|el| el.text_cut);
        let cut: Vec<_> = cut
            .filter(|el| el.path.contains("dialog"))
            .filter_map(|el| el.text)
            .collect();
        assert!(cut.is_empty(), "{cut:?}");
    }
}

/// The keyboard comes to a list, to the button of the row it is in, and out again, however long
/// the list is.
#[test]
fn a_list_is_not_in_the_way_of_the_tab_key() {
    let tab = |rig: &mut Rig| {
        rig.key(Key::Tab);
        rig.focus().unwrap_or_default()
    };
    let mut rig = Rig::named("songs-many", WIDE);
    let first = (0..40)
        .map(|_| tab(&mut rig))
        .find(|at| at.starts_with("song "));
    assert!(first.is_some());
    rig.key(Key::Down);
    rig.key(Key::Down);
    let row = rig.focus().unwrap();
    assert_ne!(Some(&row), first.as_ref());
    let more = format!("{row}/more");
    assert_eq!(tab(&mut rig), more);
    assert_eq!(tab(&mut rig), "player song");
    rig.chord(Key::Tab, shift());
    assert_eq!(rig.focus(), Some(more.clone()));
    // Its menu gives the keyboard back to it.
    rig.key(Key::Enter);
    rig.wait(0.4);
    assert!(rig.has("menu"));
    rig.key(Key::Escape);
    rig.wait(0.5);
    assert_eq!(rig.focus(), Some(more));
}

/// After a click too, though nothing was in that row before.
#[test]
fn the_button_of_a_row_has_the_keyboard_after_its_menu() {
    let mut rig = Rig::named("songs", WIDE);
    rig.click("song youtube:song4/more");
    rig.wait(0.4);
    assert!(rig.has("menu"));
    rig.key(Key::Escape);
    rig.wait(0.5);
    assert_eq!(rig.focus().as_deref(), Some("song youtube:song4/more"));
}

/// The now playing page is gone through from the top, and leaves the keyboard where it was.
#[test]
fn the_now_playing_page_gives_the_keyboard_back() {
    let full = Key::Function(11);
    for (tabs, close) in [(7, Key::Escape), (7, full.clone()), (0, Key::Escape)] {
        let mut rig = Rig::new(State::Playing, WIDE);
        for _ in 0..tabs {
            rig.key(Key::Tab);
        }
        let before = rig.focus();
        rig.key(full.clone());
        rig.wait(1.0);
        for wanted in [
            "close page",
            "faces/0",
            "page fill",
            "page stages",
            "playing more",
            "page previous",
        ] {
            rig.key(Key::Tab);
            assert_eq!(rig.focus().as_deref(), Some(wanted));
        }
        rig.key(close);
        rig.wait(1.0);
        assert!(!rig.has("now playing"));
        let before = before.unwrap_or_else(|| "player song".to_owned());
        assert_eq!(rig.focus(), Some(before));
    }
}

/// What opens the lyrics or the queue closes it when it is pressed again, and has the keyboard
/// then, also where the bar beside the pane is too narrow for its button.
#[test]
fn the_button_of_a_pane_opens_and_closes_it() {
    for width in [1200.0, 1250.0, 1300.0, 1600.0] {
        for button in ["bar lyrics", "bar queue"] {
            let mut rig = Rig::new(State::Playing, Screen::new(width, 800.0));
            for _ in 0..4 {
                if rig.focus().as_deref() != Some(button) {
                    rig.chord(Key::Tab, shift());
                }
            }
            assert_eq!(rig.focus().as_deref(), Some(button));
            rig.key(Key::Enter);
            rig.wait(1.0);
            assert!(rig.has("close side"), "{button} at {width}");
            rig.key(Key::Enter);
            rig.wait(1.0);
            assert!(!rig.has("close side"), "{button} at {width}");
            assert_eq!(rig.focus().as_deref(), Some(button), "at {width}");
        }
    }
}

/// After a pause the buttons beside play go into it, and not from under the keyboard.
#[test]
fn a_button_in_focus_does_not_go_away() {
    for name in ["page previous", "page next"] {
        let mut rig = Rig::new(State::Paused, WIDE);
        rig.key(Key::Function(11));
        rig.wait(1.0);
        for _ in 0..60 {
            if rig.focus().as_deref() == Some(name) {
                break;
            }
            rig.key(Key::Tab);
        }
        rig.wait(5.0);
        assert_eq!(rig.focus().as_deref(), Some(name));
        assert!(rig.offers(name));
        // They go once it has moved on.
        rig.key(Key::Tab);
        while rig
            .focus()
            .is_some_and(|at| at.starts_with("page ne") || at == "page play")
        {
            rig.key(Key::Tab);
        }
        rig.wait(5.0);
        assert!(!rig.offers(name), "{name}");
    }
}

/// Whoever reads a dialog does not hear what a key does behind it.
#[test]
fn the_keys_do_nothing_behind_a_dialog() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.key(text("?"));
    rig.wait(0.5);
    assert!(rig.has("close keys"));
    rig.asked();
    for key in [text("m"), text("5"), Key::Right, Key::Function(11)] {
        rig.key(key);
    }
    rig.ctrl(Key::Right);
    rig.ctrl(Key::Command('l'));
    rig.wait(0.5);
    assert_eq!(rig.asked(), []);
    assert!(!rig.has("side") && !rig.has("now playing"));
    rig.key(Key::Escape);
    rig.wait(0.5);
    assert!(!rig.has("close keys"));
    rig.key(text("m"));
    assert_eq!(rig.asked(), [Command::Mute(true)]);
}

#[test]
fn the_volume_gives_the_keyboard_back() {
    let mut rig = Rig::new(State::Playing, WIDE);
    for _ in 0..80 {
        if rig.focus().as_deref() == Some("bar volume") {
            break;
        }
        rig.key(Key::Tab);
    }
    assert_eq!(rig.focus().as_deref(), Some("bar volume"));
    rig.key(Key::Enter);
    rig.wait(0.5);
    rig.key(Key::Tab);
    let inside = rig.focus();
    assert_ne!(inside.as_deref(), Some("bar volume"));
    assert!(rig.offers("bar volume number"));
    rig.key(Key::Escape);
    rig.wait(0.5);
    assert!(!rig.offers("bar volume number"));
    assert_eq!(
        rig.focus().as_deref(),
        Some("bar volume"),
        "from {inside:?}"
    );
}

/// An input method may hand on several letters at once, which are a word and not a key.
#[test]
fn a_word_of_digits_is_no_place_in_the_song() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.asked();
    rig.key(text("12"));
    assert_eq!(rig.asked(), []);
    rig.key(text("1"));
    assert_eq!(rig.asked().len(), 1);
}
