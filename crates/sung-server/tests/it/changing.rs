//! Likes, ratings and playlists.

use std::sync::Arc;

use serde_json::json;
use sung_model::{CollectionId, Source, Track, TrackId, View};
use sung_server::{Change, Trouble};

use crate::rig::{BOTH, Rig, Server};

fn id_of(rig: &Rig, title: &str) -> CollectionId {
    let all = rig.view(View::Playlists).playlists;
    let list = all.iter().find(|list| &*list.title == title);
    list.unwrap().id.clone()
}

fn at(rows: &[(usize, &Arc<Track>)]) -> Vec<(usize, TrackId)> {
    rows.iter()
        .map(|(at, song)| (*at, song.id.clone()))
        .collect()
}

#[test]
fn a_like_goes_to_the_server_and_back() {
    for source in BOTH {
        let rig = Rig::new(source);
        let song = rig.song("Song 0-2");
        rig.connection.like(&song, true, &rig.cancel).unwrap();
        assert_eq!(rig.server.state("")["liked"], json!(["s0-1", "s0-2"]));
        let about = rig.connection.about(&rig.cancel).unwrap();
        assert!(about.liked.contains(&song.id) && about.liked.len() == 2);
        rig.connection.like(&song, false, &rig.cancel).unwrap();
        assert_eq!(rig.server.state("")["liked"], json!(["s0-1"]));
    }
}

#[test]
fn subsonic_rates_and_jellyfin_does_not() {
    let rig = Rig::new(Source::Subsonic);
    let song = rig.song("Song 0-2");
    let rating = || rig.connection.rating(&song, &rig.cancel);
    assert_eq!(rating(), Ok(Some(0)));
    rig.connection.rate(&song, 4, &rig.cancel).unwrap();
    assert_eq!(rating(), Ok(Some(4)));
    rig.connection.rate(&song, 200, &rig.cancel).unwrap();
    assert_eq!(rating(), Ok(Some(5)));
    let rig = Rig::new(Source::Jellyfin);
    let song = rig.song("Song 0-2");
    assert_eq!(rig.connection.rating(&song, &rig.cancel), Ok(None));
    let answer = rig.connection.rate(&song, 4, &rig.cancel);
    assert_eq!(answer, Err(Trouble::Unable));
}

#[test]
fn a_playlist_is_made_renamed_and_deleted() {
    for source in BOTH {
        let rig = Rig::new(source);
        let song = rig.song("Song 0-2");
        let mut other = (*song).clone();
        other.id = TrackId("elsewhere".into());
        other.source = Source::YouTube;
        let songs = [song, Arc::new(other)];
        let made = rig
            .connection
            .create(" New & old ", &songs, &rig.cancel)
            .unwrap();
        assert_eq!((made.new, made.others), (1, 1));
        assert_eq!(rig.list("p101"), ["s0-2"]);
        let id = id_of(&rig, "New & old");
        let change = |change: &Change| rig.connection.change(&id, change, &rig.cancel);
        change(&Change::Rename("Newer".into())).unwrap();
        assert_eq!(id_of(&rig, "Newer"), id);
        change(&Change::Delete).unwrap();
        assert!(rig.server.state("")["lists"].get("p101").is_none());
    }
}

#[test]
fn songs_come_go_and_move() {
    for source in BOTH {
        let rig = Rig::new(source);
        let [a, b, c] = ["Song 0-0", "Song 0-1", "Song 0-2"].map(|title| rig.song(title));
        let id = id_of(&rig, "Mine");
        let change = |change: Change| rig.connection.change(&id, &change, &rig.cancel);
        let add = |tracks: &[&Arc<Track>], again| {
            let tracks = tracks.iter().copied().cloned().collect();
            change(Change::Add { tracks, again }).unwrap()
        };
        let done = add(&[&b, &c], false);
        assert_eq!((done.new, done.there), (1, vec![Arc::clone(&b)]));
        assert_eq!(rig.list("p1"), ["s0-0", "s0-1", "s0-0", "s0-2"]);
        assert_eq!(add(&[&b], true).new, 1);
        // The same song stands there twice, and the second of them goes.
        change(Change::Remove(at(&[(4, &b), (2, &a)]))).unwrap();
        assert_eq!(rig.list("p1"), ["s0-0", "s0-1", "s0-2"]);
        let rows = at(&[(0, &a), (1, &b)]);
        change(Change::Move { rows, to: 1 }).unwrap();
        assert_eq!(rig.list("p1"), ["s0-2", "s0-0", "s0-1"]);
        // It is another song by now that stands there.
        let answer = change(Change::Remove(at(&[(0, &a)])));
        assert_eq!(answer.unwrap_err(), Trouble::Changed);
        assert_eq!(rig.list("p1").len(), 3);
    }
}

