use std::fs;
use std::path::Path;
use std::time::Duration;

use serde_json::json;
use sung_model::{CollectionKind, Edit, Origin, Source, Span, Track, TrackId};
use sung_store::{Event, Report};

use crate::{next, open, song, titles};

/// A small library in the C++ version's form, with the kinds of rows found in real ones.
pub(crate) fn old_library(directory: &Path) {
    fs::create_dir_all(directory.join("lyrics")).unwrap();
    let full = json!({"id": "v1", "videoId": "v1", "kind": "song", "title": "Full",
        "artist": "Ann, Bob", "artistId": "UCann", "album": "One", "albumId": "MPone",
        "art": "https://example.org/1.jpg", "duration": "3:45", "seconds": 225,
        "explicit": true, "_queueOrigin": "autoplay"});
    let text_only = json!({"id": "v2", "title": "Text", "artist": "Ann", "artistId": "UCann",
        "seconds": 0, "duration": "1:02:03"});
    let server = json!({"id": "sub_9", "title": "Server", "artist": "Cy", "remoteId": "9"});
    let apple = json!({"id": "am_5", "title": "Apple", "artist": "Dee", "duration": ""});
    let damaged = json!({"title": "No id"});
    let library = json!({
        "favorites": [full, text_only, damaged],
        "playlists": [
            {"id": "p1", "title": "Mix", "tracks": [server, full, server]},
            {"id": "p2", "title": "Smart", "tracks": [], "rules": {"any": []}}],
        "history": [apple, full],
        "lastPlayed": {"am_5": 0, "v1": 1_700_000_500},
        "plays": [{"at": 1_700_000_500, "id": "v1", "title": "Full", "artist": "Ann, Bob",
            "album": "One", "seconds": 225}],
        "listeningDays": {"2020-01-01": [600, 3], "2099-01-01": [600, 3]},
        "musicFolders": ["/music", "/music/within", "relative"],
        "localTracks": [
            {"id": "local_1", "title": "File", "localPath": "/music/1.flac"},
            {"id": "local_2", "title": "Lost", "artist": "Ann"}],
        "queue": [text_only, full], "index": 1, "position": 85_854,
        "lyricOffsets": {"v1": -250}});
    fs::write(directory.join("library.json"), library.to_string()).unwrap();
    fs::write(directory.join("lyrics/v1.lrc"), "[00:01.00]la").unwrap();
}

#[test]
fn the_old_library_is_copied_once_and_never_touched() {
    let home = tempfile::tempdir().unwrap();
    let old = home.path().join("old");
    old_library(&old);
    let before = fs::read(old.join("library.json")).unwrap();
    let copies = || fs::read_dir(&old).unwrap().count();
    let count = copies();

    let (store, saved, inbox) = open(home.path());
    assert_eq!(saved.library.importable.as_deref(), Some(&*old));
    store.import_old(old.clone());
    let Event::Library(library, _) = next(&inbox) else {
        panic!("expected the library")
    };
    let Event::Imported(report) = next(&inbox) else {
        panic!("expected a report")
    };
    let expected = Report {
        liked: 2,
        playlists: 1,
        plays: 2,
        skipped: 2,
    };
    assert_eq!(report, expected);
    assert_eq!(library.importable, None);
    let Event::Files(files) = next(&inbox) else {
        panic!("expected the files")
    };
    let [folder] = &*files.folders else {
        panic!("expected one folder")
    };
    assert_eq!(
        (&*folder.path, folder.songs, files.songs),
        (Path::new("/music"), 1, 1)
    );
    // Without a stamp, so that the first look reads it anew.
    let known = store.files().unwrap();
    assert_eq!(
        known,
        [(
            "/music/1.flac".into(),
            TrackId("local_1".into()),
            String::new(),
            false
        )]
    );

    assert_eq!(titles(&library.liked), ["Full", "Text"]);
    let full = &library.liked[0];
    assert_eq!(full.duration, Some(Duration::from_secs(225)));
    assert_eq!(full.artists[0].id.as_deref(), Some("UCann"));
    assert!(full.explicit);
    assert_eq!(library.liked[1].duration, Some(Duration::from_secs(3723)));
    // Grouped by the artist's page, under the artist's own name and not "Ann, Bob".
    assert!(library.artists.iter().any(|artist| &*artist.title == "Ann"));
    assert_eq!(library.artists.len(), 2);
    assert_eq!(&*library.playlists[0].detail, "3 songs");
    // A date is known for one and unknown for the other.
    assert_eq!(titles(&library.history), ["Full", "Apple"]);
    assert_eq!(library.history[1].source, Source::AppleMusic);
    assert_eq!(library.history[1].duration, None);
    assert_eq!(library.recent[0].id.kind, CollectionKind::Album);
    let words = store.lyrics(&full.id).unwrap();
    assert_eq!(
        (words.text.as_deref(), words.shift),
        (Some("[00:01.00]la"), 250)
    );

    store.import_old(old.clone());
    let Event::Imported(again) = next(&inbox) else {
        panic!("a second import changed the library")
    };
    assert_eq!(
        again,
        Report {
            skipped: expected.skipped,
            ..Report::default()
        }
    );
    drop(store);
    assert_eq!(fs::read(old.join("library.json")).unwrap(), before);
    assert_eq!(copies(), count);

    let (_store, saved, _inbox) = open(home.path());
    assert_eq!(saved.queue.current, Some(1));
    assert_eq!(saved.queue.items[1].origin, Origin::Autoplay);
    assert_eq!(saved.player.position, Duration::from_millis(85_854));
    let database = rusqlite::Connection::open(home.path().join("data/library.db")).unwrap();
    let days: Vec<String> = database
        .prepare("SELECT day FROM play_day")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(days, ["2020-01-01"]);
}

