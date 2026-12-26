//! What a server shows.

use sung_model::{
    CollectionId, CollectionKind, More, PageBody, PageRequest, Playlist, SearchFilter,
    SearchResults, Source, TrackId, View,
};
use sung_server::Trouble;

use crate::rig::{BOTH, Rig, Server, found, titles};

/// All rows of a view, page by page, and how many pages that were.
fn all(
    rig: &Rig,
    request: &PageRequest,
    count: impl Fn(&SearchResults) -> usize,
) -> (usize, usize) {
    let (mut rows, mut pages, mut next) = (0, 0, None);
    loop {
        let answer = rig.page(request, next.as_deref(), None).unwrap();
        next.clone_from(&answer.next);
        let found = found(answer);
        assert_eq!(found.more == More::There, next.is_some());
        rows += count(&found);
        pages += 1;
        if next.is_none() {
            return (rows, pages);
        }
    }
}

#[test]
fn every_view_is_there_to_its_end() {
    for source in BOTH {
        let rig = Rig::new(source);
        let albums = rig.view(View::Albums).albums;
        assert_eq!(&*albums[0].title, "Album 129", "the newest first");
        assert_eq!(&*albums[0].detail, "Artist 9");
        let albums = rig.request(View::Albums);
        assert_eq!(all(&rig, &albums, |found| found.albums.len()), (130, 2));
        let artists = rig.view(View::Artists).artists;
        assert_eq!((artists.len(), &*artists[3].title), (10, "Artist 3"));
        let liked = rig.view(View::Liked).tracks;
        assert_eq!(titles(&liked), ["Song 0-1"]);
        let songs = rig.view(View::Discover);
        assert_eq!((songs.tracks.len(), songs.more), (100, More::End));
        let song = &songs.tracks[0];
        assert_eq!(song.source, source);
        assert_eq!(&*song.artists[0].name, "Artist 0");
        assert_eq!(&*song.album.as_ref().unwrap().title, "Album 0");
        let millis = song.duration.unwrap().as_millis();
        assert_eq!(
            millis,
            if source == Source::Jellyfin {
                3_050
            } else {
                3_000
            }
        );
        let lists = rig.view(View::Playlists).playlists;
        let lists: Vec<_> = lists.iter().map(|list| &*list.title).collect();
        assert_eq!(lists, ["Mine", "Theirs", "Ours"]);
        for view in [View::Songs, View::Folders] {
            let request = rig.request(view);
            assert_eq!(rig.page(&request, None, None), Err(Trouble::Unable));
        }
    }
}

#[test]
fn one_part_of_the_music_can_be_shown() {
    for source in BOTH {
        let rig = Rig::new(source);
        let about = rig.connection.about(&rig.cancel).unwrap();
        let spoken = Some(&*about.folders[1].id);
        let request = rig.request(View::Albums);
        let albums = found(rig.page(&request, None, spoken).unwrap()).albums;
        assert_eq!(albums.len(), 2);
        let find = PageRequest::Find {
            source,
            query: "Song 0-".into(),
            filter: SearchFilter::Songs,
        };
        let songs = found(rig.page(&find, None, spoken).unwrap()).tracks;
        assert!(songs.is_empty(), "it is in the other part");
    }
}

#[test]
fn a_search_finds_songs_albums_and_artists() {
    for source in BOTH {
        let rig = Rig::new(source);
        let find = |query: &str, filter| PageRequest::Find {
            source,
            query: query.into(),
            filter,
        };
        let some = found(rig.page(&find("1", SearchFilter::All), None, None).unwrap());
        assert_eq!((some.tracks.len(), some.albums.len()), (25, 12));
        assert_eq!((some.artists.len(), some.more), (1, More::End));
        let songs = find("song", SearchFilter::Songs);
        assert_eq!(all(&rig, &songs, |found| found.tracks.len()), (390, 4));
        // Nothing in it is taken for a part of the address.
        let odd = find("50% & more?#/ü", SearchFilter::Albums);
        assert_eq!(all(&rig, &odd, |found| found.albums.len()), (0, 1));
        let log = rig.server.log();
        assert!(source == Source::Subsonic || log.contains("50%25%20%26%20more%3F%23%2F%C3%BC"));
    }
}

