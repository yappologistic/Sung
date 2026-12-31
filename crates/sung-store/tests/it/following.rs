//! The library in memory follows what is written without being read again.

#![expect(
    clippy::indexing_slicing,
    reason = "helpers here are only called by tests, where a failure should stop the test"
)]

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, SystemTime};

use rusqlite::Connection;
use sung_model::{
    Collection, CollectionId, CollectionKind, Edit, FolderEdit, Library, Origin, Queue, QueueItem,
    Rules, SearchFilter, Source, Tags, Track, Unheard, View,
};
use sung_store::{Event, Marks, OwnFile, Play, SavedPlayer, SavedSession, Songs, Store};

use crate::files::file;
use crate::queue::afresh;
use crate::{next, open, song};
use sung_testkit::Dice;

/// The library as it was told last, past everything that was sent before.
fn told(store: &Store, inbox: &Receiver<Event>, last: &mut Option<(Arc<Library>, Songs)>) {
    store.files().unwrap();
    for event in inbox.try_iter() {
        match event {
            Event::Library(library, songs) => *last = Some((library, songs)),
            Event::Failed(why) => panic!("{why}"),
            _ => {}
        }
    }
}

fn liked() -> CollectionId {
    CollectionId {
        kind: CollectionKind::Liked,
        id: "".into(),
    }
}

fn a_song(dice: &mut Dice) -> Arc<Track> {
    let number = dice.below(24);
    let artist = format!("Artist {}", number % 5);
    let album = format!("Album {}", number % 7);
    let mut track = (*song(
        &format!("s{number:02}"),
        &format!("Song {}", number * 7 % 24),
        &artist,
        (!number.is_multiple_of(6)).then_some(&*album),
    ))
    .clone();
    // Now and then more is known about it, or another picture.
    track.explicit = dice.below(6) == 0;
    if dice.below(3) == 0 {
        track.art = Some(sung_model::Art(
            format!("https://pictures/{}", dice.below(4)).into(),
        ));
    }
    Arc::new(track)
}

fn a_file(dice: &mut Dice) -> OwnFile {
    let number = dice.below(12);
    let mut found = file(
        &format!("/music/{}/{number}.flac", number % 3),
        &format!("File {}", dice.below(4) * number),
        &format!("Artist {}", number % 5),
        &format!("Album {}", number % 4),
        &format!("Artist {}", number % 5),
    );
    found.by_hand = dice.below(2) == 0;
    found
}

