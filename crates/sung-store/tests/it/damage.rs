//! A library in which something was overwritten.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use rusqlite::Connection;
use sung_model::{Edit, Queue, Span, Track, TrackId};
use sung_store::{Event, SavedExplored, SavedHome, SavedPlayer, StoreError};

use crate::edits::Dice;
use crate::import::old_library;
use crate::{next, open, song, try_open};

/// A library with a few hundred songs that is not open. Its file, and what is in it.
fn full(home: &Path) -> Vec<u8> {
    let (store, _saved, inbox) = open(home);
    let songs = (0..300).map(|number| {
        let name = format!("Song {number} with a name that takes some room");
        song(&format!("song{number}"), &name, "Ann", Some("One"))
    });
    store.edit(Edit::CreatePlaylist {
        title: "Mix".into(),
        tracks: songs.collect(),
    });
    for number in 0..40 {
        let name = format!("Liked {number}");
        store.edit(Edit::Like(
            song(&format!("liked{number}"), &name, "Bob", None),
            true,
        ));
    }
    for number in 0..40 {
        while !matches!(next(&inbox), Event::Library(library, _) if library.liked.len() > number) {}
    }
    drop(store);
    let path = home.join("data/library.db");
    Connection::open(&path)
        .unwrap()
        .execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
        .unwrap();
    fs::read(path).unwrap()
}

/// The small lists that are kept as one text each are no less than anything else in the library:
/// none of them is taken for an empty one, which the next change would write over it.
#[test]
fn a_list_that_cannot_be_read_is_kept_and_told() {
    for name in [
        "trims",
        "marks",
        "films",
        "finds",
        "listens",
        "follows",
        "folders",
        "rail",
        "player",
        "order",
        "current",
        "forgotten",
    ] {
        let home = tempfile::tempdir().unwrap();
        let (store, _saved, inbox) = open(home.path());
        store.edit(Edit::Like(song("a", "A", "Ann", None), true));
        while !matches!(next(&inbox), Event::Library(library, _) if library.liked.len() == 1) {}
        drop(store);
        let read = |path: &Path| -> Option<String> {
            let database = Connection::open(path).unwrap();
            let told = "SELECT value FROM note WHERE name = ?1";
            database.query_row(told, [name], |row| row.get(0)).ok()
        };
        let path = home.path().join("data/library.db");
        // "None" is a word that some of them hold, and no reason not to start.
        let put = "INSERT OR REPLACE INTO note VALUES (?1, 'null')";
        Connection::open(&path)
            .unwrap()
            .execute(put, [name])
            .unwrap();
        drop(open(home.path()));
        for ending in ["", "-2"] {
            fs::remove_file(path.with_file_name(format!("library.db.broken{ending}"))).ok();
        }
        // As a later version might write it.
        let kept = r#"[{"of a later version": 1}, "#;
        Connection::open(&path)
            .unwrap()
            .execute("INSERT OR REPLACE INTO note VALUES (?1, ?2)", [name, kept])
            .unwrap();
        for number in ["", "-2"] {
            let (store, saved, _inbox) = open(home.path());
            assert_eq!(saved.trouble.len(), 1, "{name}");
            assert_eq!(saved.library.liked.len(), 1, "{name}");
            let aside = home.path().join(format!("data/library.db.broken{number}"));
            assert!(saved.trouble[0].contains(&*aside.file_name().unwrap().to_string_lossy()));
            assert_eq!(read(&aside).as_deref(), Some(kept), "{name}");
            drop(store);
            // Said once, and a second one does not take the place of the first.
            let (store, again, _inbox) = open(home.path());
            assert_eq!(again.trouble, Vec::<String>::new(), "{name}");
            drop(store);
            Connection::open(&path)
                .unwrap()
                .execute("INSERT OR REPLACE INTO note VALUES (?1, ?2)", [name, kept])
                .unwrap();
        }
    }
}

/// What can be fetched again is not worth a word.
#[test]
fn a_page_that_was_kept_to_be_quick_may_be_unreadable() {
    let home = tempfile::tempdir().unwrap();
    drop(open(home.path()));
    let path = home.path().join("data/library.db");
    for name in ["home", "sight", "place", "explored"] {
        for value in ["'no'", "x'ff'"] {
            let database = Connection::open(&path).unwrap();
            let put = format!("INSERT OR REPLACE INTO note VALUES ('{name}', {value})");
            database.execute(&put, []).unwrap();
        }
    }
    let (store, saved, _inbox) = open(home.path());
    assert_eq!(saved.trouble, Vec::<String>::new());
    assert_eq!((saved.home, saved.sight, saved.place), (None, None, None));
    assert_eq!(store.explored().unwrap(), SavedExplored::default());
}

