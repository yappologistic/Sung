use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt as _;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use sung_model::{
    CollectionId, CollectionKind, Crop, Edit, Origin, PageBody, Queue, QueueItem, Repeat, TrackId,
};
use sung_store::{Event, Loudness, Place, Play, SavedPlayer, Sight};

use crate::{next, next_library, open, song, titles};

fn playlist_id(id: &str) -> CollectionId {
    CollectionId {
        kind: CollectionKind::Playlist,
        id: id.into(),
    }
}

#[test]
fn likes_come_back_newest_first_and_only_changed_lists_are_new() {
    let home = tempfile::tempdir().unwrap();
    let (store, saved, inbox) = open(home.path());
    assert!(saved.library.ready);
    store.edit(Edit::Like(song("a", "Alpha", "Ann", Some("One")), true));
    next_library(&inbox);
    store.edit(Edit::Like(song("b", "Beta", "Bob", None), true));
    let library = next_library(&inbox);
    assert_eq!(titles(&library.liked), ["Beta", "Alpha"]);
    assert!(library.likes(&TrackId("a".into())));
    assert_eq!(library.albums.len(), 1);
    assert_eq!(library.artists.len(), 2);

    store.searched("beta".into());
    let after = next_library(&inbox);
    assert!(Arc::ptr_eq(&library.liked, &after.liked));
    assert_eq!(&*after.searches, ["beta".into()]);

    store.edit(Edit::Like(song("a", "Alpha", "Ann", None), false));
    assert_eq!(titles(&next_library(&inbox).liked), ["Beta"]);
    drop(store);
    let (_store, saved, _inbox) = open(home.path());
    assert_eq!(titles(&saved.library.liked), ["Beta"]);
}

#[test]
fn a_playlist_is_edited_deleted_and_brought_back() {
    let home = tempfile::tempdir().unwrap();
    let (store, _saved, inbox) = open(home.path());
    let [a, b, c] = ["a", "b", "c"].map(|id| song(id, id, "Ann", None));
    store.edit(Edit::CreatePlaylist {
        title: "Mix".into(),
        tracks: vec![Arc::clone(&a), b, Arc::clone(&a)],
    });
    let Event::Playlist(made) = next(&inbox) else {
        panic!("expected the playlist")
    };
    let id = made.summary.id;
    assert_eq!(titles(&made.tracks), ["a", "b", "a"]);
    assert_eq!(&*next_library(&inbox).playlists[0].detail, "3 songs");

    store.edit(Edit::AddToPlaylist {
        id: id.clone(),
        tracks: vec![c],
    });
    store.edit(Edit::MoveInPlaylist {
        id: id.clone(),
        from: 3,
        to: 0,
    });
    // The song moved, so this names the wrong one and must do nothing.
    store.edit(Edit::RemoveFromPlaylist {
        id: id.clone(),
        index: 0,
        track: a.id.clone(),
    });
    store.edit(Edit::RemoveFromPlaylist {
        id: id.clone(),
        index: 1,
        track: a.id.clone(),
    });
    store.edit(Edit::DeletePlaylist(id.clone()));
    while !next_library(&inbox).playlists.is_empty() {}
    assert_eq!(store.collection(&id).unwrap(), None);
    store.undelete(id.clone());
    assert_eq!(&*next_library(&inbox).playlists[0].title, "Mix");
    let Some(PageBody::Playlist(found)) = store.collection(&id).unwrap() else {
        panic!("expected the playlist")
    };
    assert_eq!(titles(&found.tracks), ["c", "b", "a"]);
}

#[test]
fn songs_without_a_page_of_their_own_still_have_an_album_and_an_artist() {
    let home = tempfile::tempdir().unwrap();
    let (store, _saved, inbox) = open(home.path());
    store.edit(Edit::Like(song("a", "Alpha", "Ann", Some("One")), true));
    store.edit(Edit::Like(song("b", "Beta", "Ann", Some("One")), true));
    let mut library = next_library(&inbox);
    while library.liked.len() < 2 {
        library = next_library(&inbox);
    }
    let Some(PageBody::Album(album)) = store.collection(&library.albums[0].id).unwrap() else {
        panic!("expected an album")
    };
    assert_eq!(titles(&album.tracks), ["Alpha", "Beta"]);
    let Some(PageBody::Artist(artist)) = store.collection(&library.artists[0].id).unwrap() else {
        panic!("expected an artist")
    };
    assert_eq!(artist.popular.len(), 2);
    assert_eq!(artist.shelves[0].items.len(), 1);
    assert_eq!(store.collection(&playlist_id("nope")).unwrap(), None);
}

