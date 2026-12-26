//! What the library throws away when it is opened, and what it must not.

use std::path::Path;
use std::time::{Duration, SystemTime};

use rusqlite::Connection;
use sung_store::Play;

use crate::{open, song};

/// A closed library that has played one song, `a`.
fn library(home: &Path) -> Connection {
    let (store, ..) = open(home);
    store.played(Play {
        track: song("a", "A", "Ann", None),
        at: SystemTime::now(),
        listened: Duration::from_secs(60),
        finished: true,
    });
    drop(store);
    Connection::open(home.join("data/library.db")).unwrap()
}

/// Opens it as the next start does, and closes it.
fn start(home: &Path) {
    let (store, saved, _) = open(home);
    assert_eq!(saved.trouble, Vec::<String>::new());
    drop(store);
}

/// A song that only the queue names is played on after a restart, and one that only an older version
/// of a playlist names comes back with it.
#[test]
fn a_song_stays_while_anything_names_it() {
    let home = tempfile::tempdir().unwrap();
    let database = library(home.path());
    database
        .execute_batch(
            "INSERT INTO track SELECT value, json_set(body, '$.id', value)
                 FROM track, json_each('[\"queued\", \"before\", \"nobody\"]') WHERE track.id = 'a';
             INSERT INTO queue_item VALUES (0, 0, 'queued', '\"Manual\"');
             INSERT INTO playlist (id, title, changed) VALUES ('p', 'P', 1);
             INSERT INTO version (playlist_id, at, title, songs, tracks)
                 VALUES ('p', 1, 'P', 1, '[\"before\"]');",
        )
        .unwrap();
    start(home.path());
    let left: String = database
        .query_row(
            "SELECT group_concat(id, ' ') FROM (SELECT id FROM track ORDER BY id)",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(left, "a before queued");
}

/// These three only ever grow, by a row for each song, page or search.
#[test]
fn what_only_grows_loses_its_oldest_rows() {
    let home = tempfile::tempdir().unwrap();
    let database = library(home.path());
    let rows = |table: &str| -> (i64, i64, i64) {
        let sql = format!("SELECT count(*), min(at), max(at) FROM {table}");
        let row = |row: &rusqlite::Row<'_>| Ok((row.get(0)?, row.get(1)?, row.get(2)?));
        database.query_row(&sql, [], row).unwrap()
    };
    let page = &sung_testkit::snapshot(sung_testkit::State::Playing)
        .library
        .pins[0];
    let page = serde_json::to_string(page).unwrap().replace('\'', "''");
    for (table, most, more) in [
        (
            "play",
            200_000,
            "SELECT 'a', at - n, 1, 0, 0 FROM play, many",
        ),
        (
            "recent",
            100,
            &format!("SELECT 'r' || n, 1000 - n, '{page}' FROM many"),
        ),
        ("search", 100, "SELECT 's' || n, 1000 - n FROM many"),
    ] {
        let sql = format!(
            "WITH RECURSIVE many(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM many WHERE n < {})
             INSERT INTO {table} {more}",
            most + 50
        );
        database.execute_batch(&sql).unwrap();
        let (before, oldest, last) = rows(table);
        assert!(before >= most + 50);
        start(home.path());
        let (after, first, still) = rows(table);
        // The one at the limit stays, and so does what is as old.
        assert_eq!(after, most + 1, "{table}");
        assert!(first > oldest && still == last, "{table}");
    }
}

/// A second library that is damaged does not take the place of the first one that was put aside.
#[test]
fn each_damaged_library_is_kept() {
    let home = tempfile::tempdir().unwrap();
    drop(library(home.path()));
    let path = home.path().join("data/library.db");
    for (words, aside) in [
        ("the first one, which is no database", "library.db.broken"),
        (
            "the second one, which is none either",
            "library.db.broken-2",
        ),
    ] {
        std::fs::write(&path, words).unwrap();
        let (store, saved, _) = open(home.path());
        assert_eq!(saved.trouble.len(), 1);
        drop(store);
        let kept = std::fs::read(path.with_file_name(aside)).unwrap();
        assert_eq!(kept, words.as_bytes(), "{aside}");
    }
    let first = std::fs::read(path.with_file_name("library.db.broken")).unwrap();
    assert!(first.starts_with(b"the first one"));
}

/// The file that is kept of a damaged library names the pictures of its playlists. They are the
/// person's own, and are no use to anybody without it, nor it without them.
#[test]
fn the_pictures_of_a_damaged_library_are_kept_with_it() {
    let home = tempfile::tempdir().unwrap();
    drop(library(home.path()));
    let covers = home.path().join("data/covers");
    std::fs::create_dir_all(&covers).unwrap();
    std::fs::write(covers.join("a.jpg"), "picture").unwrap();
    let path = home.path().join("data/library.db");
    std::fs::write(&path, "no database").unwrap();
    for _ in 0..2 {
        drop(open(home.path()));
        assert!(covers.join("a.jpg").exists());
    }
    // Once it is thrown away, nothing names them.
    std::fs::remove_file(path.with_file_name("library.db.broken")).unwrap();
    drop(open(home.path()));
    assert!(!covers.join("a.jpg").exists());
}
