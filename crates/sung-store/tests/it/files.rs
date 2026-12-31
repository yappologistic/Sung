//! The person's own files: what is kept of them, and how they are grouped.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::Instant;

use sung_model::{
    AlbumRef, Art, ArtistRef, CollectionId, CollectionKind, Edit, Files, PageBody, Rules,
    SearchFilter, SearchResults, Source, Tags, Track, TrackId, View, fold, has_words,
};
use sung_store::{Event, Marks, OwnFile, Store, StoreError};
use sung_testkit::Dice;

use crate::{open, titles};

/// A file with a song by `artist` on an album of `owner`.
pub(crate) fn file(path: &str, title: &str, artist: &str, album: &str, owner: &str) -> OwnFile {
    let track = Track {
        id: TrackId(format!("local_{path}").into()),
        source: Source::Local,
        remote: path.into(),
        title: title.into(),
        artists: vec![ArtistRef {
            name: artist.into(),
            id: Some(format!("local_artist:{}", artist.to_lowercase()).into()),
        }],
        album: (!album.is_empty()).then(|| AlbumRef {
            title: album.into(),
            id: Some(format!("local_album:{album}\u{1f}{owner}").into()),
        }),
        duration: None,
        art: None,
        explicit: false,
    };
    OwnFile {
        path: path.into(),
        stamp: "1".into(),
        track,
        tags: Tags::default(),
        by_hand: false,
    }
}

fn numbered(mut file: OwnFile, disc: u16, number: u16) -> OwnFile {
    file.tags = Tags {
        number: Some(number),
        disc: (disc > 0).then_some(disc),
        year: Some(1990 + disc),
        genre: Some("Jazz".into()),
        ..Tags::default()
    };
    file
}

/// The next event that is not about the whole library, which comes when there is time for it.
fn next(inbox: &Receiver<Event>) -> Event {
    loop {
        match crate::next(inbox) {
            Event::Library(..) => {}
            event => return event,
        }
    }
}

/// What the files are after the next change to them.
fn next_files(inbox: &Receiver<Event>) -> Files {
    loop {
        if let Event::Files(files) = next(inbox) {
            return *files;
        }
    }
}

fn browse(store: &Store, view: View) -> SearchResults {
    store.browse_files(view).unwrap().unwrap()
}

fn page(store: &Store, kind: CollectionKind, id: &str) -> Option<PageBody> {
    let id = CollectionId {
        kind,
        id: id.into(),
    };
    store.collection(&id).unwrap()
}

fn songs_of(body: &PageBody) -> Vec<&str> {
    match body {
        PageBody::Album(album) => titles(&album.tracks),
        PageBody::Playlist(list) => titles(&list.tracks),
        PageBody::Artist(artist) => titles(&artist.popular),
        _ => Vec::new(),
    }
}

#[test]
fn folders_do_not_lie_in_each_other() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    let folders = |files: &Files| -> Vec<PathBuf> {
        let folders = files.folders.iter();
        folders.map(|folder| folder.path.to_path_buf()).collect()
    };
    store.add_folder("/m/a/b".into());
    store.add_folder("/m/ab".into());
    next_files(&inbox);
    assert_eq!(
        folders(&next_files(&inbox)),
        [Path::new("/m/a/b"), Path::new("/m/ab")]
    );
    // The one above takes the place of the one in it, not of its neighbour.
    store.add_folder("/m/a".into());
    assert_eq!(
        folders(&next_files(&inbox)),
        [Path::new("/m/ab"), Path::new("/m/a")]
    );
    for again in ["/m/a", "/m/a/b/c"] {
        store.add_folder(again.into());
        assert!(matches!(next(&inbox), Event::Failed(_)), "{again}");
    }
    for index in 2..Files::FOLDERS {
        store.add_folder(format!("/n/{index}").into());
        next_files(&inbox);
    }
    store.add_folder("/one/more".into());
    assert!(matches!(next(&inbox), Event::Failed(_)));
    assert_eq!(store.folders().unwrap().len(), Files::FOLDERS);
}

