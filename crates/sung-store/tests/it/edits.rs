//! Changing playlists, taking it back, and what is kept of before.

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::Receiver;

use sung_model::{
    Collection, CollectionId, CollectionKind, Crop, Edit, FolderEdit, Library, PageBody, Playlist,
    Rules, Track, TrackId,
};
use sung_store::{Edited, Event, Store, What};

use crate::{next, next_library, open, song};

pub(crate) fn group(kind: CollectionKind, id: &str) -> Collection {
    Collection {
        id: CollectionId {
            kind,
            id: id.into(),
        },
        title: format!("Title of {id}").into(),
        detail: "".into(),
        art: None,
    }
}

/// Makes a playlist and says what it is called.
pub(crate) fn make(
    store: &Store,
    inbox: &Receiver<Event>,
    title: &str,
    tracks: &[Arc<Track>],
) -> CollectionId {
    store.edit(Edit::CreatePlaylist {
        title: title.into(),
        tracks: tracks.to_vec(),
    });
    loop {
        let library = next_library(inbox);
        let mut playlists = library.playlists.iter();
        if let Some(made) = playlists.find(|made| *made.title == *title) {
            return made.id.clone();
        }
    }
}

fn edited(inbox: &Receiver<Event>) -> Edited {
    loop {
        match next(inbox) {
            Event::Edited(edited) => return edited,
            Event::Failed(why) => panic!("{why}"),
            _ => {}
        }
    }
}

/// The title, the picture and the songs of a playlist.
fn state(store: &Store, id: &CollectionId) -> (String, Option<String>, Vec<String>) {
    let Some(PageBody::Playlist(list)) = store.collection(id).unwrap() else {
        panic!("no such playlist");
    };
    contents(list)
}

fn contents(list: Playlist) -> (String, Option<String>, Vec<String>) {
    (
        list.summary.title.to_string(),
        list.summary.art.map(|art| art.0.to_string()),
        list.tracks
            .iter()
            .map(|song| song.id.0.to_string())
            .collect(),
    )
}

fn rows(state: &(String, Option<String>, Vec<String>), which: &[usize]) -> Vec<(usize, TrackId)> {
    let id = |index: &usize| TrackId(state.2.get(*index).map_or("none", |id| &**id).into());
    which.iter().map(|index| (*index, id(index))).collect()
}

/// A small generator with a fixed start, so that a failure can be repeated.
pub(crate) struct Dice(pub(crate) u64);

impl Dice {
    pub(crate) fn below(&mut self, most: usize) -> usize {
        self.0 = self.0.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(11);
        usize::try_from(self.0 >> 33).unwrap() % most
    }
}

