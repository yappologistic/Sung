//! Podcasts and their episodes. The answers in `tests/answers` are real ones of December 2026, cut
//! to three rows, with invented names.

use std::time::Duration;

use sung_catalog::{Error, Part};
use sung_model::{CollectionId, CollectionKind, More, Playlist, SearchFilter, SearchResults, Show};

use crate::site::{Reply, Site, real};
use crate::{all, modules, open, open_at, wait};

const SHOW: &str = "MPSPPLquiet";

fn site() -> Site {
    Site::new(|ask| {
        Reply::Json(match &*ask.name {
            "browse MPSPPLquiet" => real("show"),
            // What follows are the same rows, and then nothing.
            "more go-on" => real("show")
                .replace("secondaryContents", "gone")
                .replace("go-on", "the-end"),
            "more second" => followed("third"),
            "more third" => followed(""),
            name if name.contains("EgWKAQJQ") => real("found_shows"),
            name if name.contains("EgWKAQJI") => real("found_episodes"),
            _ => "{}".into(),
        })
    })
}

/// The rows of the page as the site sends those that follow.
fn followed(next: &str) -> String {
    let page: serde_json::Value = serde_json::from_str(&real("show")).unwrap();
    let place = "/contents/twoColumnBrowseResultsRenderer/secondaryContents/sectionListRenderer\
                 /contents/0/musicShelfRenderer";
    let mut shelf = page.pointer(place).unwrap().clone();
    if next.is_empty() {
        shelf.as_object_mut().unwrap().remove("continuations");
    }
    let whole = serde_json::json!({"continuationContents": {"musicShelfContinuation": shelf}});
    whole.to_string().replace("go-on", next)
}

fn said(list: &Playlist) -> &Show {
    list.show.as_ref().unwrap()
}

#[test]
fn a_podcast_is_a_playlist_that_says_something_about_each_of_its_episodes() {
    let (site, dir) = (site(), tempfile::tempdir().unwrap());
    let catalog = open_at(&site, dir.path(), None);
    let page = wait(|each| catalog.playlist(SHOW, None, each)).unwrap();
    let list = &page.what;
    assert_eq!(&*list.summary.title, "Quiet Rooms");
    assert_eq!(&*list.summary.detail, "Hollow Tides");
    assert!(list.summary.id.is_show() && list.summary.art.is_some());
    assert_eq!((list.more, page.is_last), (More::There, true));
    let first = &list.tracks[0];
    assert_eq!(
        (&*first.title, &*first.remote),
        ("Silver Lanterns", "d10b11b483b")
    );
    assert_eq!(first.duration, Some(Duration::from_mins(5 * 60 + 56)));
    // Its podcast stands where the artist of a song does.
    assert_eq!(first.artist_line(), "Quiet Rooms");
    assert!(first.art.is_some());
    let show = said(list);
    assert_eq!(show.notes.len(), list.tracks.len());
    let when: Vec<_> = show.notes.iter().map(|note| &*note.when).collect();
    assert_eq!(when, ["5h ago", "3d ago", "6d ago"]);
    assert!(show.notes[0].text.starts_with("Winter Engines"));
    assert_eq!(&*show.about, "Copper Tides");
}

#[test]
fn a_podcast_goes_on_until_it_ends() {
    let (site, dir) = (site(), tempfile::tempdir().unwrap());
    let catalog = open_at(&site, dir.path(), None);
    let second = wait(|each| catalog.playlist(SHOW, Some("3:second"), each)).unwrap();
    assert_eq!(second.what.tracks.len(), 3);
    assert_eq!(said(&second.what).notes.len(), 3);
    assert_eq!(second.next.as_deref(), Some("6:third"));
    let third = wait(|each| catalog.playlist(SHOW, Some("6:third"), each)).unwrap();
    assert_eq!((third.what.more, third.next), (More::End, None));
    // Whatever the site says, there is an end.
    let last = wait(|each| catalog.playlist(SHOW, Some("997:second"), each)).unwrap();
    assert_eq!(last.next, None);
}