/// A page of the file at a time is lost, as on a disk that goes bad. Sung starts all the same with
/// the rest, says it once, and keeps the file as it was.
#[test]
fn a_page_that_is_lost_costs_no_more_than_what_was_on_it() {
    const PAGE: usize = 4096;
    let home = tempfile::tempdir().unwrap();
    let whole = full(home.path());
    let path = home.path().join("data/library.db");
    let mut random = Dice(7);
    let (mut told, mut kept, mut all) = (0, 0, 0);
    for page in 0..whole.len() / PAGE {
        for is_noise in [false, true] {
            for file in fs::read_dir(home.path().join("data")).unwrap() {
                let file = file.unwrap().path();
                if file.is_file() {
                    fs::remove_file(file).unwrap();
                }
            }
            let mut bytes = whole.clone();
            for byte in &mut bytes[page * PAGE..][..PAGE] {
                *byte = if is_noise {
                    u8::try_from(random.below(256)).unwrap()
                } else {
                    0
                };
            }
            fs::write(&path, &bytes).unwrap();
            let (store, saved, _inbox) = open(home.path());
            // These may say that they cannot tell.
            store.statistics(Span::All).ok();
            store.calendar().ok();
            drop(store);
            all += 1;
            let liked = saved.library.liked.len();
            if saved.trouble.is_empty() {
                assert_eq!(liked, 40, "page {page} is lost and nobody says so");
                continue;
            }
            told += 1;
            assert_eq!(saved.trouble.len(), 1, "{:?}", saved.trouble);
            let aside = home.path().join("data/library.db.broken");
            assert!(saved.trouble[0].contains(&*aside.file_name().unwrap().to_string_lossy()));
            assert_eq!(fs::read(&aside).unwrap(), bytes, "page {page}");
            kept += usize::from(liked > 0 || !saved.library.playlists.is_empty());
            let (_store, again, _inbox) = open(home.path());
            assert_eq!(again.trouble, Vec::<String>::new(), "page {page}");
            assert_eq!(again.library.liked.len(), liked);
        }
    }
    println!("{told} of {all} were told, {kept} of them kept something");
    assert!(told > 10);
    // Only the first pages tell what is in the file at all.
    assert!(kept + 4 >= told, "{kept} of {told}");
}

/// What was changed last is in a file beside the library until it is closed. Whoever repairs the
/// file that was put aside finds it there.
#[test]
fn the_last_changes_go_aside_with_a_damaged_library() {
    let (home, copy) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    full(home.path());
    let (store, _saved, inbox) = open(home.path());
    store.edit(Edit::Like(song("last", "Last", "Ann", None), true));
    while !matches!(next(&inbox), Event::Library(library, _) if library.liked.len() == 41) {}
    // As it is when the program is ended now.
    let data = copy.path().join("data");
    fs::create_dir_all(&data).unwrap();
    let place = |home: &Path, name: &str| home.join("data").join(name);
    let log = fs::copy(
        place(home.path(), "library.db-wal"),
        data.join("library.db-wal"),
    );
    assert!(log.unwrap() > 0);
    let mut bytes = fs::read(place(home.path(), "library.db")).unwrap();
    let head: Vec<u8> = bytes[..100].to_vec();
    bytes[..100].fill(b'x');
    fs::write(data.join("library.db"), bytes).unwrap();
    let (_store, saved, _inbox) = open(copy.path());
    let said = &saved.trouble[0];
    let start = "The damaged library is kept as library.db.broken. ";
    assert!(said.starts_with(start), "{said}");
    let aside = data.join("library.db.broken");
    let mut bytes = fs::read(&aside).unwrap();
    bytes[..100].copy_from_slice(&head);
    fs::write(&aside, bytes).unwrap();
    let is_there = Connection::open(aside).unwrap().query_row(
        "SELECT count(*) FROM liked WHERE track_id = 'last'",
        [],
        |row| row.get::<_, i64>(0),
    );
    assert_eq!(is_there.unwrap(), 1);
}

/// Another program has the library to itself for the moment. That passes, and the library with all
/// that is in it must not be put aside for it.
#[test]
fn a_library_that_is_locked_is_left_where_it_is() {
    let home = tempfile::tempdir().unwrap();
    let whole = full(home.path());
    let path = home.path().join("data/library.db");
    let other = Connection::open(&path).unwrap();
    other
        .execute_batch("PRAGMA locking_mode = EXCLUSIVE; BEGIN EXCLUSIVE")
        .unwrap();
    assert!(matches!(
        try_open(home.path()),
        Err(StoreError::Database(_))
    ));
    assert!(!home.path().join("data/library.db.broken").exists());
    drop(other);
    assert_eq!(fs::read(&path).unwrap(), whole);
    let (_store, saved, _inbox) = open(home.path());
    assert_eq!(saved.trouble, Vec::<String>::new());
    assert_eq!(saved.library.liked.len(), 40);
}

