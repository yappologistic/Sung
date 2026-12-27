//! What a large library costs. Nothing here proves anything; what must not grow has tests in the
//! other modules.

use std::io::Write as _;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

use rusqlite::{Connection, params};
use sung_model::{
    CollectionId, CollectionKind, Edit, Origin, Queue, QueueItem, Rules, SearchFilter, Span,
    Unheard, View,
};
use sung_store::{Event, Play, SavedPlayer};

use crate::{next_library, open, song};

/// Songs of the person's own files, a quarter of them liked, 400 playlists with 50 songs each and
/// 200,000 plays.
fn fill(home: &Path, songs: usize) {
    drop(open(home));
    let mut connection = Connection::open(home.join("data/library.db")).unwrap();
    let change = connection.transaction().unwrap();
    for index in 0..songs {
        let (artist, album) = (index / 150, index / 12);
        let mut track = (*song(
            &format!("local_{index:06}"),
            &format!("Song number {index}"),
            &format!("Artist {artist}"),
            Some(&format!("Album {album}")),
        ))
        .clone();
        track.remote = format!("/music/{artist}/{album}/{index}.flac").into();
        track.source = sung_model::Source::Local;
        let id = &*track.id.0;
        let body = serde_json::to_string(&track).unwrap();
        change
            .prepare_cached("INSERT INTO track VALUES (?1, ?2)")
            .unwrap()
            .execute([id, &body])
            .unwrap();
        change
            .prepare_cached(
                "INSERT INTO file (track_id, path, folder, stamp, album, artist, alone)
                 VALUES (?1, ?2, ?3, '1', ?4, ?5, 0)",
            )
            .unwrap()
            .execute(params![
                id,
                &*track.remote,
                format!("/music/{artist}/{album}"),
                format!("local_{album}\u{1f}Artist {artist}"),
                format!("local_{artist}")
            ])
            .unwrap();
        if index % 4 == 0 {
            change
                .prepare_cached("INSERT INTO liked VALUES (?1, ?2)")
                .unwrap()
                .execute(params![id, 1_000 + i64::try_from(index).unwrap()])
                .unwrap();
        }
    }
    for list in 0..400 {
        change
            .execute(
                "INSERT INTO playlist (id, title, changed) VALUES (?1, ?2, 0)",
                [format!("p{list}"), format!("List {list}")],
            )
            .unwrap();
        for rank in 0..50_u32 {
            change
                .prepare_cached("INSERT INTO playlist_item VALUES (?1, ?2, ?3)")
                .unwrap()
                .execute(params![
                    format!("p{list}"),
                    rank,
                    format!("local_{:06}", (list * 50 + rank as usize) % songs)
                ])
                .unwrap();
        }
    }
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap();
    let now = i64::try_from(now.as_millis()).unwrap();
    for play in 0..200_000_usize {
        change
            .prepare_cached("INSERT OR IGNORE INTO play VALUES (?1, ?2, 200000, 1, 0)")
            .unwrap()
            .execute(params![
                format!("local_{:06}", play * 7 % songs),
                now - i64::try_from(play).unwrap() * 200_000
            ])
            .unwrap();
    }
    change.commit().unwrap();
}