/// Whatever is done to a playlist, taking all of it back in the reverse order goes through the
/// same states and ends at the first, and the versions are those states.
#[test]
fn any_changes_can_be_taken_back_one_by_one() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    let songs: Vec<_> = (0..30)
        .map(|n| song(&format!("s{n}"), &format!("Song {n}"), "Ann", None))
        .collect();
    for seed in 0..25 {
        let mut dice = Dice(seed);
        let title = format!("List {seed}");
        let id = make(&store, &inbox, &title, &songs[..dice.below(12)]);
        let mut past = Vec::new();
        for _ in 0..18 {
            let before = state(&store, &id);
            let some: Vec<_> = (0..dice.below(4))
                .map(|_| songs[dice.below(30)].clone())
                .collect();
            // Also places that are not there.
            let which: Vec<_> = (0..dice.below(4)).map(|_| dice.below(14)).collect();
            let edit = match dice.below(8) {
                0 => Edit::RenamePlaylist {
                    id: id.clone(),
                    title: format!("Name {}", dice.below(3)).into(),
                },
                1 | 2 => Edit::AddToPlaylist {
                    id: id.clone(),
                    tracks: some,
                },
                3 => Edit::AddAgain {
                    id: id.clone(),
                    tracks: some,
                },
                4 => Edit::RemoveRows {
                    id: id.clone(),
                    rows: rows(&before, &which),
                },
                5 => Edit::SetCover {
                    id: id.clone(),
                    file: format!("/covers/{}", dice.below(3)).into(),
                    crop: Crop::default(),
                },
                6 => Edit::RemoveCover(id.clone()),
                _ => Edit::MoveRows {
                    id: id.clone(),
                    rows: rows(&before, &which),
                    to: dice.below(14),
                },
            };
            store.edit(edit.clone());
            let edited = edited(&inbox);
            let now = state(&store, &id);
            // A version is named exactly if there is something to take back.
            assert_eq!(edited.version.is_some(), now != before, "{edit:?}");
            if let Edit::MoveRows { .. } = edit {
                let sorted = |state: &(String, Option<String>, Vec<String>)| {
                    let mut songs = state.2.clone();
                    songs.sort();
                    songs
                };
                assert_eq!(sorted(&now), sorted(&before), "a song was lost or doubled");
            }
            if let Some(version) = edited.version {
                past.push((version, before));
            }
        }
        let versions = store.versions(&id).unwrap();
        let kept: Vec<_> = versions.iter().map(|version| version.id).collect();
        let made: Vec<_> = past.iter().rev().map(|(version, _)| *version).collect();
        assert_eq!(kept, made);
        for (version, (_, before)) in versions.iter().zip(past.iter().rev()) {
            assert_eq!(
                (version.songs, &*version.title),
                (before.2.len(), &*before.0)
            );
        }
        while let Some((version, before)) = past.pop() {
            store.take_back(id.clone(), version);
            until_page(&inbox, &before);
            assert_eq!(state(&store, &id), before);
        }
        assert_eq!(store.versions(&id).unwrap(), []);
    }
}

/// Somebody may press Undo as soon as the page shows the change.
#[test]
fn a_change_can_be_taken_back_before_it_is_seen() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    let id = make(&store, &inbox, "List", &[]);
    store.edit(Edit::RenamePlaylist {
        id,
        title: "Other".into(),
    });
    let first = loop {
        let event = next(&inbox);
        if matches!(event, Event::Edited(_) | Event::Playlist(_)) {
            break event;
        }
    };
    let Event::Edited(edited) = first else {
        panic!("the page came first");
    };
    assert_eq!(&*edited.title, "Other");
}

/// Waits until the playlist is said to be like this. The page of the last edit may still be on
/// its way.
fn until_page(inbox: &Receiver<Event>, wanted: &(String, Option<String>, Vec<String>)) {
    loop {
        if let Event::Playlist(list) = next(inbox)
            && contents(list) == *wanted
        {
            return;
        }
    }
}

#[test]
fn songs_that_are_there_are_left_out_and_can_be_added_all_the_same() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    let [a, b, c] = ["a", "b", "c"].map(|id| song(id, id, "Ann", None));
    let id = make(&store, &inbox, "List", &[a.clone(), b.clone()]);
    let add = |tracks: &[&Arc<Track>]| Edit::AddToPlaylist {
        id: id.clone(),
        tracks: tracks.iter().map(|&song| song.clone()).collect(),
    };
    store.edit(add(&[&c, &b, &c]));
    let done = edited(&inbox);
    let there = vec![b.clone(), c];
    assert_eq!(done.what, What::Added { songs: 1, there });
    store.edit(add(&[&a]));
    let done = edited(&inbox);
    assert_eq!(done.version, None);
    store.edit(Edit::AddAgain {
        id: id.clone(),
        tracks: vec![a, b],
    });
    edited(&inbox);
    assert_eq!(state(&store, &id).2, ["a", "b", "c", "a", "b"]);
}

/// The interface may be a moment behind. What it did not see it does not remove.
#[test]
fn a_row_that_holds_another_song_by_now_stays() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    let songs = ["a", "b", "c", "a"].map(|id| song(id, id, "Ann", None));
    let id = make(&store, &inbox, "List", &songs);
    let expect = |index: usize, song: &str| (index, TrackId(song.into()));
    store.edit(Edit::RemoveRows {
        id: id.clone(),
        rows: vec![expect(0, "b"), expect(3, "a"), expect(9, "a")],
    });
    assert_eq!(edited(&inbox).what, What::Removed(1));
    assert_eq!(state(&store, &id).2, ["a", "b", "c"]);
    store.edit(Edit::MoveRows {
        id: id.clone(),
        rows: vec![expect(2, "c"), expect(0, "c")],
        to: 0,
    });
    edited(&inbox);
    assert_eq!(state(&store, &id).2, ["c", "a", "b"]);
}