/// Sends one change of any kind.
#[expect(clippy::too_many_lines, reason = "one arm for each kind of change")]
fn change(store: &Store, dice: &mut Dice, last: &Library) {
    let mine = |smart: bool| {
        let lists = last.playlists.iter().map(|list| list.id.clone());
        lists
            .filter(|id| id.is_smart() == smart)
            .collect::<Vec<_>>()
    };
    let (lists, smart) = (mine(false), mine(true));
    let list = (!lists.is_empty()).then(|| lists[dice.below(lists.len())].clone());
    let kind = dice.below(27);
    match (kind, list) {
        (0..=2, _) => store.edit(Edit::Like(a_song(dice), true)),
        (3, _) => store.edit(Edit::Like(a_song(dice), false)),
        (4, _) => {
            let songs = (0..4).map(|_| a_song(dice)).collect();
            store.edit(Edit::LikeAll(songs, dice.below(2) == 0));
        }
        (5..=8, _) => {
            // The time is one of a few, some of them long ago, so that many are the same.
            let ago = [0, 1, 2, 40, 41, 20_000][dice.below(6)];
            store.played(Play {
                track: a_song(dice),
                at: SystemTime::now()
                    .checked_sub(Duration::from_hours(24 * ago))
                    .unwrap_or(SystemTime::UNIX_EPOCH),
                listened: Duration::from_secs(60),
                finished: true,
            });
        }
        (9, _) => {
            let tracks = (0..dice.below(6)).map(|_| a_song(dice)).collect();
            let title = format!("List {}", dice.below(9)).into();
            store.edit(Edit::CreatePlaylist { title, tracks });
        }
        (10 | 11, Some(id)) => {
            let tracks = vec![a_song(dice), a_song(dice)];
            store.edit(Edit::AddToPlaylist { id, tracks });
        }
        (12, Some(id)) => {
            let track = a_song(dice).id.clone();
            let index = dice.below(3);
            store.edit(Edit::RemoveFromPlaylist { id, index, track });
        }
        (13, Some(id)) => {
            let title = format!("list {}", dice.below(9)).into();
            store.edit(Edit::RenamePlaylist { id, title });
        }
        (14, Some(id)) => store.edit(Edit::DeletePlaylist(id)),
        (15, Some(id)) => {
            store.edit(Edit::DeletePlaylist(id.clone()));
            store.undelete(id);
        }
        (16, _) => {
            let mut rules = Rules {
                liked: dice.below(2) == 0,
                unheard: [Unheard::Any, Unheard::Never, Unheard::Days(7)][dice.below(3)],
                ..Rules::default()
            };
            rules.from_year = (dice.below(3) == 0).then_some(2_000);
            rules.source = (dice.below(3) == 0).then_some(Source::Local);
            store.edit(Edit::SaveSmart {
                id: smart.first().cloned(),
                title: "Rule".into(),
                rules,
            });
        }
        (17, _) => {
            let tags = Tags {
                year: Some([1_990, 2_010][dice.below(2)]),
                ..Tags::default()
            };
            store.keep_tags(vec![(a_song(dice).id.clone(), tags)]);
        }
        (18 | 19, _) => store.keep_files((0..3).map(|_| a_file(dice)).collect()),
        (20, _) => {
            let hide = dice.below(2) == 0;
            store.hide_files(vec![a_file(dice).track.id], hide);
        }
        (21, _) => {
            store.remove_folder("/music/1".into());
            if dice.below(2) == 0 {
                store.add_folder("/music/1".into());
            }
        }
        (22, _) => {
            let items = vec![QueueItem {
                key: 1,
                track: a_song(dice),
                origin: Origin::Manual,
            }];
            let session = SavedSession {
                queue: Queue {
                    items: items.into(),
                    current: Some(0),
                },
                player: SavedPlayer::default(),
                speed: 100,
                autoplay: false,
            };
            store.save_session("Away".into(), session);
        }
        (23, _) => {
            let of = last.artists.first().or(last.mixes.first()).cloned();
            if let Some(group) = of.or(last.playlists.first().cloned()) {
                store.edit(Edit::Pin(group.clone(), dice.below(3) > 0));
                store.opened(group);
            }
        }
        (24, _) => {
            let list = |dice: &mut Dice| {
                let lists = &last.playlists;
                let list = lists.get(dice.below(lists.len().max(1)));
                list.map(|list| Arc::clone(&list.id.id))
            };
            let id = dice.below(5) as u64;
            let edit = match (dice.below(6), list(dice)) {
                (0 | 1, one) => FolderEdit::New(format!("Folder {id}").into(), one),
                (2 | 3, Some(one)) => FolderEdit::Put(one, (id > 0).then_some(id)),
                (4, _) => FolderEdit::Delete(id),
                _ => FolderEdit::Open(id, dice.below(2) == 0),
            };
            store.edit(Edit::Folder(edit));
            if let Some(group) = last.playlists.first().or(last.albums.first()) {
                store.edit(Edit::Rail(group.clone(), dice.below(3) > 0));
            }
        }
        (25, _) => store.searched(format!("words {}", dice.below(5)).into()),
        _ if dice.below(4) == 0 => store.clear_history(),
        _ => store.mark_files(Marks::default()),
    }
}

/// What is told after any change is what the next start reads.
#[test]
fn what_follows_the_changes_is_what_a_start_reads() {
    for seed in 0..6 {
        let home = tempfile::tempdir().unwrap();
        let (store, saved, inbox) = open(home.path());
        let mut dice = Dice(seed * 7_919 + 1);
        let mut last = Some((saved.library, saved.songs));
        for round in 0..60 {
            for _ in 0..=dice.below(4) {
                let library = last.as_ref().map(|(library, _)| Arc::clone(library));
                change(&store, &mut dice, &library.unwrap());
                told(&store, &inbox, &mut last);
            }
            // Songs of files are told a little later. This is a change that brings all of it.
            store.searched(format!("now {round}").into());
            told(&store, &inbox, &mut last);
            let (library, songs) = last.as_ref().unwrap();
            let (_other, again, read) = afresh(home.path());
            assert_eq!(**library, *read.library, "{seed} {round}");
            assert_eq!(*songs, read.songs, "{seed} {round}");
            let ids = library
                .playlists
                .iter()
                .chain(&*library.mixes)
                .map(|list| &list.id);
            for id in ids.chain([&liked()]) {
                let pages = (store.collection(id), again.collection(id));
                assert_eq!(pages.0.unwrap(), pages.1.unwrap(), "{seed} {round}");
            }
        }
    }
}