/// Some episodes come with a whole transcript.
#[test]
fn a_very_long_text_is_kept_up_to_its_bound() {
    let long = "Winter Engines".repeat(400);
    let site = Site::new(move |_| Reply::Json(real("show").replace("Winter Engines", &long)));
    let dir = tempfile::tempdir().unwrap();
    let catalog = open_at(&site, dir.path(), None);
    let page = wait(|each| catalog.playlist(SHOW, None, each)).unwrap();
    assert_eq!(said(&page.what).notes[0].text.chars().count(), 4000);
}

fn search(found: &SearchResults) -> (Vec<&str>, Vec<&str>) {
    let shows = found.playlists.iter().map(|show| &*show.title).collect();
    (shows, found.tracks.iter().map(|one| &*one.title).collect())
}

#[test]
fn a_search_finds_podcasts_first_and_then_episodes() {
    let (site, dir) = (site(), tempfile::tempdir().unwrap());
    let catalog = open_at(&site, dir.path(), None);
    let parts: Vec<Part<SearchResults>> =
        all(|each| catalog.search("harbour", SearchFilter::Podcasts, None, each))
            .into_iter()
            .collect();
    let [first, last] = &parts[..] else {
        panic!("{parts:?}")
    };
    let shows = vec!["Quiet Rooms", "Distant Atlas", "Winter Lanterns"];
    assert_eq!(search(&first.what), (shows.clone(), vec![]));
    assert_eq!((first.what.more, first.is_last), (More::Coming, false));
    let episodes = vec!["Winter Meadow", "Quiet Lanterns", "Silver Letters"];
    assert_eq!(search(&last.what), (shows, episodes));
    assert_eq!((last.what.more, last.is_last), (More::End, true));
    let show = &last.what.playlists[0];
    assert!(show.id.is_show());
    assert_eq!(&*show.detail, "Hollow Tides");
    let episode = &last.what.tracks[0];
    assert_eq!(&*episode.remote, "fafb953c01b");
    assert_eq!(episode.artist_line(), "Paper Meadow");
}

#[test]
fn a_podcast_of_another_shape_is_no_empty_podcast() {
    let site = Site::new(|_| {
        Reply::Json(real("show").replace("musicMultiRowListItemRenderer", "newRowRenderer"))
    });
    let dir = tempfile::tempdir().unwrap();
    let catalog = open_at(&site, dir.path(), None);
    let answer = wait(|each| catalog.playlist(SHOW, None, each));
    assert_eq!(answer.unwrap_err(), Error::Old("Sung".to_owned()));
}

/// Where the site has become another one, the helper is asked, and says the same things.
#[test]
fn the_helper_knows_podcasts_too() {
    let dir = tempfile::tempdir().unwrap();
    let catalog = open(dir.path(), modules());
    let page = wait(|each| catalog.playlist("MPSPPLtalk", None, each)).unwrap();
    let list = &page.what;
    assert_eq!(
        (&*list.summary.title, &*list.summary.detail),
        ("Talk", "Miles")
    );
    assert_eq!(
        list.summary.id,
        CollectionId {
            kind: CollectionKind::OnlinePlaylist,
            id: "MPSPPLtalk".into()
        }
    );
    assert_eq!(list.tracks[0].duration, Some(Duration::from_mins(62)));
    assert_eq!(list.tracks[0].artist_line(), "Talk");
    let show = said(list);
    assert_eq!(
        (&*show.about, &*show.notes[0].when),
        ("All of it", "Dec 12")
    );
    assert_eq!(show.notes.len(), list.tracks.len());

    let found = all(|each| catalog.search("talk", SearchFilter::Podcasts, None, each));
    let found = found.into_iter().last().unwrap().what;
    assert_eq!(search(&found), (vec!["Talk"], vec!["Hour"]));
    assert!(found.playlists[0].id.is_show());
}
