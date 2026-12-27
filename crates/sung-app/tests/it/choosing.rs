//! Several songs chosen at once.

use std::sync::Arc;

use rune::{Key, Mods};
use sung_model::{Command, Edit};
use sung_testkit::State;

use crate::playlists;
use crate::rig::{NARROW, Rig, Screen, WIDE};

fn ctrl() -> Mods {
    Mods {
        ctrl: true,
        ..Mods::default()
    }
}

fn shift() -> Mods {
    Mods {
        shift: true,
        ..Mods::default()
    }
}

/// The rows of songs on screen, from the top.
pub(crate) fn songs(rig: &mut Rig) -> Vec<String> {
    let mut rows: Vec<(f32, String)> = Vec::new();
    for el in rig.elements() {
        let key = el.key.unwrap_or_default();
        if key.starts_with("song ") && !key.contains('/') {
            rows.push((el.rect[1], key));
        }
    }
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    rows.into_iter().map(|(_, key)| key).collect()
}

/// What the bar says about how many there are.
pub(crate) fn count(rig: &mut Rig) -> Option<String> {
    let all = rig.elements();
    let mut said = all.iter().filter(|el| el.opacity > 0.01);
    said.find_map(|el| {
        let key = el.key.as_deref()?.strip_prefix("chosen ")?;
        el.text.as_ref()?;
        Some(key.to_owned())
    })
}

#[test]
fn clicks_with_keys_choose_and_do_not_play() {
    let mut rig = Rig::named("songs", WIDE);
    let rows = songs(&mut rig);
    rig.asked();
    rig.click_with(&rows[1], ctrl());
    rig.wait(0.3);
    assert_eq!(count(&mut rig).as_deref(), Some("1 song"));
    rig.click_with(&rows[4], shift());
    rig.wait(0.3);
    assert_eq!(count(&mut rig).as_deref(), Some("4 songs"));
    // Shift counts from the same row again, the other way too.
    rig.click_with(&rows[0], shift());
    rig.wait(0.3);
    assert_eq!(count(&mut rig).as_deref(), Some("2 songs"));
    // While some are chosen a click takes one in or out.
    rig.click(&rows[3]);
    rig.click(&rows[0]);
    rig.wait(0.3);
    assert_eq!(count(&mut rig).as_deref(), Some("2 songs"));
    assert_eq!(rig.asked(), [], "nothing was played");
    rig.click(&rows[1]);
    rig.click(&rows[3]);
    rig.wait(0.3);
    assert_eq!(count(&mut rig), None);
    assert!(!rig.offers("chosen bar"));
    rig.click(&rows[2]);
    assert!(matches!(&rig.asked()[..], [Command::Play { start: 2, .. }]));
}

#[test]
fn the_bar_does_it_with_all_of_them_in_order() {
    for (button, name) in [("chosen next", "next"), ("chosen queue", "queue")] {
        let mut rig = Rig::named("songs", WIDE);
        let rows = songs(&mut rig);
        // Chosen from the bottom up, and done from the top down.
        for i in [3, 0, 2] {
            rig.click_with(&rows[i], ctrl());
        }
        rig.wait(0.3);
        rig.asked();
        rig.click(button);
        let asked = rig.asked();
        let tracks = match &asked[..] {
            [Command::PlayNext(tracks)] if name == "next" => tracks,
            [Command::Enqueue(tracks)] if name == "queue" => tracks,
            other => panic!("{other:?}"),
        };
        let ids: Vec<String> = tracks.iter().map(|t| format!("song {}", t.id.0)).collect();
        assert_eq!(ids, [rows[0].clone(), rows[2].clone(), rows[3].clone()]);
        rig.wait(0.3);
        assert_eq!(count(&mut rig), None, "it is over");
    }
}