/// Has a shell run a program that cannot make a file larger than this many bytes. A write beyond
/// fails like one to a full disk. POSIX counts in 512 bytes, the shell of a Mac in 1024.
fn limit(bytes: usize) -> String {
    let blocks = bytes / if cfg!(target_os = "macos") { 1024 } else { 512 };
    format!("trap '' XFSZ; ulimit -f {blocks}; exec \"$0\" \"$@\"")
}

/// A value has to be taken out, and there is no room for the copy that is made before. What cannot
/// be written now can be another time, and until then nothing is lost.
#[test]
fn a_full_disk_costs_nothing() {
    const NAME: &str = "damage::a_full_disk_costs_nothing";
    let given = std::env::args_os().map(PathBuf::from);
    // By itself in a program that may not write any more into a file than this.
    if let Some(home) = given.skip(1).find(|word| word.is_absolute()) {
        let error = try_open(&home).map(drop).unwrap_err();
        assert!(matches!(error, StoreError::Database(_)), "{error:?}");
        return;
    }
    let home = tempfile::tempdir().unwrap();
    assert!(full(home.path()).len() > 80 * 1024);
    let path = home.path().join("data/library.db");
    Connection::open(&path)
        .unwrap()
        .execute("UPDATE track SET body = '{' WHERE id = 'liked7'", [])
        .unwrap();
    let before = fs::read(&path).unwrap();
    let ended = Command::new("sh")
        .args(["-c", &limit(64 << 10)])
        .arg(std::env::current_exe().unwrap())
        .args(["--exact", NAME])
        .arg(home.path())
        .output()
        .unwrap();
    assert!(ended.status.success(), "{ended:?}");
    assert_eq!(fs::read(&path).unwrap(), before);
    // Not even half a copy.
    assert!(!home.path().join("data/library.db.broken").exists());
    let (_store, saved, _inbox) = open(home.path());
    assert_eq!(saved.trouble.len(), 1);
    assert_eq!(saved.library.liked.len(), 39);
    assert_eq!(saved.library.playlists.len(), 1);
}

