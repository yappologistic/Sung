//! Queues that are put away and come back.

use std::sync::Arc;
use std::time::Duration;

use sung_model::{Origin, Queue, QueueItem, Repeat, Session};
use sung_store::{Event, SavedPlayer, SavedSession};

use crate::{next_library, open, song};

fn session(songs: usize, current: Option<usize>) -> SavedSession {
    let items = (0..songs).map(|n| QueueItem {
        key: 1_000 + n as u64,
        track: song(&format!("s{n}"), &format!("Song {n}"), "Ann", None),
        origin: if n % 3 == 0 {
            Origin::Manual
        } else {
            Origin::Collection
        },
    });
    SavedSession {
        queue: Queue {
            items: items.collect(),
            current,
        },
        player: SavedPlayer {
            position: Duration::from_millis(61_234),
            repeat: Repeat::All,
            unshuffled: Some(vec![1_002, 1_000, 1_001]),
            ..SavedPlayer::default()
        },
        speed: 125,
        autoplay: false,
    }
}

#[test]
fn a_queue_comes_back_as_it_was_after_a_restart() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    let away = session(3, Some(1));
    store.save_session(" Friday ".into(), away.clone());
    let id = next_library(&inbox).sessions[0].id;
    drop(store);
    // Nothing else names these songs, and they are not tidied away.
    drop(open(home.path()));
    let (store, saved, inbox) = open(home.path());
    let [kept] = &*saved.library.sessions else {
        panic!()
    };
    assert_eq!((kept.id, &*kept.name, kept.songs), (id, "Friday", 3));
    assert_eq!(kept.track.as_ref().unwrap().id.0, "s1".into());
    assert_eq!(kept.at, Duration::from_millis(61_234));
    assert_eq!(store.session(id).unwrap().unwrap(), away);

    let other = session(2, None);
    store.save_session("Later".into(), other);
    let order = |library: &sung_model::Library| -> Vec<Arc<str>> {
        library
            .sessions
            .iter()
            .map(|session| session.name.clone())
            .collect()
    };
    assert_eq!(
        order(&next_library(&inbox)),
        ["Later".into(), "Friday".into()]
    );
    store.update_session(id, session(5, Some(4)));
    let library = next_library(&inbox);
    assert_eq!(order(&library), ["Friday".into(), "Later".into()]);
    assert_eq!(library.sessions[0].songs, 5);
    store.rename_session(id, "  ".into());
    store.rename_session(id, "x".repeat(500).into());
    assert_eq!(next_library(&inbox).sessions[0].name.len(), Session::NAME);
    store.delete_session(id);
    assert_eq!(order(&next_library(&inbox)), ["Later".into()]);
    assert_eq!(store.session(id).unwrap(), None);
}

#[test]
fn a_very_long_queue_is_cut_around_its_song_and_there_is_an_end_to_them() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    for (current, first, place) in [
        (Some(300), 100, Some(200)),
        (Some(1_500), 500, Some(1_000)),
        (Some(50), 0, Some(50)),
        (Some(2_499), 500, Some(1_999)),
        (None, 0, None),
    ] {
        store.save_session("Long".into(), session(2_500, current));
        let id = next_library(&inbox).sessions[0].id;
        let queue = store.session(id).unwrap().unwrap().queue;
        assert_eq!(queue.items.len(), Session::SONGS);
        assert_eq!((queue.items[0].key, queue.current), (1_000 + first, place));
    }
    for _ in 0..20 {
        store.save_session("Short".into(), session(1, Some(0)));
    }
    drop(store);
    let refused = inbox
        .try_iter()
        .filter(|event| matches!(event, Event::Failed(_)));
    assert_eq!(refused.count(), 5);
    assert_eq!(open(home.path()).1.library.sessions.len(), Session::MOST);
}