#[test]
fn versions_have_an_end_and_an_earlier_one_can_be_had_back() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    let id = make(&store, &inbox, "Name 0", &[song("a", "a", "Ann", None)]);
    for n in 1..=30 {
        store.edit(Edit::RenamePlaylist {
            id: id.clone(),
            title: format!("Name {n}").into(),
        });
        edited(&inbox);
    }
    let versions = store.versions(&id).unwrap();
    assert_eq!(versions.len(), 20);
    let oldest = versions.last().unwrap();
    assert_eq!(&*oldest.title, "Name 10");
    store.edit(Edit::RestoreVersion {
        id: id.clone(),
        version: oldest.id,
    });
    let restored = edited(&inbox);
    assert_eq!(
        (restored.what, &*restored.title),
        (What::Restored, "Name 10")
    );
    // What it was until then is a version in its turn.
    let latest = &store.versions(&id).unwrap()[0];
    assert_eq!(&*latest.title, "Name 30");
    // A version of one playlist is none of another's.
    let other = make(&store, &inbox, "Other", &[]);
    store.edit(Edit::RestoreVersion {
        id: other.clone(),
        version: latest.id,
    });
    store.edit(Edit::RenamePlaylist {
        id: other,
        title: "  Still   ".into(),
    });
    let next = edited(&inbox);
    assert_eq!((next.what, &*next.title), (What::Renamed, "Still"));
}

#[test]
fn unliking_many_is_taken_back_to_the_order_they_had() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    let songs: Vec<_> = (0..5)
        .map(|n| song(&format!("s{n}"), &format!("{n}"), "Ann", None))
        .collect();
    store.edit(Edit::LikeAll(songs.clone(), true));
    let library = next_library(&inbox);
    assert_eq!(crate::titles(&library.liked), ["0", "1", "2", "3", "4"]);
    let some = vec![
        songs[1].clone(),
        songs[3].clone(),
        song("x", "x", "Ann", None),
    ];
    store.edit(Edit::LikeAll(some, false));
    let What::Unliked(gone) = edited_after(&inbox, |what| matches!(what, What::Unliked(_))) else {
        panic!();
    };
    assert_eq!(gone.len(), 2);
    assert_eq!(crate::titles(&next_library(&inbox).liked), ["0", "2", "4"]);
    store.like_again(gone);
    assert_eq!(next_library(&inbox).liked, library.liked);
}

fn edited_after(inbox: &Receiver<Event>, wanted: impl Fn(&What) -> bool) -> What {
    loop {
        let edited = edited(inbox);
        if wanted(&edited.what) {
            return edited.what;
        }
    }
}

fn pinned(library: &Library) -> Vec<&str> {
    library.pins.iter().map(|pin| &*pin.title).collect()
}

fn last_library(home: &Path, work: impl FnOnce(&Store)) -> Arc<Library> {
    let (store, _, _inbox) = open(home);
    work(&store);
    drop(store);
    open(home).1.library
}

#[test]
fn pins_stay_in_order_have_an_end_and_follow_what_they_name() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    let id = make(&store, &inbox, "List", &[]);
    drop(store);
    let list = Collection {
        id: id.clone(),
        ..group(CollectionKind::Playlist, "")
    };
    let album = group(CollectionKind::Album, "one");
    let library = last_library(home.path(), |store| {
        store.edit(Edit::Pin(list.clone(), true));
        store.edit(Edit::Pin(album.clone(), true));
        store.edit(Edit::Pin(list.clone(), true));
        store.edit(Edit::RenamePlaylist {
            id: id.clone(),
            title: "Other name".into(),
        });
    });
    assert_eq!(pinned(&library), ["Other name", "Title of one"]);
    assert!(library.pinned(&id) && library.pinned(&album.id));
    let library = last_library(home.path(), |store| {
        store.edit(Edit::DeletePlaylist(id.clone()));
        for n in 0..40 {
            store.edit(Edit::Pin(
                group(CollectionKind::Artist, &format!("a{n}")),
                true,
            ));
        }
        store.edit(Edit::Pin(album.clone(), false));
    });
    // The one that was deleted took a place until then.
    assert_eq!(library.pins.len(), Library::PINS - 2);
    assert_eq!(pinned(&library)[0], "Title of a0");
}