/// Run by hand, in an optimised build:
/// `cargo test --release -p sung-store --test it large -- --ignored --nocapture`
#[test]
#[ignore = "it measures and proves nothing"]
fn measure_what_a_person_does() {
    for songs in [1_000, 20_000, 100_000] {
        let home = tempfile::tempdir().unwrap();
        fill(home.path(), songs);
        let time = |what: &str, times: u32, work: &mut dyn FnMut(u32)| {
            // The least of them: whatever else the computer does only adds to it.
            let least = (0..times).map(|round| {
                let begin = Instant::now();
                work(round);
                begin.elapsed()
            });
            let micros = least.min().unwrap_or_default().as_micros();
            writeln!(std::io::stdout(), "{songs:>6} {what:<28} {micros:>9} us").unwrap();
        };
        let mut store = None;
        time("open", 3, &mut |_| {
            store = None;
            store = Some(open(home.path()));
        });
        let (store, _, inbox) = store.unwrap();
        let play = |song: usize| Play {
            track: self::song(
                &format!("local_{song:06}"),
                &format!("Song number {song}"),
                "A",
                None,
            ),
            at: SystemTime::now(),
            listened: Duration::from_secs(60),
            finished: true,
        };
        // The first change after a start.
        store.played(play(1));
        next_library(&inbox);
        time("a play", 7, &mut |round| {
            store.played(play(round as usize + 10));
            next_library(&inbox);
        });
        time("a search is remembered", 7, &mut |round| {
            store.searched(format!("words {round}").into());
            next_library(&inbox);
        });
        time("a like of a new song", 7, &mut |round| {
            let new = song(&format!("new{round}"), "New", "Ann", None);
            store.edit(Edit::Like(new, true));
            next_library(&inbox);
        });
        let list = CollectionId {
            kind: CollectionKind::Playlist,
            id: "p7".into(),
        };
        time("a song into a playlist", 7, &mut |round| {
            store.edit(Edit::AddToPlaylist {
                id: list.clone(),
                tracks: vec![song(&format!("more{round}"), "More", "Ann", None)],
            });
            next_library(&inbox);
        });
        store.edit(Edit::SaveSmart {
            id: None,
            title: "Not lately".into(),
            rules: Rules {
                unheard: Unheard::Days(7),
                ..Rules::default()
            },
        });
        next_library(&inbox);
        time("a play, one smart playlist", 7, &mut |round| {
            store.played(play(round as usize + 50));
            next_library(&inbox);
        });
        let page = |kind, id: &str| {
            let id = CollectionId {
                kind,
                id: id.into(),
            };
            store.collection(&id).unwrap().unwrap()
        };
        time("the page of a playlist", 7, &mut |_| {
            page(CollectionKind::Playlist, "p7");
        });
        time("the page of a mix", 7, &mut |_| {
            page(CollectionKind::Playlist, "mix:unplayed");
        });
        time("the page of liked songs", 7, &mut |_| {
            page(CollectionKind::Liked, "");
        });
        time("Songs", 3, &mut |_| {
            store.browse_files(View::Songs).unwrap();
        });
        time("Albums", 3, &mut |_| {
            store.browse_files(View::Albums).unwrap();
        });
        time("the table", 3, &mut |_| {
            store.table().unwrap();
        });
        time("a letter in the search", 5, &mut |_| {
            store.find_files("song 77", SearchFilter::All).unwrap();
        });
        time("statistics", 3, &mut |_| {
            store.statistics(Span::All).unwrap();
        });
        time("nothing but a stamp", 5, &mut |round| {
            store.mark_files(sung_store::Marks {
                gone: vec![sung_model::TrackId(format!("local_{round:06}").into())],
                ..Default::default()
            });
            while !matches!(inbox.recv().unwrap(), Event::Files(_)) {}
        });
        if songs == 1_000 {
            continue;
        }
        let items = (0..5_000_u64).map(|key| QueueItem {
            key,
            track: song(
                &format!("queued{key}"),
                "Song number",
                "Artist",
                Some("Album"),
            ),
            origin: Origin::Manual,
        });
        let mut queue = Queue {
            items: items.collect(),
            current: Some(0),
        };
        let mut player = SavedPlayer::default();
        store.save_queue(queue.clone(), player.clone());
        store.files().unwrap();
        // Asking for the files waits until what was sent before is written.
        time("files are known", 3, &mut |_| {
            store.files().unwrap();
        });
        time("next, and files are known", 5, &mut |round| {
            queue.current = Some(round as usize + 1);
            store.save_queue(queue.clone(), player.clone());
            store.files().unwrap();
        });
        player.unshuffled = Some((0..5_000).rev().collect());
        time("a place, and files are known", 5, &mut |round| {
            player.position = Duration::from_secs(u64::from(round));
            store.save_player(player.clone());
            store.files().unwrap();
        });
    }
}