#[test]
fn songs_leave_a_playlist_together_by_their_place() {
    let mut rig = Rig::named("playlist", WIDE);
    let rows = songs(&mut rig);
    rig.click_with(&rows[0], ctrl());
    rig.click_with(&rows[2], ctrl());
    rig.wait(0.3);
    rig.asked();
    rig.click("chosen remove");
    let asked = rig.asked();
    let [Command::Edit(Edit::RemoveRows { rows: gone, .. })] = &asked[..] else {
        panic!("{asked:?}");
    };
    let places: Vec<usize> = gone.iter().map(|(at, _)| *at).collect();
    assert_eq!(places, [0, 2]);
    // An album is what it is.
    let mut rig = Rig::named("album", WIDE);
    let rows = songs(&mut rig);
    rig.click_with(&rows[0], ctrl());
    rig.wait(0.3);
    assert!(rig.has("chosen next") && !rig.has("chosen remove"));
}

#[test]
fn rows_of_the_queue_go_next_together() {
    let mut rig = Rig::named("queue", WIDE);
    rig.engine.change(|now| {
        let mut queue = (*now.queue).clone();
        queue.current = Some(3);
        now.queue = Arc::new(queue);
    });
    rig.wait(0.5);
    let keys: Vec<u64> = {
        let queue = Arc::clone(&rig.engine.now().queue);
        queue.items.iter().map(|item| item.key).collect()
    };
    // One before the song that plays, which counts no longer once it is taken out.
    let chosen = [keys[1], keys[5], keys[7]];
    for key in chosen {
        rig.click_with(&format!("queue {key}"), ctrl());
    }
    rig.wait(0.3);
    rig.asked();
    assert!(!rig.has("chosen queue"), "they are in it");
    rig.click("chosen next");
    let keys = chosen.to_vec();
    assert_eq!(rig.asked(), [Command::MoveItems { keys, to: 3 }]);
}

#[test]
fn the_keyboard_chooses_too() {
    let mut rig = Rig::named("queue", WIDE);
    rig.hold("queue 3");
    let space = || Key::Text(" ".into());
    rig.chord(space(), ctrl());
    rig.key(Key::Down);
    rig.key(Key::Down);
    rig.chord(space(), shift());
    rig.wait(0.3);
    assert_eq!(count(&mut rig).as_deref(), Some("3 songs"));
    rig.asked();
    rig.key(space());
    rig.wait(0.3);
    assert_eq!(count(&mut rig).as_deref(), Some("2 songs"));
    rig.key(Key::Delete);
    assert_eq!(rig.asked(), [Command::RemoveItems(vec![3, 4])]);

    let all = rig.engine.now().queue.items.len();
    rig.chord(Key::Command('a'), ctrl());
    rig.wait(0.3);
    assert_eq!(count(&mut rig), Some(format!("{all} songs")));
    // Escape lets them go before it closes the pane.
    rig.key(Key::Escape);
    rig.wait(0.4);
    assert_eq!(count(&mut rig), None);
    assert!(rig.has("queue 3"));
}

#[test]
fn shift_with_the_arrows_stretches_the_choice() {
    for (page, first) in [("queue", "queue 3"), ("songs", "")] {
        let mut rig = Rig::named(page, WIDE);
        if first.is_empty() {
            while !rig.focus().is_some_and(|on| on.starts_with("song ")) {
                rig.key(Key::Tab);
            }
            rig.key(Key::Home);
            rig.key(Key::Down);
            rig.key(Key::Down);
        } else {
            rig.hold(first);
        }
        for (key, wanted) in [
            (Key::Down, "2 songs"),
            (Key::Down, "3 songs"),
            (Key::Up, "2 songs"),
            (Key::Up, "1 song"),
            (Key::Up, "2 songs"),
        ] {
            rig.chord(key, shift());
            rig.wait(0.3);
            assert_eq!(count(&mut rig).as_deref(), Some(wanted), "{page}");
        }
    }
}