#[test]
fn a_folder_goes_with_its_songs_and_what_is_liked_stays() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    store.add_folder("/m".into());
    let files = ["/m/1", "/m/x/2", "/mm/3"].map(|path| file(path, path, "Ann", "", ""));
    let liked = Arc::new(files[0].track.clone());
    store.keep_files(files.to_vec());
    store.edit(Edit::Like(liked, true));
    next_files(&inbox);
    let files = next_files(&inbox);
    assert_eq!((files.songs, files.folders[0].songs), (3, 2));
    store.remove_folder("/m".into());
    let files = next_files(&inbox);
    assert_eq!((files.songs, files.folders.len()), (1, 0));
    assert_eq!(titles(&browse(&store, View::Songs).tracks), ["/mm/3"]);
    drop(store);
    let (_, saved, _) = open(home.path());
    assert_eq!(
        titles(&saved.songs).len(),
        2,
        "the liked one and the one alone"
    );
    assert_eq!(saved.files, files);
}

#[test]
fn albums_are_in_order_and_know_whose_they_are() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    let hits = |path, title, artist| file(path, title, artist, "Hits", "Ann");
    store.keep_files(vec![
        numbered(hits("/m/z", "Third", "Ann, Guest"), 2, 1),
        numbered(hits("/m/y", "Second", "Ann"), 0, 10),
        numbered(hits("/m/x", "First", "Ann"), 1, 2),
        hits("/m/a10", "Unnumbered 10", "Ann"),
        // Another album with the same title.
        file("/m/other", "Else", "Bob", "Hits", "Bob"),
    ]);
    next_files(&inbox);
    let albums = browse(&store, View::Albums).albums;
    let said: Vec<_> = albums
        .iter()
        .map(|one| (&*one.title, &*one.detail))
        .collect();
    assert_eq!(said, [("Hits", "Ann"), ("Hits", "Bob")]);
    let PageBody::Album(album) = page(&store, CollectionKind::Album, &albums[0].id.id).unwrap()
    else {
        panic!("no album");
    };
    assert_eq!(
        titles(&album.tracks),
        ["First", "Second", "Unnumbered 10", "Third"]
    );
    assert_eq!(*album.discs, [1, 1, 1, 2]);
    assert_eq!(album.year.as_deref(), Some("1992"));
    assert_eq!(album.artists[0].id.as_deref(), Some("local_artist:ann"));
    let artist = page(&store, CollectionKind::Artist, "local_artist:ann").unwrap();
    let PageBody::Artist(artist) = artist else {
        panic!("no artist");
    };
    assert_eq!(artist.shelves[0].items[..], albums[..1]);
    assert_eq!(artist.popular.len(), 3);
    let genre = &browse(&store, View::Genres).playlists[0];
    assert_eq!((&*genre.title, &*genre.detail), ("Jazz", "3 songs"));
    assert!(genre.id.is_genre());
    let songs = page(&store, genre.id.kind, &genre.id.id).unwrap();
    assert_eq!(songs_of(&songs).len(), 3);
    assert_eq!(
        page(&store, CollectionKind::Album, "local_album:None\u{1f}"),
        None
    );
    assert!(store.browse_files(View::Playlists).unwrap().is_none());
}

#[test]
fn a_folder_is_a_list_in_the_order_of_its_names() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    let paths = ["/m/x/Track 10", "/m/x/track 9", "/m/x/deep/1", "/m/y/1"];
    store.keep_files(paths.map(|path| file(path, path, "Ann", "", "")).to_vec());
    next_files(&inbox);
    let folders = browse(&store, View::Folders).playlists;
    let said: Vec<_> = folders
        .iter()
        .map(|one| (&*one.title, &*one.detail))
        .collect();
    assert_eq!(
        said,
        [("deep", "1 song"), ("x", "2 songs"), ("y", "1 song")]
    );
    assert!(folders[1].id.is_folder());
    let songs = page(&store, folders[1].id.kind, &folders[1].id.id).unwrap();
    assert_eq!(songs_of(&songs), ["/m/x/track 9", "/m/x/Track 10"]);
}