/// The library is damaged and there is no room for another one, or not for all that is in it. It is
/// left where it is, so the next start finds it and not an empty one.
#[test]
fn a_damaged_library_stays_where_it_is_while_the_disk_is_full() {
    const NAME: &str = "damage::a_damaged_library_stays_where_it_is_while_the_disk_is_full";
    let given = std::env::args_os().map(PathBuf::from);
    if let Some(home) = given.skip(1).find(|word| word.is_absolute()) {
        let error = try_open(&home).map(drop).unwrap_err();
        assert!(matches!(error, StoreError::Database(_)), "{error:?}");
        return;
    }
    let home = tempfile::tempdir().unwrap();
    full(home.path());
    let path = home.path().join("data/library.db");
    let page: i64 = Connection::open(&path)
        .unwrap()
        .query_row(
            "SELECT rootpage FROM sqlite_master WHERE name = 'liked'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let mut bytes = fs::read(&path).unwrap();
    let begin = usize::try_from(page - 1).unwrap() * 4096;
    bytes[begin..][..4096].fill(0xa5);
    fs::write(&path, &bytes).unwrap();
    // Too little for any library, and nearly enough for this one.
    for most in [64 << 10, bytes.len() - (20 << 10)] {
        let ended = Command::new("sh")
            .args(["-c", &limit(most)])
            .arg(std::env::current_exe().unwrap())
            .args(["--exact", NAME])
            .arg(home.path())
            .output()
            .unwrap();
        assert!(ended.status.success(), "{most}: {ended:?}");
        assert!(fs::read(&path).unwrap() == bytes, "{most}");
        for other in ["library.db.broken", "library.db.new"] {
            assert!(!home.path().join("data").join(other).exists(), "{other}");
        }
    }
    let (_store, saved, _inbox) = open(home.path());
    assert_eq!(saved.trouble.len(), 1);
    assert_eq!(saved.library.playlists.len(), 1);
    let aside = home.path().join("data/library.db.broken");
    assert!(fs::read(aside).unwrap() == bytes);
}

/// SQLite reads the names of the columns out of the file and does not notice a letter that is
/// another one. What has such a name is not copied, and everything else is.
#[test]
fn a_column_whose_name_was_damaged_costs_no_more_than_itself() {
    for (name, wrong, words) in [
        // Without the shift the words are as good as before, without the key there is no row.
        ("shift INTEGER", "shifu INTEGER", 1),
        (
            "track_id TEXT PRIMARY KEY, text",
            "trbck_id TEXT PRIMARY KEY, text",
            0,
        ),
    ] {
        let home = tempfile::tempdir().unwrap();
        full(home.path());
        let path = home.path().join("data/library.db");
        let connection = Connection::open(&path).unwrap();
        connection
            .execute("INSERT INTO lyrics VALUES ('song1', 'La', 5)", [])
            .unwrap();
        let page: i64 = connection
            .query_row(
                "SELECT rootpage FROM sqlite_master WHERE name = 'liked'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        connection
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
            .unwrap();
        drop(connection);
        let mut bytes = fs::read(&path).unwrap();
        let places = bytes.windows(name.len()).enumerate();
        let named = places.filter(|(_, part)| *part == name.as_bytes());
        let named: Vec<usize> = named.map(|(at, _)| at).collect();
        // A page that was split leaves what it held in its free room as well.
        assert!(!named.is_empty(), "{name}");
        for at in named {
            bytes[at..][..name.len()].copy_from_slice(wrong.as_bytes());
        }
        // The other damage is what makes Sung look.
        let begin = usize::try_from(page - 1).unwrap() * 4096;
        bytes[begin..][..4096].fill(0xa5);
        fs::write(&path, &bytes).unwrap();

        let (store, saved, _inbox) = open(home.path());
        assert_eq!(saved.trouble.len(), 1, "{name}");
        assert_eq!(saved.library.playlists.len(), 1, "{name}");
        drop(store);
        let aside = home.path().join("data/library.db.broken");
        assert!(fs::read(aside).unwrap() == bytes, "{name}");
        let kept: i64 = Connection::open(&path)
            .unwrap()
            .query_row("SELECT count(*) FROM lyrics", [], |row| row.get(0))
            .unwrap();
        assert_eq!(kept, words, "{name}");
    }
}

/// A page in the middle of the songs is lost. Those before it and those after it are kept, which
/// takes a way through them from both ends.
#[test]
fn songs_on_both_sides_of_a_lost_page_are_kept() {
    let home = tempfile::tempdir().unwrap();
    let mut bytes = full(home.path());
    let path = home.path().join("data/library.db");
    let count = |sql: &str| -> i64 {
        let library = Connection::open(&path).unwrap();
        library.query_row(sql, [], |row| row.get(0)).unwrap()
    };
    let before = count("SELECT count(*) FROM track");
    assert_eq!(before, 340);
    let page = count(
        "SELECT pageno FROM dbstat WHERE name = 'track' AND pagetype = 'leaf' ORDER BY path
         LIMIT 1 OFFSET (SELECT count(*) / 2 FROM dbstat WHERE name = 'track' AND pagetype = 'leaf')",
    );
    let begin = usize::try_from(page - 1).unwrap() * 4096;
    bytes[begin..][..4096].fill(0xa5);
    fs::write(&path, &bytes).unwrap();
    let (store, saved, _inbox) = open(home.path());
    assert_eq!(saved.trouble.len(), 1);
    drop(store);
    let after = count("SELECT count(*) FROM track");
    assert!(
        (before - 60..before).contains(&after),
        "{after} of {before}"
    );
}

/// One wrong letter in the name of a column or a table that is read at the start, and nothing else.
/// That column or table is lost, and nothing else is.
#[test]
fn a_library_opens_when_a_name_is_all_that_was_damaged() {
    for (name, wrong) in [
        (
            "title TEXT NOT NULL, art TEXT,\n    changed",
            "titlf TEXT NOT NULL, art TEXT,\n    changed",
        ),
        ("TABLE playlist_item", "TABLE plbylist_item"),
    ] {
        let home = tempfile::tempdir().unwrap();
        let mut bytes = full(home.path());
        let path = home.path().join("data/library.db");
        let places = bytes.windows(name.len()).enumerate();
        let named = places.filter(|(_, part)| *part == name.as_bytes());
        let named: Vec<usize> = named.map(|(at, _)| at).collect();
        // A page that was split leaves what it held in its free room as well.
        assert!(!named.is_empty(), "{name}");
        for at in named {
            bytes[at..][..name.len()].copy_from_slice(wrong.as_bytes());
        }
        fs::write(&path, &bytes).unwrap();

        let (store, saved, _inbox) = open(home.path());
        assert_eq!(saved.trouble.len(), 1, "{name}: {:?}", saved.trouble);
        assert_eq!(saved.library.liked.len(), 40, "{name}");
        drop(store);
        let data = fs::read_dir(home.path().join("data")).unwrap();
        let mut kept = data.map(|file| file.unwrap().path());
        assert!(
            kept.any(|file| fs::read(file).is_ok_and(|now| now == bytes)),
            "{name}"
        );
        let (_store, again, _inbox) = open(home.path());
        assert_eq!(again.trouble, Vec::<String>::new(), "{name}");
        assert_eq!(again.library.liked.len(), 40, "{name}");
    }
}

/// A saved place beyond every song would be added to the clock at each start.
#[test]
fn a_place_beyond_every_song_is_not_read() {
    let home = tempfile::tempdir().unwrap();
    let (store, _saved, _inbox) = open(home.path());
    store.save_queue(
        Queue::default(),
        SavedPlayer {
            position: Duration::MAX,
            ..SavedPlayer::default()
        },
    );
    store.save_marks(&[
        (TrackId("far".into()), Duration::MAX),
        (TrackId("near".into()), Duration::from_secs(70)),
    ]);
    drop(store);
    let (_store, saved, _inbox) = open(home.path());
    assert_eq!(saved.player.position, Track::LONGEST);
    let near = (TrackId("near".into()), Duration::from_secs(70));
    assert_eq!(saved.marks, [near]);
}

/// Everything in every column, each once, is something it should not be. The app starts all the
/// same, and what is not touched by it is still there.
#[test]
fn a_value_that_makes_no_sense_costs_little() {
    let home = tempfile::tempdir().unwrap();
    old_library(&home.path().join("old"));
    let (store, _saved, inbox) = open(home.path());
    store.import_old(home.path().join("old"));
    while !matches!(next(&inbox), Event::Library(..)) {}
    store.save_trims(&[(TrackId("v1".into()), 2.0)]);
    store.save_marks(&[(TrackId("v1".into()), Duration::from_secs(70))]);
    store.save_home(&SavedHome {
        at: 5,
        shelves: [].into(),
    });
    drop(store);
    let path = home.path().join("data/library.db");
    Connection::open(&path)
        .unwrap()
        .execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
        .unwrap();
    let whole = fs::read(&path).unwrap();
    let database = Connection::open(&path).unwrap();
    let columns: Vec<(String, String)> = database
        .prepare(
            "SELECT m.name, c.name FROM sqlite_master m, pragma_table_info(m.name) c
             WHERE m.type = 'table' AND m.name NOT LIKE 'sqlite_%'",
        )
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    drop(database);
    let nonsense = [
        "''",
        "'x'",
        "'{}'",
        "'[]'",
        "-1",
        "9223372036854775807",
        "1e300",
        "x'ff00fe'",
    ];
    let mut mended = 0;
    for (table, column) in &columns {
        for value in nonsense {
            for ending in ["", "-wal", "-shm"] {
                fs::remove_file(home.path().join(format!("data/library.db{ending}"))).ok();
            }
            fs::write(&path, &whole).unwrap();
            let database = Connection::open(&path).unwrap();
            let changed = database.execute(
                &format!("UPDATE OR IGNORE \"{table}\" SET \"{column}\" = {value}"),
                [],
            );
            drop(database);
            if !matches!(changed, Ok(1..)) {
                continue;
            }
            println!("{table}.{column} = {value}");
            let (store, saved, _inbox) = open(home.path());
            // These may say that they cannot tell.
            store.statistics(Span::All).ok();
            store.calendar().ok();
            drop(store);
            if saved.trouble.is_empty() {
                continue;
            }
            mended += 1;
            assert_eq!(saved.trouble.len(), 1);
            let copy = home.path().join("data/library.db.broken");
            assert!(saved.trouble[0].contains(&*copy.file_name().unwrap().to_string_lossy()));
            // It is whole, with the value in it, and the next start has nothing to say.
            let count = format!("SELECT count(*) FROM \"{table}\"");
            let count = |path: &Path| -> i64 {
                let database = Connection::open(path).unwrap();
                database.query_row(&count, [], |row| row.get(0)).unwrap()
            };
            let is_picture = column == "art";
            assert_eq!(count(&copy) == count(&path), is_picture);
            fs::remove_file(copy).unwrap();
            let (_store, again, _inbox) = open(home.path());
            assert_eq!(again.trouble, Vec::<String>::new());
            // One bad value leaves the other tables alone.
            assert_eq!(
                again.library.playlists.is_empty(),
                table == "playlist" && !is_picture
            );
        }
    }
    assert!(mended > 20);
}
