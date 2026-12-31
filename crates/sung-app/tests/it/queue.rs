//! The queue: where its songs come from, how long it is, and what sends one away.

use std::collections::VecDeque;
use std::sync::Arc;

use rune::{Key, Mods};
use sung_app::Engine as _;
use sung_model::{Command, Edit, Origin, Repeat, Status};
use sung_testkit::State;

use crate::rig::{FRAME, NARROW, Rig, Screen, WIDE};

/// Presses row 5, pulls it `by` to the right in ten steps and returns where the row ended.
fn pull(rig: &mut Rig, by: f32, every: f64) -> (f32, f32) {
    let [x, y, w, h] = rig.find("queue 5").rect;
    let (x, y) = (x + w * 0.5, y + h * 0.5);
    rig.runtime().pointer_move(x, y);
    rig.runtime().pointer_down(x, y);
    rig.wait(FRAME);
    for step in 1..=10_u8 {
        let at = x + by * 0.1 * f32::from(step);
        rig.runtime().pointer_move(at, y);
        rig.wait(every);
    }
    (x + by, y)
}

/// Where the words of row 5 are, which move with its face.
fn face(rig: &mut Rig) -> f32 {
    rig.find("queue 5/more").rect[0]
}

#[test]
fn a_row_pulled_far_enough_leaves_the_queue() {
    for (by, gone) in [(-80.0, true), (80.0, true), (-40.0, false), (40.0, false)] {
        let mut rig = Rig::named("queue", WIDE);
        let from = face(&mut rig);
        let (x, y) = pull(&mut rig, by, FRAME);
        // It is under the pointer.
        assert!((face(&mut rig) - from - by).abs() < 1.0, "{by}");
        // Held still, so that it is not thrown.
        rig.wait(0.4);
        rig.runtime().pointer_move(x, y);
        assert_eq!(rig.asked(), [], "not before it is let go");
        rig.runtime().pointer_up(x, y);
        rig.wait(FRAME);
        let asked = rig.asked();
        if gone {
            assert_eq!(asked, [Command::RemoveItem(5)], "{by}");
        } else {
            assert_eq!(asked, [], "{by}");
            rig.wait(1.0);
            assert!((face(&mut rig) - from).abs() < 0.5, "it goes back");
        }
    }
}

#[test]
fn a_row_thrown_leaves_too_and_one_let_go_of_by_escape_stays() {
    let mut rig = Rig::named("queue", WIDE);
    let (x, y) = pull(&mut rig, -40.0, FRAME);
    rig.runtime().pointer_up(x, y);
    rig.wait(FRAME);
    assert_eq!(rig.asked(), [Command::RemoveItem(5)]);

    // A press that hardly moves is still one.
    let mut rig = Rig::named("queue", WIDE);
    let (x, y) = pull(&mut rig, 2.0, FRAME);
    rig.runtime().pointer_up(x, y);
    rig.wait(FRAME);
    assert_eq!(rig.asked(), [Command::PlayItem(5)]);
}

#[test]
fn headings_part_what_was_picked_from_the_rest() {
    let mut rig = Rig::named("queue", WIDE);
    rig.engine.change(|now| {
        let mut queue = (*now.queue).clone();
        let mut items = queue.items.to_vec();
        let next = queue.current.map_or(0, |at| at + 1);
        for (i, item) in items.iter_mut().enumerate() {
            item.origin = match i {
                _ if i == next => Origin::Manual,
                _ if i < next + 3 => Origin::Collection,
                _ => Origin::Autoplay,
            };
        }
        queue.items = items.into();
        now.queue = Arc::new(queue);
    });
    rig.wait(0.5);
    let place = |rig: &mut Rig, key: &str| rig.find(key).rect;
    let mut above = place(&mut rig, "queue Added by you");
    for head in ["queue Continuing", "queue Added for you"] {
        let below = place(&mut rig, head);
        assert!(below[1] > above[1] + above[3] + 60.0, "{head}");
        above = below;
    }
    // The arrows pass over them.
    let items = Arc::clone(&rig.engine.now().queue);
    let next = items.current.map_or(0, |at| at + 1);
    rig.hold(&format!("queue {}", items.items[next].key));
    rig.key(Key::Down);
    let on = rig.focus();
    assert_eq!(on, Some(format!("queue {}", items.items[next + 1].key)));
}

/// The end is only told when it is known, and not while it moves away.
#[test]
fn the_facts_say_when_the_music_ends() {
    let mut rig = Rig::named("queue", WIDE);
    let facts = |rig: &mut Rig| {
        rig.wait(0.2);
        let said = rig.elements().into_iter().filter_map(|el| el.text);
        let mut said = said.filter(|words| words.contains(" left"));
        said.next().unwrap()
    };
    rig.engine.change(|now| {
        Arc::make_mut(&mut now.player).repeat = Repeat::Off;
        Arc::make_mut(&mut now.player).status = Status::Playing;
        Arc::make_mut(&mut now.settings).autoplay = false;
    });
    assert!(facts(&mut rig).contains(", until "));
    rig.engine
        .change(|now| Arc::make_mut(&mut now.player).repeat = Repeat::All);
    assert!(!facts(&mut rig).contains("until"));
    rig.engine.change(|now| {
        Arc::make_mut(&mut now.player).repeat = Repeat::Off;
        Arc::make_mut(&mut now.player).status = Status::Paused;
    });
    assert!(!facts(&mut rig).contains("until"));
}