#[test]
fn a_song_taken_out_stays_out_until_somebody_adds_it() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    store.add_folder("/m".into());
    let one = file("/m/1", "One", "Ann", "", "");
    let alone = file("/x/2", "Two", "Ann", "", "");
    store.keep_files(vec![one.clone(), alone.clone()]);
    let both = vec![one.track.id.clone(), alone.track.id];
    store.hide_files(both.clone(), true);
    next_files(&inbox);
    next_files(&inbox);
    assert_eq!(next_files(&inbox).songs, 0);
    assert_eq!(browse(&store, View::Songs).tracks.len(), 0);
    // They can be put back, whether or not they are in a folder.
    store.hide_files(both.clone(), false);
    assert_eq!(next_files(&inbox).songs, 2);
    store.hide_files(both, true);
    assert_eq!(next_files(&inbox).songs, 0);
    // They are still known, or the next look would take the one in the folder for new.
    assert_eq!(store.files().unwrap().len(), 2);
    store.keep_files(vec![one.clone()]);
    assert_eq!(next_files(&inbox).songs, 0);
    store.keep_files(vec![OwnFile {
        by_hand: true,
        ..one
    }]);
    assert_eq!(next_files(&inbox).songs, 1);
}

#[test]
fn what_changed_is_said_and_replaces_what_was_known() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    let mut one = file("/m/1", "One", "Ann", "Old", "Ann");
    one.track.art = Art::own("1", "/m/cover.jpg");
    store.keep_files(vec![one.clone()]);
    assert!(
        matches!(next(&inbox), Event::Files(_)),
        "new ones are not renewed"
    );
    // The new version of the file has neither album nor cover. They are not left from before.
    let new = OwnFile {
        stamp: "2".into(),
        ..file("/m/1", "One, corrected", "Ann", "", "")
    };
    store.keep_files(vec![new.clone()]);
    let Event::Renewed(songs) = next(&inbox) else {
        panic!("nothing was said");
    };
    assert_eq!(*songs[0], new.track);
    assert_eq!(*browse(&store, View::Songs).tracks[0], new.track);
    assert_eq!(browse(&store, View::Albums).albums.len(), 0);
    let kept = store.files().unwrap().remove(0);
    let wanted = ("/m/1".into(), new.track.id.clone(), "2".into(), false);
    assert_eq!(kept, wanted);
    // Somebody likes the song as it was on their page, which is of before.
    store.edit(Edit::Like(Arc::new(one.track), true));
    while crate::next_library(&inbox).liked.is_empty() {}
    assert_eq!(*browse(&store, View::Songs).tracks[0], new.track);

    // The song is found elsewhere. It is the same song, and the one that was there is no more.
    store.keep_files(vec![file("/n/1", "Copy", "Ann", "", "")]);
    let mut moved = file("/n/1", "One, corrected", "Ann", "", "");
    moved.track.id = new.track.id;
    store.keep_files(vec![moved.clone()]);
    // Both may be written in one step, and then only the end of it is told.
    while next_files(&inbox).songs != 1 {}
    assert_eq!(*browse(&store, View::Songs).tracks[0], moved.track);
}

#[test]
fn what_is_gone_stays_and_comes_back() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    store.add_folder("/m".into());
    let one = file("/m/1", "One", "Ann", "", "");
    let id = one.track.id.clone();
    store.keep_files(vec![one]);
    let mut marks = Marks {
        gone: vec![id.clone()],
        back: Vec::new(),
        absent: vec!["/m".into()],
    };
    store.mark_files(marks.clone());
    next_files(&inbox);
    next_files(&inbox);
    let files = next_files(&inbox);
    assert!(files.gone.contains_key(&id) && !files.folders[0].is_there);
    assert_eq!(files.songs, 1);
    (marks.gone, marks.back, marks.absent) = (Vec::new(), vec![id], Vec::new());
    store.mark_files(marks);
    let files = next_files(&inbox);
    assert!(files.gone.is_empty() && files.folders[0].is_there);
}

/// What a search has to find, by looking at every song.
fn looked_for(all: &[Arc<Track>], words: &str, most: usize) -> Vec<String> {
    let words = fold(words);
    let ranked = all.iter().filter_map(|song| {
        let title = fold(&song.title);
        let album = song.album.as_ref().map_or("", |album| &album.title);
        let line = fold(&format!("{} {album} {}", song.artist_line(), song.remote));
        let mut every = words.split(' ');
        every
            .all(|word| title.contains(word) || line.contains(word))
            .then(|| (!has_words(&title, &words), title, song.id.0.to_string()))
    });
    let mut ranked: Vec<_> = ranked.collect();
    ranked.sort();
    ranked.truncate(most);
    ranked.into_iter().map(|(_, _, id)| id).collect()
}

