//! Answers with values in them that nobody would expect.

use std::time::Duration;

use sung_model::{PageBody, PageRequest, SearchFilter, Track, View};
use sung_testkit::Dice;

use crate::rig::{BOTH, Rig};

/// What holds for a song, whatever was said about it.
fn check(rig: &Rig, track: &Track) {
    assert!(rig.connection.owns(track), "{track:?}");
    assert!(!track.remote.trim().is_empty() && !track.title.trim().is_empty());
    let day = Duration::from_hours(24);
    let is_sane = |length: Duration| !length.is_zero() && length <= 8 * day;
    assert!(track.duration.is_none_or(is_sane), "{track:?}");
}

/// Everything that a server can be asked is asked, and values of its answers are replaced, left
/// out and repeated by chance. It may end in an error, but it ends.
#[test]
fn odd_answers_are_read_as_far_as_they_make_sense() {
    for source in BOTH {
        let rig = Rig::new(source);
        let song = rig.song("Song 0-1");
        let mut dice = Dice(3);
        let views = [
            View::Albums,
            View::Artists,
            View::Liked,
            View::Playlists,
            View::Discover,
        ];
        let (mut read, mut groups) = (0, Vec::<sung_model::CollectionId>::new());
        for round in 1..=120 {
            rig.server.state("odd=0");
            rig.connection.reach(&rig.cancel).unwrap();
            let seed = round * 1_000;
            rig.server.state(&format!("odd={seed}"));
            let filter = *dice.one(&[
                SearchFilter::Songs,
                SearchFilter::Albums,
                SearchFilter::Artists,
            ]);
            let request = match dice.below(4) {
                0 => PageRequest::Find {
                    source,
                    query: "Song".into(),
                    filter,
                },
                1 if !groups.is_empty() => PageRequest::Collection(dice.one(&groups).clone()),
                _ => rig.request(*dice.one(&views)),
            };
            let mut next = None;
            for _ in 0..4 {
                let Ok(answer) = rig.page(&request, next.as_deref(), None) else {
                    break;
                };
                let (tracks, new) = match answer.body {
                    PageBody::Search(found) => {
                        let lists = [found.albums, found.artists, found.playlists];
                        (found.tracks, lists.concat())
                    }
                    PageBody::Album(album) => (album.tracks, Vec::new()),
                    PageBody::Playlist(list) => (list.tracks, Vec::new()),
                    PageBody::Artist(artist) => (artist.popular, Vec::new()),
                    other => panic!("{other:?}"),
                };
                tracks.iter().for_each(|track| check(&rig, track));
                read += tracks.len();
                groups.extend(new.into_iter().map(|group| group.id));
                next = answer.next;
                if next.is_none() {
                    break;
                }
            }
            rig.connection.about(&rig.cancel).ok();
            rig.connection.playlists(&rig.cancel).ok();
            rig.connection.rating(&song, &rig.cancel).ok();
            rig.connection.lyrics(&song, &rig.cancel).ok();
            if let Ok(Some(queue)) = rig.connection.take_queue(&rig.cancel) {
                assert!(queue.current < queue.tracks.len(), "{queue:?}");
            }
        }
        assert!(read > 500 && groups.len() > 500, "{read} {}", groups.len());
    }
}
