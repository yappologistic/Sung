//! What the columns of a list say.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, params};
use sung_model::{Edit, Known, Tags, TrackId};
use sung_store::{Play, Store};

use crate::files::file;
use crate::{next_library, open, song};

const DAY: u64 = 86_400_000;

fn now() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    u64::try_from(now.as_millis()).unwrap()
}

fn known(store: &Store, id: &str) -> Known {
    let table = store.table().unwrap();
    table.of(&TrackId(id.into())).cloned().unwrap_or_default()
}

/// Every play is counted and the last one is known, whatever order they come in.
#[test]
fn plays_are_counted_for_every_song() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    let mut wanted: HashMap<String, (u32, u64)> = HashMap::new();
    let (mut seed, start) = (3_u64, now() - 300 * DAY);
    for round in 0..200_u64 {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        let id = format!("s{}", (seed >> 33) % 9);
        let at = start + (seed >> 40) % (200 * DAY) + round;
        store.played(Play {
            track: song(&id, &id, "Ann", None),
            at: UNIX_EPOCH + Duration::from_millis(at),
            listened: Duration::from_secs(60),
            finished: true,
        });
        let known = wanted.entry(id).or_default();
        *known = (known.0 + 1, known.1.max(at));
    }
    // Written in order, so what comes last says that all of it is there.
    store.edit(Edit::Like(song("end", "End", "Ann", None), true));
    while next_library(&inbox).liked.is_empty() {}
    for (id, (plays, last)) in wanted {
        let known = known(&store, &id);
        assert_eq!((known.plays, known.heard), (plays, Some(last)), "{id}");
        assert_eq!(
            known.added, None,
            "a song that is only heard is not in the library"
        );
    }
}

#[test]
fn a_song_came_when_it_first_was_in_the_library() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    let before = now();
    let ann = song("ann", "Ann", "Ann", None);
    store.edit(Edit::CreatePlaylist {
        title: "List".into(),
        tracks: vec![Arc::clone(&ann)],
    });
    next_library(&inbox);
    let added = known(&store, "ann").added.unwrap();
    assert!((before..=now()).contains(&added));
    // Until the clock says something else.
    while now() <= added {
        std::thread::yield_now();
    }
    // Liked later, it is as old as it was.
    store.edit(Edit::Like(Arc::clone(&ann), true));
    next_library(&inbox);
    assert_eq!(known(&store, "ann").added, Some(added));
    store.edit(Edit::Like(ann, false));
    next_library(&inbox);
    assert_eq!(known(&store, "ann").added, Some(added));
}

/// A file that was taken out of the library is in no table until it is let back in.
#[test]
fn a_file_taken_out_has_no_line() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    let mut own = file("/m/a.flac", "A", "Ann", "First", "Ann");
    own.tags.year = Some(2003);
    let id = own.track.id.clone();
    store.keep_files(vec![own]);
    for (hide, year) in [(true, None), (false, Some(2003))] {
        store.hide_files(vec![id.clone()], hide);
        // Written in order, so what comes last says that all of it is there.
        store.edit(Edit::Like(song("end", "End", "Ann", None), hide));
        while next_library(&inbox).liked.is_empty() == hide {}
        let table = store.table().unwrap();
        assert_eq!(table.of(&id).and_then(|known| known.year), year);
    }
}

/// A library from before arrivals were noted: a like says when, a file is as old as its last
/// change, and a like that was copied without a time says nothing.
#[test]
fn songs_from_before_are_as_old_as_can_be_known() {
    let home = tempfile::tempdir().unwrap();
    let like = now() - 40 * DAY;
    {
        let (store, _, inbox) = open(home.path());
        let mut own = file("/m/a.flac", "A", "Ann", "First", "Ann");
        own.stamp = "1600000000.5:77|".into();
        own.tags = Tags {
            year: Some(2003),
            genre: Some("Dub".into()),
            ..Tags::default()
        };
        store.keep_files(vec![own]);
        store.keep_tags(vec![(
            TrackId("old".into()),
            Tags {
                year: Some(1999),
                genre: Some("Jazz".into()),
                ..Tags::default()
            },
        )]);
        for id in ["old", "copied"] {
            store.edit(Edit::Like(song(id, id, "Ann", None), true));
        }
        while next_library(&inbox).liked.len() < 2 {}
    }
    let path = home.path().join("data/library.db");
    let connection = Connection::open(&path).unwrap();
    connection.execute_batch("DROP TABLE arrived").unwrap();
    for (id, at) in [("old", i64::try_from(like).unwrap()), ("copied", 7)] {
        let set = "UPDATE liked SET at = ?2 WHERE track_id = ?1";
        assert_eq!(connection.execute(set, params![id, at]).unwrap(), 1);
    }
    drop(connection);
    let (store, _, inbox) = open(home.path());
    let own = known(&store, "local_/m/a.flac");
    assert_eq!(own.added, Some(1_600_000_000_000));
    assert_eq!((own.year, own.genre.as_deref()), (Some(2003), Some("Dub")));
    let old = known(&store, "old");
    assert_eq!((old.added, old.year), (Some(like), Some(1999)));
    assert_eq!(old.genre.as_deref(), Some("Jazz"));
    assert_eq!(known(&store, "copied").added, None);
    // The file does not become new because somebody likes it now.
    let track = song("local_/m/a.flac", "A", "Ann", Some("First"));
    store.edit(Edit::Like(track, true));
    while next_library(&inbox).liked.len() < 3 {}
    let own = known(&store, "local_/m/a.flac");
    assert_eq!(own.added, Some(1_600_000_000_000));
}