/// The index finds what looking at every song would, whatever the words are and whatever happened
/// to the files and the library since the last search.
#[test]
fn a_search_is_the_same_as_looking_at_every_file() {
    // Few letters, so that words are found often, across words and at the ends of both parts.
    const PARTS: [&str; 10] = ["a", "ab", "ba", "Å", "b b", " ", "", "æ", "aa b", "夜"];
    let mut dice = Dice(11);
    let mut random = |below: usize| dice.below(below);
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    let (mut found, mut named_ones) = (0, 0);
    for round in 0..40 {
        let mut words = |count: usize| -> String {
            (0..=random(count))
                .map(|_| PARTS[random(PARTS.len())])
                .collect()
        };
        if round % 4 < 3 {
            // New files, and old ones that say something else now.
            let files = (0..6).map(|_| {
                let path = format!("/m/{}/{}.flac", words(2).trim(), words(1).trim());
                file(&path, &words(3), &words(2), &words(2), &words(1))
            });
            store.keep_files(files.collect());
            next_files(&inbox);
        } else {
            // The library changes, and the files do not.
            let song = crate::song("a", "A", "Ann", None);
            store.edit(Edit::Like(song, round % 8 == 3));
            crate::next_library(&inbox);
        }
        if round == 21 {
            let some = store.browse_files(View::Songs).unwrap().unwrap();
            store.hide_files(vec![some.tracks[0].id.clone()], true);
            next_files(&inbox);
        }
        let all = store.browse_files(View::Songs).unwrap().unwrap().tracks;
        let albums = store.browse_files(View::Albums).unwrap().unwrap().albums;
        for _ in 0..25 {
            let words = words(3);
            let is = store.find_files(&words, SearchFilter::Albums).unwrap();
            let folded = fold(&words);
            let mut named = albums.to_vec();
            named.retain(|album| has_words(&fold(&album.title), &folded));
            named.truncate(200);
            assert_eq!(*is.albums, *named, "“{words}”");
            named_ones += named.len();
            for (filter, most) in [(SearchFilter::All, 25), (SearchFilter::Songs, 200)] {
                let is = store.find_files(&words, filter).unwrap().tracks;
                let is: Vec<_> = is.iter().map(|song| song.id.0.to_string()).collect();
                assert_eq!(is, looked_for(&all, &words, most), "“{words}”");
                found += is.len();
            }
        }
    }
    assert!(found > 1_000 && named_ones > 1_000, "{found} {named_ones}");
}

#[test]
fn files_are_found_and_part_of_the_library() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    store.keep_files(vec![
        file("/m/Blåmann.flac", "Blåmann", "Kari", "Fjell", "Kari"),
        file("/m/deep/x.flac", "Night", "Ola", "Fjell", "Kari"),
    ]);
    next_files(&inbox);
    let find = |words, filter| store.find_files(words, filter).unwrap();
    assert_eq!(
        titles(&find("blamann", SearchFilter::All).tracks),
        ["Blåmann"]
    );
    // One word is of the title, the other of the album, and a third of the folder.
    assert_eq!(
        titles(&find("night fjell deep", SearchFilter::Songs).tracks),
        ["Night"]
    );
    let all = find("fjell", SearchFilter::All);
    assert_eq!(
        (all.tracks.len(), all.albums.len(), all.artists.len()),
        (2, 1, 0)
    );
    assert_eq!(find("kari", SearchFilter::Artists).artists.len(), 1);
    assert_eq!(find("kari", SearchFilter::Albums).tracks.len(), 0);

    store.edit(Edit::SaveSmart {
        id: None,
        title: "Files".into(),
        rules: Rules {
            source: Some(Source::Local),
            ..Rules::default()
        },
    });
    let mut library = crate::next_library(&inbox);
    while library.playlists.is_empty() {
        library = crate::next_library(&inbox);
    }
    assert_eq!(
        library.albums[0].detail.as_ref(),
        "Kari",
        "not whoever sings on it"
    );
    assert_eq!(library.playlists[0].detail.as_ref(), "2 songs");
}