#[test]
fn what_belongs_to_others_stays() {
    for source in BOTH {
        let rig = Rig::new(source);
        let id = id_of(&rig, "Theirs");
        let song = rig.song("Song 0-0");
        for change in [
            Change::Delete,
            Change::Rename("Mine now".into()),
            Change::Add {
                tracks: vec![song],
                again: true,
            },
        ] {
            let answer = rig.connection.change(&id, &change, &rig.cancel);
            assert_eq!(answer.unwrap_err(), Trouble::Forbidden, "{change:?}");
        }
        assert_eq!(rig.list("p2"), ["s1-0"]);
    }
}

/// The addresses of a long playlist are longer than a server reads.
#[test]
fn a_long_playlist_goes_in_whole_or_not_at_all() {
    for (source, more, fits) in [
        (Source::Subsonic, &[][..], true),
        (Source::Subsonic, &["old"], false),
        (Source::Jellyfin, &[], true),
    ] {
        let rig = Rig::with(Server::start(source, more));
        let song = rig.song("Song 0-0");
        let id = id_of(&rig, "Mine");
        let tracks = vec![song; 1_200];
        let change = Change::Add {
            tracks,
            again: true,
        };
        let answer = rig.connection.change(&id, &change, &rig.cancel);
        if fits {
            assert_eq!(answer.unwrap().new, 1_200);
            assert_eq!(rig.list("p1").len(), 1_203);
        } else {
            assert_eq!(answer.unwrap_err(), Trouble::TooLarge);
            assert_eq!(rig.list("p1").len(), 3);
        }
    }
}

#[test]
fn a_jellyfin_that_cannot_move_songs_says_why() {
    let rig = Rig::with(Server::start(Source::Jellyfin, &["old"]));
    let song = rig.song("Song 0-0");
    let id = id_of(&rig, "Mine");
    let change = Change::Move {
        rows: at(&[(0, &song)]),
        to: 1,
    };
    let answer = rig.connection.change(&id, &change, &rig.cancel);
    assert_eq!(answer.unwrap_err(), Trouble::Version);
}

/// Places are counted on the server. If one row cannot be read, nobody can tell which song a place
/// means, and the wrong one would be taken out.
#[test]
fn a_row_that_cannot_be_read_stops_a_change_by_places() {
    let rig = Rig::new(Source::Subsonic);
    let [a, b] = ["Song 0-0", "Song 0-1"].map(|title| rig.song(title));
    let id = id_of(&rig, "Mine");
    rig.server.state("hole=1");
    for change in [
        Change::Remove(at(&[(1, &b)])),
        Change::Move {
            rows: at(&[(0, &a)]),
            to: 1,
        },
    ] {
        let answer = rig.connection.change(&id, &change, &rig.cancel);
        assert_eq!(answer.unwrap_err(), Trouble::Stranger, "{change:?}");
    }
    assert_eq!(rig.list("p1"), ["s0-0", "s0-1", "s0-0"]);
}

/// Jellyfin is told a new order by all songs that are in it. A playlist that is longer than what is
/// read of one would lose the others.
#[test]
fn moving_in_a_playlist_that_is_too_long_loses_nothing() {
    let rig = Rig::new(Source::Jellyfin);
    let songs = ["Song 0-0", "Song 0-1"].map(|title| rig.song(title));
    let id = id_of(&rig, "Mine");
    for (long, fits) in [(20_100_usize, false), (19_000, true)] {
        rig.server.state(&format!("long={long}"));
        rig.server.state("long=0");
        let change = Change::Move {
            rows: at(&[(0, &songs[0])]),
            to: 3,
        };
        let answer = rig.connection.change(&id, &change, &rig.cancel);
        assert_eq!(answer.is_ok(), fits, "{answer:?}");
        assert_eq!(rig.list("p1").len(), long);
        // Adding does not need the order.
        let change = Change::Add {
            tracks: vec![Arc::clone(&songs[1])],
            again: true,
        };
        rig.connection.change(&id, &change, &rig.cancel).unwrap();
        assert_eq!(rig.list("p1").len(), long + 1);
    }
}