#[test]
fn an_import_does_not_replace_what_is_already_here() {
    let home = tempfile::tempdir().unwrap();
    let old = home.path().join("old");
    old_library(&old);
    let (store, _saved, inbox) = open(home.path());
    store.edit(Edit::Like(song("new", "New", "Eve", None), true));
    next(&inbox);
    store.import_old(old);
    let Event::Library(library, _) = next(&inbox) else {
        panic!("expected the library")
    };
    assert_eq!(library.liked.len(), 3);
}

#[test]
fn a_file_that_is_no_library_is_refused_with_a_reason() {
    let home = tempfile::tempdir().unwrap();
    let old = home.path().join("old");
    fs::create_dir_all(&old).unwrap();
    fs::write(old.join("library.json"), "[1, 2").unwrap();
    let (store, _saved, inbox) = open(home.path());
    store.import_old(old);
    let Event::Failed(why) = next(&inbox) else {
        panic!("expected a failure")
    };
    assert_eq!(why, "That file is not a Sung library.");
}

/// Numbers at the end of what a number can be, a file with words that is far too long, and a day
/// that is none.
#[test]
fn numbers_that_make_no_sense_are_read_without_harm() {
    let home = tempfile::tempdir().unwrap();
    let old = home.path().join("old");
    fs::create_dir_all(old.join("lyrics")).unwrap();
    let row = |id: &str| json!({"id": id, "title": id, "seconds": 1e300, "duration": "3:45"});
    let huge = 999_999_999_u64 * 86_400;
    let plays: Vec<_> = [i64::MIN, -1, 1_700_000_000, i64::MAX]
        .iter()
        .map(|at| json!({"at": at, "id": "v1", "title": "v1"}))
        .collect();
    let library = json!({
        "favorites": [row("v1"), json!({"id": "v2", "title": "v2", "seconds": huge})],
        "history": [row("v3")],
        "lastPlayed": {"v3": i64::MIN},
        "plays": plays,
        "listeningDays": {"2020-01-01": [i64::MAX, i64::MAX], "2020-01-02": [i64::MIN, -5],
            "never": [600, 3]},
        "queue": [row("v1")], "index": u64::MAX, "position": u64::MAX,
        "lyricOffsets": {"v1": i64::MIN, "v2": 10_001, "v3": 10_000}});
    fs::write(old.join("library.json"), library.to_string()).unwrap();
    fs::write(old.join("lyrics/v1.lrc"), "la".repeat(1 << 20)).unwrap();
    let (store, _saved, inbox) = open(home.path());
    store.import_old(old);
    let Event::Library(library, _) = next(&inbox) else {
        panic!("expected the library")
    };
    assert!(library.liked.iter().all(|track| track.duration.is_none()));
    assert_eq!(store.lyrics(&TrackId("v1".into())).unwrap().text, None);
    let shifts = ["v1", "v2", "v3"].map(|id| store.lyrics(&TrackId(id.into())).unwrap().shift);
    assert_eq!(shifts, [0, 0, -10_000]);
    let found = store.statistics(Span::All).unwrap();
    assert!(found.time <= Duration::from_hours(25), "{:?}", found.time);
    // Nothing is dated in the future.
    let day = store.calendar().unwrap();
    assert!(!format!("{day:?}").contains("292278994"));
    drop(store);
    let (_store, saved, _inbox) = open(home.path());
    assert_eq!(saved.trouble, Vec::<String>::new());
    assert_eq!(saved.player.position, Track::LONGEST);
    assert_eq!(saved.queue.current, None);
}

/// The person imports, deletes a playlist that came along, and imports again.
#[test]
fn a_playlist_that_was_deleted_does_not_stop_another_import() {
    let home = tempfile::tempdir().unwrap();
    let old = home.path().join("old");
    old_library(&old);
    let (store, _saved, inbox) = open(home.path());
    store.import_old(old.clone());
    let list = loop {
        if let Event::Library(library, _) = next(&inbox) {
            break library.playlists[0].id.clone();
        }
    };
    store.edit(Edit::DeletePlaylist(list));
    store.edit(Edit::Like(song("new", "New", "Eve", None), true));
    store.import_old(old);
    let mut reports = 0;
    while reports < 2 {
        match next(&inbox) {
            Event::Imported(_) => reports += 1,
            Event::Failed(why) => panic!("{why}"),
            _ => {}
        }
    }
}