#[test]
fn folders_and_the_rail_are_kept_and_playlists_outlive_them() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    let id = make(&store, &inbox, "List", &[]);
    let gone = make(&store, &inbox, "Gone", &[]);
    drop(store);
    let list = Collection {
        id: id.clone(),
        ..group(CollectionKind::Playlist, "")
    };
    let album = group(CollectionKind::Album, "one");
    let folder = |edit| Edit::Folder(edit);
    let library = last_library(home.path(), |store| {
        let new = |name: &str, id: &CollectionId| {
            folder(FolderEdit::New(name.into(), Some(id.id.clone())))
        };
        store.edit(new("Evening", &id));
        store.edit(new("Work", &gone));
        // There is no such playlist.
        store.edit(folder(FolderEdit::Put("nobody".into(), Some(1))));
        store.edit(Edit::DeletePlaylist(gone.clone()));
        store.edit(Edit::Rail(album.clone(), true));
        store.edit(Edit::Rail(list.clone(), true));
        store.edit(Edit::Rail(list.clone(), true));
    });
    assert_eq!(library.folders.len(), 2);
    assert_eq!(*library.folders[0].lists, [id.id]);
    let rail: Vec<_> = library.rail.iter().map(|one| &*one.title).collect();
    assert_eq!(rail, ["Title of one", "List"]);
    let library = last_library(home.path(), |store| {
        store.edit(folder(FolderEdit::Rename(2, "Desk".into())));
        store.edit(folder(FolderEdit::Delete(1)));
        store.edit(Edit::Rail(album.clone(), false));
        for n in 0..40 {
            let group = group(CollectionKind::Artist, &format!("a{n}"));
            store.edit(Edit::Rail(group, true));
        }
    });
    let [folder] = &*library.folders else {
        panic!("{:?}", library.folders)
    };
    assert_eq!((&*folder.name, folder.lists.len()), ("Desk", 0));
    assert_eq!(library.playlists.len(), 1);
    assert_eq!(library.rail.len(), Library::PINS);
}

#[test]
fn a_list_that_fills_itself_is_saved_renamed_and_deleted_like_another() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    let rules = Rules {
        title: "night".into(),
        ..Rules::default()
    };
    let save = |id, title: &str, rules: &Rules| Edit::SaveSmart {
        id,
        title: title.into(),
        rules: rules.clone(),
    };
    store.edit(save(None, "Nights", &rules));
    let library = next_library(&inbox);
    let [smart] = &*library.smart else { panic!() };
    assert_eq!((&*smart.title, &smart.rules), ("Nights", &rules));
    assert!(smart.id.is_smart());
    assert!(library.playlists.iter().any(|list| list.id == smart.id));
    // Songs are not put in by hand.
    store.edit(Edit::AddToPlaylist {
        id: smart.id.clone(),
        tracks: vec![song("a", "a", "Ann", None)],
    });
    store.edit(Edit::RenamePlaylist {
        id: smart.id.clone(),
        title: "Late".into(),
    });
    let done = edited(&inbox);
    assert_eq!(done.what, What::Smart(smart.clone()));
    store.restore_smart(smart.clone());
    store.edit(Edit::DeletePlaylist(smart.id.clone()));
    // One that is gone is not made again by saving it.
    store.edit(save(Some(smart.id.clone()), "Back", &rules));
    store.undelete(smart.id.clone());
    for n in 0..40 {
        store.edit(save(None, &format!("More {n}"), &rules));
    }
    drop(store);
    let full = inbox
        .try_iter()
        .filter(|event| matches!(event, Event::Failed(_)));
    assert_eq!(full.count(), 40 - 31);
    let library = open(home.path()).1.library;
    assert_eq!(library.smart.len(), 32);
    assert!(library.smart.contains(smart));
}