/// A song that is put in above them, or taken out there, does not change which are chosen. Nor does
/// another of the same.
#[test]
fn a_choice_goes_along_with_its_songs() {
    for change in ["one above", "two less", "turned round"] {
        let mut rig = Rig::named("songs", WIDE);
        let rows = songs(&mut rig);
        rig.click_with(&rows[2], ctrl());
        rig.click_with(&rows[4], ctrl());
        rig.engine.change(|now| {
            let mut library = (*now.library).clone();
            let mut liked = library.liked.to_vec();
            match change {
                "one above" => liked.insert(0, liked[20].clone()),
                "two less" => drop(liked.drain(..2)),
                _ => liked.reverse(),
            }
            library.liked = liked.into();
            now.library = library.into();
        });
        rig.wait(0.5);
        assert_eq!(count(&mut rig).as_deref(), Some("2 songs"), "{change}");
        rig.asked();
        rig.click("chosen queue");
        let asked = rig.asked();
        let [Command::Enqueue(tracks)] = &asked[..] else {
            panic!("{asked:?}");
        };
        let mut ids: Vec<String> = tracks.iter().map(|t| format!("song {}", t.id.0)).collect();
        if change == "turned round" {
            ids.reverse();
        }
        assert_eq!(ids, [rows[2].clone(), rows[4].clone()], "{change}");
    }
}

/// Shift counts from the song that was chosen last, wherever that is by now.
#[test]
fn shift_counts_from_the_song_and_not_from_its_place() {
    let mut rig = Rig::named("songs", WIDE);
    let rows = songs(&mut rig);
    rig.click_with(&rows[1], ctrl());
    rig.click_with(&rows[3], ctrl());
    rig.engine.change(|now| {
        let mut library = (*now.library).clone();
        library.liked = library.liked[2..].to_vec().into();
        now.library = library.into();
    });
    rig.wait(0.5);
    rig.click_with(&rows[5], shift());
    rig.wait(0.3);
    assert_eq!(count(&mut rig).as_deref(), Some("3 songs"));
}

/// They belong to what is looked at, and to songs that are there.
#[test]
fn a_choice_goes_with_its_list() {
    let mut rig = Rig::named("songs", WIDE);
    let rows = songs(&mut rig);
    rig.click_with(&rows[0], ctrl());
    rig.click_with(&rows[1], ctrl());
    rig.engine.change(|now| {
        let mut library = (*now.library).clone();
        library.liked = library.liked.iter().take(1).cloned().collect();
        now.library = library.into();
    });
    rig.wait(0.3);
    assert_eq!(count(&mut rig).as_deref(), Some("1 song"));
    rig.click("library tabs/2");
    rig.wait(0.4);
    assert_eq!(count(&mut rig), None);

    let mut rig = Rig::named("queue", WIDE);
    rig.click_with("queue 3", ctrl());
    rig.wait(0.3);
    rig.click("close side");
    rig.wait(0.4);
    assert_eq!(count(&mut rig), None);
}

/// It stands between the player and a message, in any window.
#[test]
fn the_bar_has_a_place_of_its_own() {
    for screen in [WIDE, NARROW, Screen::new(360.0, 640.0)] {
        let mut rig = Rig::named("songs", screen);
        let rows = songs(&mut rig);
        rig.click_with(&rows[0], ctrl());
        rig.engine
            .change(|now| now.notices = sung_testkit::snapshot(State::Undo).notices);
        rig.wait(0.8);
        let place = |rig: &mut Rig, key: &str| rig.find(key).rect;
        let (bar, note) = (place(&mut rig, "chosen bar"), place(&mut rig, "snackbar"));
        let player = place(&mut rig, "player");
        assert!((player[1] - bar[1] - bar[3] - 8.0).abs() < 0.6);
        assert!((bar[1] - note[1] - note[3] - 8.0).abs() < 0.6);
        assert!(bar[0] >= 0.0 && bar[0] + bar[2] <= screen.size.0);
        if screen.size.0 < 600.0 {
            let navigation = place(&mut rig, "navigation");
            assert!((navigation[2] - navigation[3]).abs() < 0.6, "folded");
        }
    }
}