#[test]
fn the_menu_of_the_queue_saves_and_spreads_it() {
    let mut rig = Rig::named("queue", WIDE);
    rig.click("queue more");
    rig.wait(0.5);
    rig.click("menu spread");
    assert_eq!(rig.asked(), [Command::Spread]);
    rig.wait(0.5);
    rig.click("queue more");
    rig.wait(0.5);
    rig.click("menu queue playlist");
    rig.wait(0.5);
    rig.typed("Evening");
    rig.key(Key::Enter);
    let songs = rig.engine.now().queue.items.len();
    assert!(matches!(
        &rig.asked()[..],
        [Command::Edit(Edit::CreatePlaylist { title, tracks })]
            if &**title == "Evening" && tracks.len() == songs
    ));
}

/// The glass of the now playing page lies over the beginning of the list, and the song that is on
/// is not to be under it.
#[test]
fn the_song_that_is_on_is_seen_when_the_queue_opens() {
    for (screen, class) in [(NARROW, "narrow"), (WIDE, "wide")] {
        for at in [0, 9] {
            let mut rig = Rig::new(State::Playing, screen);
            rig.engine.change(|now| {
                let mut queue = (*now.queue).clone();
                queue.current = Some(at);
                now.queue = queue.into();
            });
            rig.key(Key::Function(11));
            rig.wait(1.0);
            rig.ctrl(Key::Command('l'));
            rig.wait(1.0);
            let key = rig.engine.snapshot().queue.items[at].key;
            let row = rig.find(&format!("page queue {key}")).rect;
            assert!((72.0..400.0).contains(&row[1]), "{class} {at}: {row:?}");
            // With nothing before it there is room for what is said about the queue as well.
            if at == 0 {
                assert!(rig.find("page queue more").rect[1] >= 64.0, "{class}");
            }
        }
    }
}

/// Another song of the queue comes on, by itself.
fn comes_on(rig: &mut Rig, at: usize) -> u64 {
    rig.engine.change(|now| {
        let mut queue = (*now.queue).clone();
        queue.current = Some(at);
        let mut player = (*now.player).clone();
        player.track = Some(Arc::clone(&queue.items[at].track));
        (now.queue, now.player) = (queue.into(), player.into());
    });
    rig.wait(FRAME);
    rig.engine.snapshot().queue.items[at].key
}

/// The queue with twice as many songs, so that it can be scrolled in every window, and the third
/// of them on.
fn long_queue(screen: Screen, full: bool) -> Rig {
    let mut rig = Rig::new(State::Playing, screen);
    rig.engine.change(|now| {
        let mut queue = (*now.queue).clone();
        let more = queue.items.iter().map(|item| sung_model::QueueItem {
            key: item.key + 1000,
            ..item.clone()
        });
        queue.items = queue.items.iter().cloned().chain(more).collect();
        queue.current = Some(2);
        now.queue = queue.into();
    });
    if full {
        rig.key(Key::Function(11));
        rig.wait(1.0);
    }
    rig.ctrl(Key::Command('l'));
    rig.wait(1.0);
    rig
}

/// Where the row of a song is, from the top of the window.
fn row_at(rig: &mut Rig, full: bool, key: u64) -> f32 {
    let page = if full { "page " } else { "" };
    rig.find(&format!("{page}queue {key}")).rect[1]
}

/// The song that comes on glides to where the one before it stood, and where it is when the queue
/// is opened.
#[test]
fn the_queue_goes_along_with_the_music() {
    for (screen, full) in [(WIDE, false), (WIDE, true), (NARROW, true)] {
        let mut rig = long_queue(screen, full);
        let first = rig.engine.snapshot().queue.items[2].key;
        let stands = row_at(&mut rig, full, first);
        let next = rig.engine.snapshot().queue.items[3].key;
        let from = row_at(&mut rig, full, next);
        assert!(from > stands + 30.0, "{full}: {from} {stands}");
        comes_on(&mut rig, 3);
        let mut film = vec![from];
        for _ in 0..90 {
            film.push(row_at(&mut rig, full, next));
            rig.wait(FRAME);
        }
        let largest = film.windows(2).map(|pair| (pair[0] - pair[1]).abs());
        let largest = largest.fold(0.0, f32::max);
        assert!(largest < (from - stands) * 0.5, "it jumps: {film:?}");
        let there = film[film.len() - 1];
        assert!((there - stands).abs() < 1.5, "{full}: {there} for {stands}");
    }
}