/// A store with 60 songs in it, and a second way into its file, which it does not know of.
fn with_songs(home: &Path) -> (Store, Receiver<Event>, Songs, Connection) {
    let (store, _, inbox) = open(home);
    let songs: Vec<_> = (0..60)
        .map(|index| {
            let artist = format!("Artist {}", index / 10);
            song(&format!("s{index:02}"), "Song", &artist, Some("One"))
        })
        .collect();
    store.edit(Edit::LikeAll(songs.clone(), true));
    store.edit(Edit::CreatePlaylist {
        title: "Mine".into(),
        tracks: songs[..30].to_vec(),
    });
    let mut last = None;
    told(&store, &inbox, &mut last);
    let behind = Connection::open(home.join("data/library.db")).unwrap();
    (store, inbox, last.unwrap().1, behind)
}

/// A song that a change is not about is not looked at: if it were, one that cannot be read would
/// be in the way. This is what keeps a like as quick in a library of 100,000 songs as in one of
/// ten.
#[test]
fn songs_that_did_not_change_are_not_read_again() {
    let home = tempfile::tempdir().unwrap();
    let (store, inbox, before, behind) = with_songs(home.path());
    let spoiled = behind
        .execute("UPDATE track SET body = 'x' WHERE id != 's07'", [])
        .unwrap();
    assert_eq!(spoiled, 59);

    let new = |id: &str| song(id, "New", "Ann", None);
    store.edit(Edit::Like(new("z1"), true));
    store.edit(Edit::Like(new("s08"), false));
    store.played(Play {
        track: new("z2"),
        at: SystemTime::now(),
        listened: Duration::from_secs(60),
        finished: true,
    });
    let mut last = None;
    told(&store, &inbox, &mut last);
    let (library, songs) = last.unwrap();
    assert_eq!(library.liked.len(), 60);
    assert_eq!(&*library.history[0].id.0, "z2");
    // It is in the playlist still.
    assert_eq!(songs.len(), 61);
    for song in &*before {
        assert!(songs.iter().any(|other| Arc::ptr_eq(song, other)));
    }
    store.edit(Edit::SaveSmart {
        id: None,
        title: "All".into(),
        rules: Rules::default(),
    });
    told(&store, &inbox, &mut None);
    let page = |id: &str| {
        let id = CollectionId {
            kind: CollectionKind::Playlist,
            id: id.into(),
        };
        store.collection(&id).unwrap().unwrap()
    };
    page("mix:liked");
    page("mix:unplayed");
    store.collection(&liked()).unwrap().unwrap();
}

/// The lists that a change is not about are the same ones, so the interface need not look at them.
#[test]
fn lists_that_did_not_change_are_the_same() {
    let home = tempfile::tempdir().unwrap();
    let (store, inbox, songs, _) = with_songs(home.path());
    store.searched("one".into());
    let mut last = None;
    told(&store, &inbox, &mut last);
    let (before, _) = last.clone().unwrap();
    store.opened(Collection {
        id: liked(),
        title: "Liked".into(),
        detail: "".into(),
        art: None,
    });
    told(&store, &inbox, &mut last);
    let (after, others) = last.unwrap();
    assert_eq!(after.recent.len(), 1);
    assert!(Arc::ptr_eq(&songs, &others));
    assert!(Arc::ptr_eq(&before.liked, &after.liked));
    assert!(Arc::ptr_eq(&before.albums, &after.albums));
    assert!(Arc::ptr_eq(&before.playlists, &after.playlists));
}

/// The page of all files, and a search among them, are made of the songs the library has. One
/// that was read again is described anew at once, although the library follows later.
#[test]
fn files_are_listed_without_reading_the_songs_again() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    let named = |index: usize, title: &str| {
        let path = format!("/music/{index:02}.flac");
        file(&path, title, "Ann", "One", "Ann")
    };
    store.keep_files((0..40).map(|index| named(index, "Song")).collect());
    let mut last = None;
    while last.is_none() {
        store.searched("one".into());
        told(&store, &inbox, &mut last);
    }
    let songs = || {
        let all = store.browse_files(View::Songs).unwrap().unwrap().tracks;
        let found = store.find_files("ann", SearchFilter::Songs).unwrap();
        assert_eq!(found.tracks, all);
        all
    };
    let (_, known) = last.unwrap();
    let behind = Connection::open(home.path().join("data/library.db")).unwrap();
    behind
        .execute(
            "UPDATE track SET body = 'x' WHERE id > 'local_/music/01'",
            [],
        )
        .unwrap();
    let all = songs();
    assert_eq!(all.len(), 40);
    for song in &*all {
        assert!(known.iter().any(|other| Arc::ptr_eq(song, other)));
    }

    for round in 0..20 {
        let title = format!("Song {round}");
        store.keep_files(vec![named(0, &title)]);
        while !matches!(next(&inbox), Event::Files(_)) {}
        assert!(songs().iter().any(|song| *song.title == *title), "{title}");
    }
}
