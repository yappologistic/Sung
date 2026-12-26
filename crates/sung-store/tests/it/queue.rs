//! The queue and the player are saved after each change, and only what changed is.

use std::path::Path;
use std::time::Duration;

use rusqlite::Connection;
use sung_model::{Origin, Queue, QueueItem, TrackId};
use sung_store::{SavedPlayer, Store};

use crate::edits::Dice;
use crate::{next, open, song};

/// Copies the library as it is on the disk and opens the copy, which reads all of it.
pub(crate) fn afresh(home: &Path) -> (tempfile::TempDir, Store, sung_store::Saved) {
    let other = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(other.path().join("data")).unwrap();
    for name in ["library.db", "library.db-wal"] {
        let (from, to) = (home.join("data"), other.path().join("data"));
        std::fs::copy(from.join(name), to.join(name)).unwrap();
    }
    let (store, saved, _) = open(other.path());
    (other, store, saved)
}

/// Going on in a queue of thousands of songs writes where it is, not the queue.
#[test]
fn only_what_changed_of_a_queue_is_written() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, _) = open(home.path());
    let row = |key: u64| QueueItem {
        key,
        track: song(&format!("q{key}"), "Song", "Ann", None),
        origin: Origin::Manual,
    };
    let mut items: Vec<_> = (0..500).map(row).collect();
    let mut player = SavedPlayer {
        unshuffled: Some((0..500).rev().collect()),
        ..SavedPlayer::default()
    };
    let queue = |items: &[QueueItem], current| Queue {
        items: items.into(),
        current: Some(current),
    };
    store.save_queue(queue(&items, 0), player.clone());
    store.files().unwrap();
    let behind = Connection::open(home.path().join("data/library.db")).unwrap();
    // Whoever writes a row, a song or the order again covers these marks.
    let mark = || {
        behind
            .execute_batch(
                "UPDATE queue_item SET origin = '\"Autoplay\"'; UPDATE track SET body = 'x';
                 UPDATE note SET value = 'null' WHERE name = 'order'",
            )
            .unwrap();
    };
    let written = || {
        store.files().unwrap();
        let count = |sql: &str| {
            behind
                .query_row(sql, [], |row| row.get::<_, u32>(0))
                .unwrap()
        };
        (
            count("SELECT count(*) FROM queue_item WHERE origin != '\"Autoplay\"'"),
            count("SELECT count(*) FROM track WHERE body != 'x'"),
            count("SELECT count(*) FROM note WHERE name = 'order' AND value != 'null'"),
        )
    };

    mark();
    store.save_queue(queue(&items, 1), player.clone());
    player.position = Duration::from_secs(5);
    store.save_player(player.clone());
    assert_eq!(written(), (0, 0, 0), "the next song, and a place in it");
    items.push(row(500));
    store.save_queue(queue(&items, 1), player.clone());
    assert_eq!(written(), (1, 1, 0), "one at the end");
    mark();
    let moved = items.remove(10);
    items.insert(14, moved);
    store.save_queue(queue(&items, 1), player.clone());
    assert_eq!(
        written(),
        (5, 0, 0),
        "a row that moved, and those it passed"
    );
    mark();
    items.truncate(400);
    player.unshuffled = None;
    store.save_queue(queue(&items, 1), player.clone());
    store.save_player(player.clone());
    assert_eq!(written(), (0, 0, 0), "rows that went");
    drop(store);

    behind
        .execute_batch("DELETE FROM track; UPDATE queue_item SET origin = '\"Manual\"'")
        .unwrap();
    for item in &items {
        let body = serde_json::to_string(&*item.track).unwrap();
        behind
            .execute(
                "INSERT INTO track VALUES (?1, ?2)",
                [&*item.track.id.0, &body],
            )
            .unwrap();
    }
    let (_, saved, _) = open(home.path());
    assert_eq!(saved.queue, queue(&items, 1));
    assert_eq!(saved.player, player);
}

/// A queue changes in every way there is, and each time the next start finds it as it is.
#[test]
fn any_queue_that_was_saved_is_read_again() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, _) = open(home.path());
    let mut dice = Dice(31);
    let (mut items, mut key) = (Vec::new(), 0);
    let mut player = SavedPlayer::default();
    for round in 0..60 {
        for _ in 0..=dice.below(3) {
            let at = dice.below(items.len() + 1);
            match dice.below(5) {
                0 | 1 => {
                    key += 1;
                    let track = song(&format!("s{}", dice.below(24)), "Song", "Ann", None);
                    let origin = Origin::Manual;
                    items.insert(at, QueueItem { key, track, origin });
                }
                2 if at < items.len() => {
                    let item = items.remove(at);
                    items.insert(dice.below(items.len() + 1), item);
                }
                3 => items.truncate(at.max(3)),
                _ => {
                    let keys = items.iter().rev().map(|item| item.key).collect();
                    player.unshuffled = (dice.below(2) == 0).then_some(keys);
                }
            }
        }
        player.position = Duration::from_secs(round);
        let queue = Queue {
            current: (!items.is_empty()).then(|| dice.below(items.len())),
            items: items.clone().into(),
        };
        if dice.below(4) == 0 {
            store.save_player(player.clone());
        }
        store.save_queue(queue.clone(), player.clone());
        store.files().unwrap();
        let (_other, _store, read) = afresh(home.path());
        let keys = |queue: &Queue| -> Vec<(u64, TrackId)> {
            let rows = queue.items.iter();
            rows.map(|item| (item.key, item.track.id.clone())).collect()
        };
        assert_eq!(keys(&read.queue), keys(&queue), "{round}");
        assert_eq!(read.queue.current, queue.current, "{round}");
        assert_eq!(read.player, player, "{round}");
    }
}

/// An older version kept the order of a shuffled queue with the player.
#[test]
fn the_order_an_older_version_kept_is_read() {
    let home = tempfile::tempdir().unwrap();
    drop(open(home.path()));
    let player = SavedPlayer {
        unshuffled: Some(vec![3, 1, 2]),
        ..SavedPlayer::default()
    };
    Connection::open(home.path().join("data/library.db"))
        .unwrap()
        .execute(
            "INSERT INTO note VALUES ('player', ?1)",
            [serde_json::to_string(&player).unwrap()],
        )
        .unwrap();
    let (store, saved, inbox) = open(home.path());
    assert_eq!(saved.player, player);
    store.searched("one".into());
    next(&inbox);
}
