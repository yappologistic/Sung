//! Changing the queue while it plays, taking that back, and finding it again after a restart.

use std::time::{Duration, Instant};

use sung_model::{Command, NoticeKind, Repeat, Status};

use crate::rig::{PATIENCE, Rig, TONE, current, position, queued, texts, track};

const SECOND: Duration = Duration::from_secs(1);

#[test]
fn replacing_the_queue_is_taken_back_to_the_song_and_its_place() {
    let mut rig = Rig::new();
    rig.listener.set_speed(1);
    rig.play(&["long-1", "tone-2"]);
    rig.until_playing("long-1");
    rig.send(Command::Seek(20 * SECOND));
    rig.until(|now| position(now) >= 20 * SECOND);
    let before = rig.now();
    rig.play(&["tone-3"]);
    let now = rig.until_playing("tone-3");
    // Nothing was lost that somebody put together by hand, so nothing is said.
    assert!(now.notices.is_empty());
    rig.send(Command::Undo);
    let now = rig.until_playing("long-1");
    assert_eq!(now.queue, before.queue);
    assert!(position(&now) >= 20 * SECOND && position(&now) < 23 * SECOND);
}

#[test]
fn what_was_queued_by_hand_is_not_lost_silently() {
    let mut rig = Rig::new();
    rig.play(&["long-1", "tone-1"]);
    rig.send(Command::PlayNext(vec![track("tone-2")]));
    let now = rig.until(|now| now.queue.items.len() == 3);
    assert_eq!(queued(&now), ["long-1", "tone-2", "tone-1"]);
    rig.play(&["long-2"]);
    let now = rig.until(|now| now.queue.items.len() == 1);
    assert_eq!(texts(&now).last(), Some(&"Queue replaced"));
    assert_eq!(now.notices.last().unwrap().kind, NoticeKind::Undoable);
}

#[test]
fn songs_go_where_they_are_put_but_not_among_what_was_played() {
    let mut rig = Rig::new();
    rig.play(&["long-1", "long-2", "long-3"]);
    let now = rig.until_playing("long-1");
    let rows: Vec<u64> = now.queue.items.iter().map(|item| item.key).collect();
    let put = |row, name| Command::PutAfter {
        row,
        tracks: vec![track(name)],
    };
    rig.send(put(rows[1], "tone-1"));
    let now = rig.until(|now| now.queue.items.len() == 4);
    assert_eq!(queued(&now), ["long-1", "long-2", "tone-1", "long-3"]);
    rig.send(Command::PlayItem(rows[2]));
    rig.until_playing("long-3");
    rig.send(put(rows[0], "tone-2"));
    let now = rig.until(|now| now.queue.items.len() == 5);
    let all = ["long-1", "long-2", "tone-1", "long-3", "tone-2"];
    assert_eq!(queued(&now), all);
    rig.send(Command::Undo);
    rig.until(|now| queued(now) == all[..4]);
}

#[test]
fn taking_out_the_current_song_goes_on_with_the_next() {
    let mut rig = Rig::new();
    rig.play(&["long-1", "long-2", "long-3"]);
    let now = rig.until_playing("long-1");
    let before = now.queue;
    rig.send(Command::RemoveItem(before.items[0].key));
    let now = rig.until_playing("long-2");
    assert_eq!(queued(&now), ["long-2", "long-3"]);
    rig.send(Command::MoveItem {
        key: before.items[2].key,
        to: 0,
    });
    let now = rig.until(|now| queued(now) == ["long-3", "long-2"]);
    assert_eq!(now.queue.current, Some(1));
    // Twice back is where it began, and the song that plays goes on.
    rig.send(Command::Undo);
    rig.send(Command::Undo);
    let now = rig.until(|now| now.queue.items == before.items);
    assert_eq!((current(&now), now.queue.current), ("long-2", Some(1)));
    // The last one leaves the one before, which does not start by itself.
    rig.send(Command::PlayItem(before.items[2].key));
    rig.until_playing("long-3");
    rig.send(Command::RemoveItem(before.items[2].key));
    let now = rig.until(|now| now.queue.items.len() == 2);
    assert_eq!(
        (current(&now), &now.player.status),
        ("long-2", &Status::Paused)
    );
    rig.send(Command::RemoveItem(before.items[0].key));
    rig.send(Command::RemoveItem(before.items[1].key));
    let now = rig.until(|now| now.queue.items.is_empty());
    assert_eq!((current(&now), &now.player.status), ("", &Status::Idle));
}