/// Nothing is done to songs that nobody sees: they go with the pane they were chosen in, also when
/// it is the window that has no room for it any more.
#[test]
fn what_was_chosen_in_the_queue_goes_with_its_pane() {
    for percent in [None, Some(150)] {
        let mut rig = Rig::named("queue", WIDE);
        rig.click_with("queue 3", ctrl());
        rig.rest(0.3);
        assert_eq!(count(&mut rig).as_deref(), Some("1 song"));
        match percent {
            None => rig.runtime().set_viewport((700.0, 800.0), 1.0),
            Some(_) => rig.engine.change(|now| {
                let mut settings = (*now.settings).clone();
                settings.apply(sung_model::Setting::InterfaceSize(percent));
                now.settings = settings.into();
            }),
        }
        rig.rest(0.8);
        assert!(!rig.has("side Queue"));
        assert_eq!(count(&mut rig), None, "{percent:?}");
        rig.asked();
        rig.key(Key::Delete);
        assert_eq!(rig.asked(), []);
    }
}

/// The liked songs beside the library make room for the queue, and for a narrow window. Those that
/// were chosen go with them.
#[test]
fn what_was_chosen_beside_the_library_goes_with_its_list() {
    type Way = (&'static str, fn(&mut Rig));
    let ways: [Way; 2] = [
        ("the queue", |rig| rig.ctrl(Key::Command('l'))),
        ("a narrow window", |rig| {
            rig.runtime().set_viewport(NARROW.size, 1.0);
        }),
    ];
    for (what, comes) in ways {
        let mut rig = Rig::named("library", WIDE);
        assert_ne!(songs(&mut rig), Vec::<String>::new());
        rig.ctrl(Key::Command('a'));
        rig.rest(0.3);
        assert!(count(&mut rig).is_some());
        comes(&mut rig);
        rig.rest(0.8);
        assert_eq!(songs(&mut rig), Vec::<String>::new(), "{what}");
        assert_eq!(count(&mut rig), None, "{what}");
    }
}

/// A song of the queue that is over or taken out by another way is not asked for any more.
#[test]
fn a_row_that_leaves_the_queue_leaves_the_choice() {
    let mut rig = Rig::named("queue", WIDE);
    let queue = Arc::clone(&rig.engine.now().queue);
    let current = queue.current.unwrap();
    let [first, second] = [1, 2].map(|after| queue.items[current + after].key);
    rig.click_with(&format!("queue {first}"), ctrl());
    rig.click_with(&format!("queue {second}"), ctrl());
    rig.engine.change(|now| {
        let mut queue = (*now.queue).clone();
        let rows = queue.items.iter().filter(|item| item.key != first);
        queue.items = rows.cloned().collect();
        now.queue = Arc::new(queue);
    });
    rig.wait(0.3);
    assert_eq!(count(&mut rig).as_deref(), Some("1 song"));
    rig.asked();
    rig.click("chosen next");
    let asked = rig.asked();
    let [Command::MoveItems { keys, .. }] = &asked[..] else {
        panic!("{asked:?}");
    };
    assert_eq!(*keys, [second]);
}

/// A playlist may hold a song twice, and what is chosen is one of the two.
#[test]
fn the_second_of_two_that_are_the_same_stays_the_second() {
    let mut rig = Rig::named("playlist", WIDE);
    let mut tracks = playlists::songs(&rig).to_vec();
    tracks.insert(3, Arc::clone(&tracks[1]));
    playlists::change(&rig, tracks.clone().into());
    rig.wait(0.5);
    let rows = songs(&mut rig);
    rig.click_with(&rows[3], ctrl());
    tracks.remove(0);
    playlists::change(&rig, tracks.into());
    rig.wait(0.5);
    rig.asked();
    rig.click("chosen remove");
    let asked = rig.asked();
    let [Command::Edit(Edit::RemoveRows { rows: gone, .. })] = &asked[..] else {
        panic!("{asked:?}");
    };
    let places: Vec<usize> = gone.iter().map(|(at, _)| *at).collect();
    assert_eq!(places, [2]);
}