/// Whoever is at work in the queue keeps it where it is.
#[test]
fn the_queue_stays_with_who_is_at_work_in_it() {
    let wheel = |rig: &mut Rig| {
        let [x, y, w, h] = rig.find("queue 5").rect;
        rig.runtime().wheel(x + w * 0.5, y + h * 0.5, -90.0);
        rig.wait(1.0);
    };
    let keys = |rig: &mut Rig| rig.hold("queue 5");
    let drags = |rig: &mut Rig| {
        pull(rig, 12.0, FRAME);
    };
    let works: [(&str, &dyn Fn(&mut Rig)); 3] =
        [("wheel", &wheel), ("keys", &keys), ("drag", &drags)];
    for (name, work) in works {
        let mut rig = long_queue(WIDE, false);
        work(&mut rig);
        let before = row_at(&mut rig, false, 5);
        comes_on(&mut rig, 6);
        rig.wait(1.0);
        let after = row_at(&mut rig, false, 5);
        assert!((after - before).abs() < 1.5, "{name}: {before} {after}");
    }
}

/// Moves a row as the engine does.
fn move_item(rig: &Rig, key: u64, to: usize) {
    rig.engine.change(|now| {
        let mut queue = (*now.queue).clone();
        let mut items = queue.items.to_vec();
        let from = items.iter().position(|item| item.key == key).unwrap();
        let item = items.remove(from);
        items.insert(to, item);
        queue.items = items.into();
        now.queue = queue.into();
    });
}

/// A key that is held comes faster than the engine answers. Every one counts, and the row goes one
/// way.
#[test]
fn a_row_goes_as_far_as_the_keys_were_pressed() {
    let down = Mods {
        alt: true,
        ..Mods::default()
    };
    let mut rig = Rig::named("queue", WIDE);
    let row = rig.find("queue 4").rect[3];
    rig.hold("queue 4");
    let from = rig.find("queue 4").rect[1];
    rig.asked();
    for _ in 0..3 {
        rig.chord(Key::Down, down);
    }
    let asked = rig.asked();
    let moves = |to: std::ops::RangeInclusive<usize>| -> Vec<Command> {
        to.map(|to| Command::MoveItem { key: 4, to }).collect()
    };
    assert_eq!(asked, moves(4..=6));
    // One answer after another, and one more key before the last of them.
    let mut film = Vec::new();
    for to in 4..=6 {
        move_item(&rig, 4, to);
        for _ in 0..3 {
            rig.wait(FRAME);
            film.push(rig.find("queue 4").rect[1] - from);
        }
        if to == 5 {
            rig.chord(Key::Down, down);
            assert_eq!(rig.asked(), moves(7..=7));
        }
    }
    move_item(&rig, 4, 7);
    for _ in 0..60 {
        rig.wait(FRAME);
        film.push(rig.find("queue 4").rect[1] - from);
    }
    let back = film.windows(2).map(|pair| pair[0] - pair[1]);
    assert!(back.fold(0.0, f32::max) < 1.0, "{film:?}");
    assert!((film[film.len() - 1] - 4.0 * row).abs() < 1.0, "{film:?}");
}

/// Whatever comes first, a key or the answer to an earlier one, the row is shown where all the
/// keys together have put it.
#[test]
fn keys_and_answers_may_come_in_any_order() {
    let alt = Mods {
        alt: true,
        ..Mods::default()
    };
    for seed in 1..=4_u32 {
        let mut rig = Rig::named("queue", WIDE);
        rig.hold("queue 5");
        rig.asked();
        let mut random = seed;
        let mut waiting: VecDeque<usize> = VecDeque::new();
        let mut at = 4;
        for step in 0..60 {
            random = random.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let dice = random >> 16 & 7;
            if waiting.len() > 3 || (dice < 3 && !waiting.is_empty()) {
                move_item(&rig, 5, waiting.pop_front().unwrap());
                rig.wait(FRAME);
            } else {
                let down = at < 2 || (at < 8 && dice % 2 == 0);
                at = if down { at + 1 } else { at - 1 };
                waiting.push_back(at);
                rig.chord(if down { Key::Down } else { Key::Up }, alt);
                assert_eq!(rig.asked(), [Command::MoveItem { key: 5, to: at }]);
            }
            let own = rig.find("queue 5").target[1];
            let rows = rig.elements();
            let above = rows.iter().filter(|el| {
                let key = el.key.as_deref().and_then(|key| key.strip_prefix("queue "));
                key.is_some_and(|key| key.parse::<u64>().is_ok()) && el.target[1] < own
            });
            assert_eq!(above.count(), at, "seed {seed}, step {step}");
        }
        for to in waiting {
            move_item(&rig, 5, to);
            rig.wait(FRAME);
        }
        assert_eq!(rig.engine.now().queue.items[at].key, 5);
    }
}