/// Found by pressing anything in any order.
#[test]
fn nothing_comes_into_a_queue_that_was_emptied_meanwhile() {
    let mut rig = Rig::new();
    rig.send(Command::PlayRadio(track("slow-1")));
    let now = rig.until(|now| now.queue.items.len() == 1);
    rig.send(Command::RemoveItem(now.queue.items[0].key));
    rig.until(|now| now.queue.items.is_empty());
    // Until the songs like it were told, and then a moment for them to arrive.
    let told = rig.home.join("modules/told-slow-1");
    let begin = Instant::now();
    while !told.exists() {
        assert!(begin.elapsed() < PATIENCE);
        rig.pass(Duration::from_millis(20));
    }
    rig.pass(SECOND / 2);
    assert!(rig.now().queue.items.is_empty());
    assert_eq!(rig.now().player.status, Status::Idle);
}

#[test]
fn one_song_repeats_without_a_gap_until_next() {
    let mut rig = Rig::new();
    rig.listener.set_speed(2);
    rig.listener.expect_joins(usize::MAX);
    rig.send(Command::Repeat(Repeat::One));
    rig.play(&["tone-1", "tone-2"]);
    rig.until_playing("tone-1");
    let listener = rig.listener.heard();
    rig.until(|_| listener.lock().len() > 3 * TONE);
    let sound = rig.listener.sound();
    assert!(sound.len() > 2 * TONE && !sound.contains(&0.0));
    // Nothing follows the other one before it plays.
    rig.listener.expect_joins(0);
    rig.send(Command::Next);
    rig.until_playing("tone-2");
    assert_eq!(rig.downloads().len(), 2);
}

#[test]
fn closing_and_opening_brings_back_the_song_where_it_was() {
    let mut rig = Rig::new();
    rig.listener.set_speed(1);
    rig.play(&["long-1", "tone-2", "tone-3"]);
    rig.send(Command::Shuffle(true));
    rig.send(Command::Repeat(Repeat::All));
    rig.send(Command::Volume(0.4));
    rig.until_playing("long-1");
    rig.send(Command::Seek(10 * SECOND));
    rig.until(|now| position(now) > 10 * SECOND + SECOND / 2);
    let before = rig.now();
    let asked = rig.downloads().len();
    rig.close();
    rig.open();
    let now = rig.now();
    assert_eq!(now.queue, before.queue);
    assert_eq!(now.player.status, Status::Paused);
    assert!(now.player.shuffle && now.player.repeat == Repeat::All);
    assert!((now.player.volume - 0.4).abs() < 1e-6);
    let at = position(&now);
    assert!(at > 10 * SECOND && at < 13 * SECOND, "{at:?}");
    // What was heard before it was closed is in the history, but not a song only passed by.
    assert!(now.library.history.is_empty());
    rig.pass(Duration::from_millis(300));
    assert_eq!(rig.downloads().len(), asked);
    rig.send(Command::Toggle);
    let now = rig.until_playing("long-1");
    assert!(position(&now) >= at);
    // Shuffle knew the order from before.
    rig.send(Command::Shuffle(false));
    rig.until(|now| queued(now) == ["long-1", "tone-2", "tone-3"]);
}

#[test]
fn what_was_heard_until_closing_is_remembered() {
    let mut rig = Rig::new();
    rig.play(&["long-1"]);
    rig.until_playing("long-1");
    // Six seconds of the song at four times the speed.
    rig.pass(Duration::from_millis(1_600));
    rig.close();
    rig.open();
    assert_eq!(rig.now().library.history.len(), 1);
}