/// Prints what a large collection costs. Run by hand:
/// `cargo nextest run -p sung-store --release --run-ignored only measure --no-capture`
/// Whoever reads a folder is faster than the disk, so that what is to be written waits and is
/// written together. What is there then is the same as if each had been written by itself.
#[test]
fn files_that_wait_for_each_other_are_kept_as_one_by_one() {
    let mut dice = Dice(17);
    for round in 0..12 {
        let jobs: Vec<_> = (0..30)
            .map(|step| {
                let mut one = || {
                    let (path, title) = (dice.below(40), format!("{step} {}", dice.below(9)));
                    file(&format!("/m/{path}.flac"), &title, "Ann", "One", "Ann")
                };
                let files: Vec<_> = (0..4).map(|_| one()).collect();
                (files, dice.below(6) == 0)
            })
            .collect();
        let kept = |waits: bool| {
            let home = tempfile::tempdir().unwrap();
            let (store, _, inbox) = open(home.path());
            for (files, hides) in jobs.clone() {
                let ids = vec![files[0].track.id.clone()];
                store.keep_files(files);
                if hides {
                    store.hide_files(ids, true);
                }
                if waits {
                    store.files().unwrap();
                }
            }
            let mut known = store.files().unwrap();
            known.sort();
            let shown = store.browse_files(View::Songs).unwrap().unwrap().tracks;
            let said = inbox.try_iter().filter_map(|event| match event {
                Event::Files(files) => Some(files.songs),
                _ => None,
            });
            (known, shown, said.last())
        };
        assert_eq!(kept(true), kept(false), "round {round}");
    }
}

#[test]
#[ignore = "it measures and proves nothing"]
fn measure_a_large_collection() -> Result<(), StoreError> {
    for songs in [20_000, 100_000] {
        let home = tempfile::tempdir()?;
        let (store, _, inbox) = open(home.path());
        let time = |what: &str, begin: Instant| {
            println!("{songs} {what}: {} ms", begin.elapsed().as_millis());
        };
        let files: Vec<_> = (0..songs)
            .map(|index| {
                let (artist, album) = (
                    format!("Artist {}", index / 150),
                    format!("Album {}", index / 12),
                );
                let path = format!("/music/{artist}/{album}/{index}.flac");
                let mut one = file(
                    &path,
                    &format!("Song number {index}"),
                    &artist,
                    &album,
                    &artist,
                );
                one.track.art = Art::own("1", &path);
                numbered(one, 1, u16::try_from(index % 12).unwrap_or(0))
            })
            .collect();
        let begin = Instant::now();
        for part in files.chunks(500) {
            store.keep_files(part.to_vec());
        }
        let mut read = 0;
        while crate::next_library(&inbox).albums.len() < songs / 12 {
            read += 1;
        }
        time(&format!("kept, the library read {read} times"), begin);
        let begin = Instant::now();
        store.edit(Edit::Like(crate::song("a", "A", "Ann", None), true));
        crate::next_library(&inbox);
        time("a like", begin);
        for view in [
            View::Songs,
            View::Albums,
            View::Artists,
            View::Genres,
            View::Folders,
        ] {
            let begin = Instant::now();
            store.browse_files(view)?;
            time(&format!("{view:?}"), begin);
        }
        let begin = Instant::now();
        store.find_files("song 77", SearchFilter::All)?;
        time("find, the first", begin);
        for words in ["s", "song 77", "77 artist", "flac", "nothing"] {
            let begin = Instant::now();
            store.find_files(words, SearchFilter::All)?;
            time(&format!("find “{words}”"), begin);
        }
        store.edit(Edit::Like(crate::song("b", "B", "Ann", None), true));
        crate::next_library(&inbox);
        let begin = Instant::now();
        store.find_files("song 78", SearchFilter::All)?;
        time("find after a like", begin);
        let begin = Instant::now();
        store.files()?;
        time("known", begin);
        drop(store);
        let begin = Instant::now();
        let _again = open(home.path());
        time("open", begin);
    }
    Ok(())
}