#[test]
fn what_was_known_about_a_song_is_not_forgotten() {
    let home = tempfile::tempdir().unwrap();
    let (store, _saved, inbox) = open(home.path());
    store.edit(Edit::Like(song("a", "Alpha", "Ann", Some("One")), true));
    next_library(&inbox);
    let mut less = (*song("a", "Alpha", "Ann", None)).clone();
    less.duration = None;
    store.played(Play {
        track: Arc::new(less),
        at: SystemTime::now(),
        listened: Duration::from_secs(9),
        finished: false,
    });
    let library = next_library(&inbox);
    assert_eq!(titles(&library.history), ["Alpha"]);
    assert_eq!(library.history[0].duration, Some(Duration::from_secs(200)));
    assert!(library.history[0].album.is_some());
}

#[test]
fn the_queue_and_the_player_are_as_they_were_left() {
    let home = tempfile::tempdir().unwrap();
    let (store, saved, _inbox) = open(home.path());
    assert_eq!(saved.queue, Queue::default());
    let track = song("a", "Alpha", "Ann", None);
    // The same song twice: only the key says which one is playing.
    let items = [7, u64::MAX].map(|key| QueueItem {
        key,
        track: Arc::clone(&track),
        origin: Origin::Collection,
    });
    let queue = Queue {
        items: items.into(),
        current: Some(1),
    };
    let player = SavedPlayer {
        position: Duration::from_millis(61_234),
        volume: 0.25,
        muted: true,
        repeat: Repeat::All,
        unshuffled: Some(vec![u64::MAX, 7]),
    };
    store.save_queue(Queue::default(), SavedPlayer::default());
    store.save_queue(queue.clone(), SavedPlayer::default());
    store.save_player(player.clone());
    drop(store);
    let (_store, saved, _inbox) = open(home.path());
    assert_eq!(saved.queue, queue);
    assert_eq!(saved.player, player);
}

#[test]
fn a_damaged_library_is_kept_and_a_newer_one_is_left_alone() {
    let home = tempfile::tempdir().unwrap();
    let data = home.path().join("data");
    fs::create_dir_all(&data).unwrap();
    let garbage = "not a database at all, just some words. ".repeat(40);
    fs::write(data.join("library.db"), &garbage).unwrap();
    let (store, saved, _inbox) = open(home.path());
    assert_eq!(saved.trouble.len(), 1);
    drop(store);
    assert_eq!(
        fs::read_to_string(data.join("library.db.broken")).unwrap(),
        garbage
    );

    let newer = rusqlite::Connection::open(data.join("library.db")).unwrap();
    newer.pragma_update(None, "user_version", 99).unwrap();
    drop(newer);
    let dirs = sung_store::Dirs {
        config: home.path().join("config"),
        data,
        old: None,
    };
    assert!(sung_store::Store::open(&dirs, |_| {}).is_err());
}

#[test]
fn loudness_is_kept_for_a_bounded_number_of_songs() {
    let home = tempfile::tempdir().unwrap();
    let (store, _saved, _inbox) = open(home.path());
    let loud = |integrated| Loudness {
        integrated,
        peak: -1.5,
    };
    store.keep_loudness(TrackId("a".into()), loud(-9.0));
    store.keep_loudness(TrackId("a".into()), loud(-9.5));
    drop(store);
    let path = home.path().join("data/library.db");
    let count = |database: &rusqlite::Connection| -> i64 {
        let count = "SELECT count(*) FROM loudness";
        database.query_row(count, [], |row| row.get(0)).unwrap()
    };
    let database = rusqlite::Connection::open(&path).unwrap();
    assert_eq!(count(&database), 1);
    database
        .execute_batch(
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 19999)
             INSERT INTO loudness SELECT 'old' || i, -9, -1, i FROM n;",
        )
        .unwrap();
    let (store, _saved, _inbox) = open(home.path());
    assert_eq!(
        store.loudness(&TrackId("a".into())).unwrap(),
        Some(loud(-9.5))
    );
    assert_eq!(store.loudness(&TrackId("b".into())).unwrap(), None);
    store.keep_loudness(TrackId("b".into()), loud(-20.0));
    drop(store);
    assert_eq!(count(&database), 19_001);
    let (store, _saved, _inbox) = open(home.path());
    // The oldest went.
    assert_eq!(store.loudness(&TrackId("old1".into())).unwrap(), None);
    assert!(
        store
            .loudness(&TrackId("old1001".into()))
            .unwrap()
            .is_some()
    );
    assert_eq!(
        store.loudness(&TrackId("b".into())).unwrap(),
        Some(loud(-20.0))
    );
}

