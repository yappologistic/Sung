//! What pages say of artists and albums beyond their songs. The answers are those of
//! `direct`, with a text put in: the real ones are longer than the pages they were cut to.

use sung_model::{CollectionKind, TrackId};

use crate::site::{Reply, Site, real};
use crate::{all, modules, open, open_at, wait};

const TEXT: &str = r#""description":{"runs":[{"text":"They met at school.\n\nFrom Wikipedia ("},
    {"text":"https://en.wikipedia.org/wiki/Them"},{"text":") under CC"}]},"title":{"runs""#;

fn site() -> Site {
    Site::new(|ask| {
        Reply::Json(match &*ask.name {
            "browse UCthem" => real("artist").replace(
                r#""musicImmersiveHeaderRenderer":{"title":{"runs""#,
                &format!(r#""musicImmersiveHeaderRenderer":{{{TEXT}"#),
            ),
            "browse MPREb_one" => real("album").replace("Releases for you", "Other versions"),
            "browse MPREb_two" => real("album"),
            _ => "{}".into(),
        })
    })
}

#[test]
fn an_artist_page_says_who_they_are_and_has_their_videos() {
    let (site, dir) = (site(), tempfile::tempdir().unwrap());
    let catalog = open_at(&site, dir.path(), None);
    let parts = all(|each| catalog.artist("UCthem", each));
    let artist = &parts.last().unwrap().what;
    let extra = &artist.extra;
    // Where a text is from is said without an address nobody can follow here.
    assert_eq!(
        &*extra.about,
        "They met at school.\n\nFrom Wikipedia, CC BY-SA"
    );
    assert_eq!(&*extra.audience, "49.7M monthly audience");
    assert_eq!(
        extra.videos.len(),
        6,
        "three videos and three recordings of concerts"
    );
    assert!(
        extra
            .videos
            .iter()
            .all(|video| !video.artists.is_empty() && video.art.is_some())
    );
    // The five songs, and nothing that is not one of them.
    assert_eq!(extra.plays.len(), 5);
    let first = &artist.popular[0];
    assert_eq!(
        extra.plays.get(&first.id).map(|said| &**said),
        Some("952M plays")
    );
    let titles: Vec<&str> = artist.shelves.iter().map(|shelf| &*shelf.title).collect();
    let lists = ["Featured on", "Playlists by them"];
    assert_eq!(
        titles,
        [
            "Albums",
            "Singles and EPs",
            lists[0],
            lists[1],
            "Similar artists"
        ]
    );
    let of_lists = artist
        .shelves
        .iter()
        .filter(|shelf| lists.contains(&&*shelf.title));
    let mut of_lists = of_lists.flat_map(|shelf| shelf.items.iter());
    assert!(of_lists.all(|list| list.id.kind == CollectionKind::OnlinePlaylist));
}

/// Views are of a video, and would stand beside plays as if they were as many of the same.
#[test]
fn views_are_no_plays() {
    let site = Site::new(|_| Reply::Json(real("artist").replace("952M plays", "952M views")));
    let dir = tempfile::tempdir().unwrap();
    let catalog = open_at(&site, dir.path(), None);
    let parts = all(|each| catalog.artist("UCthem", each));
    let artist = &parts.last().unwrap().what;
    assert_eq!(artist.extra.plays.len(), 4);
}

#[test]
fn an_album_has_other_versions_only_when_the_page_calls_them_so() {
    let (site, dir) = (site(), tempfile::tempdir().unwrap());
    let catalog = open_at(&site, dir.path(), None);
    let album = wait(|done| catalog.album("MPREb_one", done)).unwrap();
    assert_eq!(album.extra.versions.len(), 4);
    assert_eq!(album.extra.plays.len(), album.tracks.len());
    let album = wait(|done| catalog.album("MPREb_two", done)).unwrap();
    assert_eq!(
        album.extra.versions.len(),
        0,
        "those are for whoever has an account"
    );
    assert_eq!(&*album.extra.about, "");
}

#[test]
fn the_helper_says_the_same() {
    let dir = tempfile::tempdir().unwrap();
    let catalog = open(dir.path(), modules());
    let artist = wait(|done| catalog.artist("UCmiles", done)).unwrap().what;
    let extra = &artist.extra;
    assert_eq!(&*extra.about, "He played the trumpet.");
    assert_eq!(&*extra.audience, "7M monthly audience");
    assert_eq!(extra.videos.len(), 1);
    let song = TrackId("song0000001".into());
    assert_eq!(
        extra.plays.get(&song).map(|said| &**said),
        Some("46M plays")
    );
    let album = wait(|done| catalog.album("MPREb_blue", done)).unwrap();
    assert_eq!(&*album.extra.about, "Made in two days.");
    assert_eq!(album.extra.versions.len(), 1);
}