fn open(rig: &Rig, id: &CollectionId, next: Option<&str>) -> (PageBody, Option<String>) {
    let request = PageRequest::Collection(id.clone());
    let answer = rig.page(&request, next, None).unwrap();
    (answer.body, answer.next.map(|next| next.to_string()))
}

#[test]
fn an_album_an_artist_and_a_genre_open() {
    for source in BOTH {
        let rig = Rig::new(source);
        let song = rig.song("Song 0-0");
        let id = CollectionId {
            kind: CollectionKind::Album,
            id: song.album.as_ref().unwrap().id.clone().unwrap(),
        };
        let (PageBody::Album(album), None) = open(&rig, &id, None) else {
            panic!()
        };
        assert_eq!(titles(&album.tracks), ["Song 0-0", "Song 0-1", "Song 0-2"]);
        assert_eq!(album.year.as_deref(), Some("2001"));
        assert_eq!(*album.discs, [1, 1, 2]);
        assert_eq!(album.summary.id, id);
        let artist = CollectionId {
            kind: CollectionKind::Artist,
            id: album.artists[0].id.clone().unwrap(),
        };
        let (PageBody::Artist(artist), None) = open(&rig, &artist, None) else {
            panic!()
        };
        assert_eq!(&*artist.summary.title, "Artist 0");
        assert_eq!(artist.shelves[0].items.len(), 13);
        let genres = rig.view(View::Genres).playlists;
        assert_eq!(&*genres[0].title, "Nu Jazz & Soul/2");
        let (mut songs, mut next) = (0, None);
        loop {
            let (PageBody::Playlist(page), then) = open(&rig, &genres[0].id, next.as_deref())
            else {
                panic!()
            };
            assert!(!page.editable);
            songs += page.tracks.len();
            next = then;
            if next.is_none() {
                break;
            }
        }
        assert_eq!(songs, 384);
    }
}

fn playlist(rig: &Rig, title: &str) -> Playlist {
    let all = rig.view(View::Playlists).playlists;
    let list = all.iter().find(|list| &*list.title == title).unwrap();
    match open(rig, &list.id, None).0 {
        PageBody::Playlist(list) => list,
        other => panic!("{other:?}"),
    }
}

#[test]
fn only_what_may_be_changed_says_so() {
    for source in BOTH {
        let rig = Rig::new(source);
        let shares = source == Source::Jellyfin;
        let mine = playlist(&rig, "Mine");
        assert_eq!(titles(&mine.tracks), ["Song 0-0", "Song 0-1", "Song 0-0"]);
        assert!(mine.editable);
        assert!(!playlist(&rig, "Theirs").editable);
        assert_eq!(playlist(&rig, "Ours").editable, shares);
        let own = rig.connection.playlists(&rig.cancel).unwrap();
        let own: Vec<_> = own.iter().map(|list| &*list.title).collect();
        assert_eq!(
            own,
            if shares {
                &["Mine", "Ours"][..]
            } else {
                &["Mine"]
            }
        );
    }
    let rig = Rig::with(Server::start(Source::Jellyfin, &["old"]));
    assert!(playlist(&rig, "Mine").editable);
    assert!(!playlist(&rig, "Ours").editable);
}

#[test]
fn what_is_from_elsewhere_or_gone_is_not_asked_for() {
    for source in BOTH {
        let rig = Rig::new(source);
        let mut id = rig.view(View::Albums).albums[0].id.clone();
        let request = |id: &CollectionId| PageRequest::Collection(id.clone());
        let before = rig.server.log().len();
        id.id = format!("{}x", id.id.replacen('_', "_0", 1)).into();
        assert_eq!(rig.page(&request(&id), None, None), Err(Trouble::Elsewhere));
        let mut song = (*rig.song("Song 0-0")).clone();
        song.id = TrackId("sub_0".into());
        let sound = rig.connection.lyrics(&song, &rig.cancel);
        assert_eq!(sound, Err(Trouble::Elsewhere));
        assert!(!rig.connection.owns(&song));
        assert!(rig.server.log().len() > before, "the songs were asked for");
        let mut gone = rig.view(View::Albums).albums[0].id.clone();
        gone.id = format!("{}999", gone.id).into();
        assert_eq!(rig.page(&request(&gone), None, None), Err(Trouble::Gone));
    }
}