#[test]
fn how_a_song_begins_and_ends_is_kept() {
    let home = tempfile::tempdir().unwrap();
    let (store, _saved, _inbox) = open(home.path());
    let of = |millis: [u64; 4]| {
        let [before, rises, fades, after] = millis.map(Duration::from_millis);
        sung_store::Edges {
            before,
            rises,
            fades,
            after,
        }
    };
    let id = TrackId("a".into());
    store.keep_edges(id.clone(), of([1, 2, 3, 4]));
    store.keep_edges(id.clone(), of([450, 0, 6_400, 1_050]));
    drop(store);
    let (store, _saved, _inbox) = open(home.path());
    assert_eq!(store.edges(&id).unwrap(), Some(of([450, 0, 6_400, 1_050])));
    assert_eq!(store.edges(&TrackId("b".into())).unwrap(), None);
}

/// Every version of the library there was, made from the one of now by taking away what came later.
#[test]
fn a_library_of_any_earlier_version_gets_what_was_added_since() {
    const THIRD: &str = "DROP TABLE fact; DROP TABLE pin; DROP TABLE smart; DROP TABLE session;
        DROP TABLE version; DROP INDEX play_at;";
    const FOURTH: &str = "DROP TABLE file; DROP TABLE folder; DROP TABLE edges;";
    const FIFTH: &str = "DROP TABLE edges;";
    for (version, later) in [
        (1, format!("DROP TABLE loudness; {THIRD} {FOURTH}")),
        (2, format!("{THIRD} {FOURTH}")),
        (3, FOURTH.to_owned()),
        (4, FIFTH.to_owned()),
    ] {
        let home = tempfile::tempdir().unwrap();
        let (store, _saved, inbox) = open(home.path());
        store.edit(Edit::Like(song("a", "Alpha", "Ann", None), true));
        next_library(&inbox);
        drop(store);
        let database = rusqlite::Connection::open(home.path().join("data/library.db")).unwrap();
        database
            .execute_batch(&format!("{later} PRAGMA user_version = {version};"))
            .unwrap();
        let (store, saved, inbox) = open(home.path());
        assert_eq!(saved.trouble, Vec::<String>::new());
        assert_eq!(titles(&saved.library.liked), ["Alpha"]);
        assert_eq!(store.loudness(&TrackId("a".into())).unwrap(), None);
        assert_eq!(store.edges(&TrackId("a".into())).unwrap(), None);
        drop(store);
        assert_eq!(inbox.try_iter().count(), 0);
    }
}

#[test]
fn words_of_the_persons_own_have_an_end() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    let id = |number: usize| TrackId(format!("song-{number}").into());
    let words = "a".repeat(1 << 20);
    for number in 0..8 {
        store.save_words(id(number), Some(words.clone()));
    }
    store.save_shift(id(8), -40);
    // The ninth is one too many, also a small one.
    store.save_words(id(8), Some("a".into()));
    assert!(matches!(next(&inbox), Event::Failed(why) if why.contains("8 MB")));
    let kept = store.lyrics(&id(8)).unwrap();
    assert_eq!((kept.text, kept.shift), (None, -40));
    // Others in the place of the same song are not one more.
    store.save_words(id(0), Some("b".into()));
    store.save_words(id(8), Some("a".into()));
    store.save_words(id(1), None);
    drop(store);
    let (store, ..) = open(home.path());
    let text = |number| store.lyrics(&id(number)).unwrap().text;
    assert_eq!(text(0).as_deref(), Some("b"));
    assert_eq!(text(8).as_deref(), Some("a"));
    assert_eq!(text(1), None);
}

/// Bytes this thread has asked the system for, and how many times.
#[cfg(target_os = "linux")]
fn asked_for() -> (u64, u64) {
    let told = fs::read_to_string("/proc/thread-self/io").unwrap();
    let count = |name: &str| {
        let line = told.lines().find_map(|line| line.strip_prefix(name));
        line.unwrap().trim().parse::<u64>().unwrap()
    };
    (count("rchar:"), count("syscr:"))
}

/// A disk that is busy lets every page wait that is asked for by itself. So all of the library is
/// asked for in a few large pieces, also what opening it has no use for, but of a very large one
/// only the beginning. Only Linux counts what was asked for.
#[cfg(target_os = "linux")]
#[test]
fn a_library_is_read_in_one_go_before_it_is_opened() {
    let home = tempfile::tempdir().unwrap();
    let (store, ..) = open(home.path());
    let words = "a".repeat(1 << 20);
    for number in 0..6 {
        store.save_words(
            TrackId(format!("song-{number}").into()),
            Some(words.clone()),
        );
    }
    drop(store);
    let file = home.path().join("data/library.db");
    let size = fs::metadata(&file).unwrap().len();
    assert!(size > 6 << 20);
    let before = asked_for();
    let (store, ..) = open(home.path());
    let after = asked_for();
    let (bytes, times) = (after.0 - before.0, after.1 - before.1);
    assert!((size..2 * size).contains(&bytes), "{bytes} of {size}");
    assert!(times < 300, "{times}");
    drop(store);
    // The rest is a hole, and SQLite looks at none of it.
    let grown = fs::OpenOptions::new().write(true).open(&file).unwrap();
    grown.set_len(256 << 20).unwrap();
    let before = asked_for();
    let (_store, ..) = open(home.path());
    let bytes = asked_for().0 - before.0;
    assert!((32 << 20..64 << 20).contains(&bytes), "{bytes}");
}

/// The same directory is reached by another path, or all of it is moved. Covers of playlists are
/// files in it that the library names with their whole path.
#[test]
fn covers_are_kept_when_the_directory_goes_by_another_path() {
    let home = tempfile::tempdir().unwrap();
    let first = home.path().join("first");
    let covers = first.join("data/covers");
    fs::create_dir_all(&covers).unwrap();
    let (store, _saved, inbox) = open(&first);
    store.edit(Edit::CreatePlaylist {
        title: "Mix".into(),
        tracks: Vec::new(),
    });
    let id = next_library(&inbox).playlists[0].id.clone();
    let cover = covers.join("a.jpg");
    fs::write(&cover, "picture").unwrap();
    store.edit(Edit::SetCover {
        id,
        file: cover.clone(),
        crop: Crop::default(),
    });
    next_library(&inbox);
    drop(store);
    fs::write(covers.join("b.jpg"), "nobody has it").unwrap();
    // A directory that somebody made there is no reason to stop.
    fs::create_dir(covers.join("0")).unwrap();

    let link = home.path().join("link");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&first, &link).unwrap();
    #[cfg(windows)]
    std::os::windows::fs::symlink_dir(&first, &link).unwrap();
    drop(open(&link));
    assert!(
        cover.exists(),
        "a cover was removed with its playlist there"
    );
    // They are removed by the thread that writes, which has ended.
    assert!(!covers.join("b.jpg").exists());

    #[cfg(unix)]
    fs::remove_file(link).unwrap();
    #[cfg(windows)]
    fs::remove_dir(link).unwrap();
    let second = home.path().join("second");
    fs::rename(&first, &second).unwrap();
    let (_store, saved, _inbox) = open(&second);
    let art = saved.library.playlists[0].art.clone().unwrap();
    let now = second.join("data").join("covers").join("a.jpg");
    assert!(art.0.contains(now.to_str().unwrap()), "{art:?}");
    assert_eq!(fs::read(now).unwrap(), b"picture");
}

/// What somebody listens to is nobody else's business.
#[cfg(unix)]
#[test]
fn nobody_else_can_look_into_a_new_library() {
    let home = tempfile::tempdir().unwrap();
    let rights = |name: &str| {
        let about = fs::metadata(home.path().join(name)).unwrap();
        about.permissions().mode() & 0o777
    };
    fs::create_dir(home.path().join("config")).unwrap();
    fs::set_permissions(
        home.path().join("config"),
        fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    let (_store, ..) = open(home.path());
    assert_eq!(rights("data"), 0o700);
    // Somebody may have opened this one on purpose.
    assert_eq!(rights("config"), 0o755);
}

/// How the window was drawn comes back, unless no window can be like that.
#[test]
fn the_last_window_is_known_at_the_next_start() {
    let home = tempfile::tempdir().unwrap();
    let (store, saved, _inbox) = open(home.path());
    assert_eq!(saved.sight, None);
    let sound = Sight {
        width: 1200.0,
        height: 800.5,
        scale: 1.6,
    };
    store.save_sight(sound);
    drop(store);
    let mut before = Some(sound);
    for (width, height, scale) in [
        (0.0, 800.0, 1.0),
        (1200.0, 1e30, 1.0),
        (1200.0, 800.0, 0.0),
        (1200.0, 800.0, 4000.0),
        (-5.0, 800.0, 1.0),
    ] {
        let (store, saved, _inbox) = open(home.path());
        assert_eq!(saved.sight, before);
        store.save_sight(Sight {
            width,
            height,
            scale,
        });
        before = None;
    }
    assert_eq!(open(home.path()).1.sight, None);
}

/// So does where it was, also on a screen left of the first one.
#[test]
fn the_window_opens_where_the_last_one_was() {
    let home = tempfile::tempdir().unwrap();
    let place = Place {
        at: (-1700, 40),
        size: (1500, 1000),
        scale: 1.25,
        is_maximized: true,
    };
    let (store, saved, _inbox) = open(home.path());
    assert_eq!(saved.place, None);
    store.save_place(place);
    drop(store);
    let (store, saved, _inbox) = open(home.path());
    assert_eq!(saved.place, Some(place));
    store.save_place(Place {
        size: (0, 1000),
        ..place
    });
    drop(store);
    assert_eq!(open(home.path()).1.place, None);
}
