//! The site is asked directly and understood as the helper understands it.
//!
//! What it says is in `tests/answers`: real answers of December 2026, asked without an account,
//! cut to a few rows, with invented names for people, their lists, pictures and words. What the
//! helper makes of the same answers with `ytmusicapi` is in `tests/answers/wanted`. No test here
//! has a helper to ask.

use std::time::Duration;

use serde_json::{Value, json};
use sung_catalog::{Error, Part};
use sung_model::{
    Collection, CollectionKind, LyricLine, More, SearchFilter, SearchResults, Shelf, Track,
};

use crate::site::{Reply, Site, real};
use crate::{all, open_at, wait};

/// The real answer to each question.
fn site() -> Site {
    Site::new(|ask| {
        let name = match &*ask.name {
            "songs x" => "songs",
            "albums x" => "albums",
            "artists x" => "artists",
            "playlists x" => "playlists",
            "videos x" => "videos",
            "best x" => "mixed",
            "hint x" => "suggest",
            "browse FEmusic_home" => "home",
            "browse MPREb_dSPcmc2ZwIS" => "album",
            "browse VLRDCLAK5uy_m8tb7ahoXoyC82BkVgvWpJo2TUw8VnrlI" => "playlist",
            "browse VLPLtest1" => "playlist_user",
            "browse VLPLtest2" => "long",
            "browse UCcozhiTOkGB1HCOgdBlEFPA" => "artist",
            "browse VLOLAK5uy_m6l1mBDBiboUHAgFHBRzEdk059v0J_3NU" => "artist_songs",
            "play aGCdLKXNF3w" if ask.is_radio => "radio",
            "play aGCdLKXNF3w" => "song",
            // Its words have no times.
            "play plain" => return Reply::Json(real("song").replace("\"MPLY", "\"MPLYplain")),
            name if name.starts_with("browse MPLYplain") => "lyrics_plain",
            name if name.starts_with("browse MPLY") && ask.client == "ANDROID_MUSIC" => {
                "lyrics_timed"
            }
            name if name.ends_with(" nothing") => "none",
            name if name.starts_with("browse") => return Reply::Json("{}".into()),
            name if is_next(name, "home") => "home_next",
            name if is_next(name, "long") => "long_next",
            _ => return Reply::Json(r#"{"continuationContents":{}}"#.into()),
        };
        Reply::Json(real(name))
    })
}

/// Whether this asks for what follows one of the real answers.
fn is_next(name: &str, of: &str) -> bool {
    let token = name.strip_prefix("more ");
    token.is_some_and(|token| real(of).contains(&format!("\"{token}\"")))
}

fn wanted(name: &str) -> Value {
    serde_json::from_str(&real(&format!("wanted/{name}"))).unwrap()
}

// The model's types as the helper writes them.

fn track(track: &Track) -> Value {
    assert_eq!(track.id.0, track.remote);
    let artists: Vec<Value> = track
        .artists
        .iter()
        .map(|artist| json!({"name": &*artist.name, "id": artist.id.as_deref()}))
        .collect();
    let album = track.album.as_ref();
    json!({
        "id": &*track.id.0,
        "title": &*track.title,
        "artists": artists,
        "album": album.map(|album| json!({"title": &*album.title, "id": album.id.as_deref()})),
        "seconds": track.duration.map(|duration| duration.as_secs()),
        "art": track.art.as_ref().map(|art| &*art.0),
        "explicit": track.explicit,
    })
}

fn group(group: &Collection) -> Value {
    json!({
        "kind": match group.id.kind {
            CollectionKind::Album => "album",
            CollectionKind::Artist => "artist",
            _ => "playlist",
        },
        "id": &*group.id.id,
        "title": &*group.title,
        "detail": &*group.detail,
        "art": group.art.as_ref().map(|art| &*art.0),
    })
}

fn tracks<T: AsRef<Track>>(from: &[T]) -> Vec<Value> {
    from.iter().map(|one| track(one.as_ref())).collect()
}

fn groups(from: &[Collection]) -> Vec<Value> {
    from.iter().map(group).collect()
}

fn shelves(from: &[Shelf]) -> Vec<Value> {
    let shelves = from.iter();
    shelves
        .map(|shelf| json!({"title": &*shelf.title, "items": groups(&shelf.items)}))
        .collect()
}

fn found(found: &SearchResults) -> Value {
    json!({
        "top": found.top.as_ref().map(group),
        "tracks": tracks(&found.tracks),
        "albums": groups(&found.albums),
        "artists": groups(&found.artists),
        "playlists": groups(&found.playlists),
    })
}

fn lines(lines: &[LyricLine]) -> Vec<Value> {
    let time = |time: Option<Duration>| time.map(|time| time.as_millis());
    lines
        .iter()
        .map(|line| json!({"text": &*line.text, "start": time(line.start), "end": time(line.end)}))
        .collect()
}

#[test]
fn results_are_those_of_the_helper() {
    let (dir, site) = (tempfile::tempdir().unwrap(), site());
    let catalog = open_at(&site, dir.path(), None);
    for (filter, name) in [
        (SearchFilter::All, "search_all"),
        (SearchFilter::Songs, "search_songs"),
        (SearchFilter::Albums, "search_albums"),
        (SearchFilter::Artists, "search_artists"),
        (SearchFilter::Playlists, "search_playlists"),
        (SearchFilter::Videos, "search_videos"),
    ] {
        let parts = all(|each| catalog.search("x", filter, None, each));
        assert_eq!(found(&parts.last().unwrap().what), wanted(name), "{name}");
    }
    let parts = all(|each| catalog.search("nothing", SearchFilter::All, None, each));
    assert_eq!(found(&parts.last().unwrap().what), wanted("search_none"));
}

#[test]
fn pages_are_those_of_the_helper() {
    let (dir, site) = (tempfile::tempdir().unwrap(), site());
    let catalog = open_at(&site, dir.path(), None);
    let id = "MPREb_dSPcmc2ZwIS";
    let album = wait(|done| catalog.album(id, done)).unwrap();
    let about: Vec<Value> = album
        .artists
        .iter()
        .map(|artist| json!({"name": &*artist.name, "id": artist.id.as_deref()}))
        .collect();
    let is = json!({
        "summary": group(&album.summary),
        "artists": about,
        "year": album.year.as_deref(),
        "tracks": tracks(&album.tracks),
    });
    assert_eq!(is, wanted("album"));

    let listed = |id: &str, after: Option<&str>| {
        let part = wait(|done| catalog.playlist(id, after, done)).unwrap();
        let summary = group(&part.what.summary);
        (
            json!({"summary": summary, "tracks": tracks(&part.what.tracks)}),
            part,
        )
    };
    let id = "RDCLAK5uy_m8tb7ahoXoyC82BkVgvWpJo2TUw8VnrlI";
    assert_eq!(listed(id, None).0, wanted("playlist"));
    // With and without what pages put in front of the id.
    assert_eq!(listed("PLtest1", None).0, wanted("playlist_user"));
    assert_eq!(listed("VLPLtest1", None).0, wanted("playlist_user"));

    let home = wait(|done| catalog.home(done)).unwrap();
    assert_eq!(json!(shelves(&home)), wanted("home"));
}

#[test]
fn a_long_playlist_goes_on_where_it_stopped() {
    let (dir, site) = (tempfile::tempdir().unwrap(), site());
    let catalog = open_at(&site, dir.path(), None);
    let first = wait(|done| catalog.playlist("PLtest2", None, done)).unwrap();
    assert_eq!((first.what.tracks.len(), first.what.more), (3, More::There));
    // It says how long it is before all of it is there.
    let detail = &*first.what.summary.detail;
    assert!(detail.starts_with("Listener 9 · 1"), "{detail}");
    let next = first.next.as_deref();
    let rest = wait(|done| catalog.playlist("PLtest2", next, done)).unwrap();
    let is = tracks(&rest.what.tracks);
    assert_eq!(json!(is), wanted("playlist_long")["tracks"]);
    assert_eq!((rest.next, rest.what.more), (None, More::End));
}

#[test]
fn an_artist_is_there_before_the_long_list_of_songs() {
    let (dir, site) = (tempfile::tempdir().unwrap(), site());
    let catalog = open_at(&site, dir.path(), None);
    let parts = all(|each| catalog.artist("UCcozhiTOkGB1HCOgdBlEFPA", each));
    let [first, last] = &*parts else {
        unreachable!("{parts:?}")
    };
    let wanted = wanted("artist");
    for part in [first, last] {
        assert_eq!(group(&part.what.summary), wanted["summary"]);
        // The library behind the helper leaves lists of playlists out.
        let mut of_groups = part.what.shelves.to_vec();
        of_groups.retain(|shelf| !shelf.title.contains("list") && &*shelf.title != "Featured on");
        assert_eq!(json!(shelves(&of_groups)), wanted["shelves"]);
    }
    // The songs that were there first stay where they are, and now have their lengths.
    let ids = |part: &Part<sung_model::Artist>| -> Vec<_> {
        part.what
            .popular
            .iter()
            .map(|song| song.id.clone())
            .collect()
    };
    assert_eq!(ids(first).len(), 5);
    assert!(
        first
            .what
            .popular
            .iter()
            .all(|song| song.duration.is_none())
    );
    assert_eq!(ids(first)[..], ids(last)[..5]);
    let sorted = |mut songs: Vec<Value>| {
        songs.sort_by_key(|song| song["id"].as_str().map(str::to_owned));
        songs
    };
    let long = wanted["popular"].as_array().unwrap().clone();
    let is = tracks(&last.what.popular);
    assert!(sorted(long).iter().all(|song| is.contains(song)), "{is:?}");
}

#[test]
fn a_song_its_radio_and_its_words_are_those_of_the_helper() {
    let (dir, site) = (tempfile::tempdir().unwrap(), site());
    let catalog = open_at(&site, dir.path(), None);
    let id = "aGCdLKXNF3w";
    let song = wait(|done| catalog.song(id, done)).unwrap();
    assert_eq!(track(&song), wanted("song"));
    let radio = wait(|done| catalog.radio(id, done)).unwrap();
    assert_eq!(json!(tracks(&radio)), wanted("radio"));
    let words = wait(|done| catalog.lyrics(id, done)).unwrap();
    assert_eq!(json!(lines(&words.unwrap())), wanted("lyrics"));
    let words = wait(|done| catalog.lyrics("plain", done)).unwrap();
    assert_eq!(json!(lines(&words.unwrap())), wanted("lyrics_plain"));
}

#[test]
fn what_is_not_there_is_said_without_the_helper() {
    let (dir, site) = (tempfile::tempdir().unwrap(), site());
    let catalog = open_at(&site, dir.path(), None);
    let album = wait(|done| catalog.album("MPREb_none", done));
    assert_eq!(album.unwrap_err(), Error::Unavailable);
    let list = wait(|done| catalog.playlist("PLnone", None, done));
    assert_eq!(list.unwrap_err(), Error::Unavailable);
    let artist = wait(|done| catalog.artist("UCnone", done));
    assert_eq!(artist.unwrap_err(), Error::Unavailable);
}

/// Which of the videos was made for its song is said where the video is played. The one of those
/// that has it is told apart, and the others are there too.
#[test]
fn videos_say_whether_they_were_made_for_the_song() {
    let answer = |name: &str| {
        let mut answer: Value = serde_json::from_str(&real("videos")).unwrap();
        let rows = "/contents/tabbedSearchResultsRenderer/tabs/0/tabRenderer/content/\
                    sectionListRenderer/contents/0/musicShelfRenderer/contents";
        let rows = answer.pointer_mut(rows).unwrap().as_array_mut().unwrap();
        for (row, kind) in rows.iter_mut().zip(["UGC", "OMV"]) {
            let plays = "/musicResponsiveListItemRenderer/overlay/musicItemThumbnailOverlayRenderer/\
                         content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint";
            row.pointer_mut(plays).unwrap()["watchEndpointMusicSupportedConfigs"] = json!({
                "watchEndpointMusicConfig": {"musicVideoType": format!("MUSIC_VIDEO_TYPE_{kind}")},
            });
        }
        match name {
            "videos x" => Reply::Json(answer.to_string()),
            "videos nothing" => Reply::Json(real("none")),
            "videos odd" => Reply::Json("{}".into()),
            _ => Reply::Status(429),
        }
    };
    let site = Site::new(move |ask| answer(&ask.name));
    let dir = tempfile::tempdir().unwrap();
    let catalog = open_at(&site, dir.path(), None);
    let find = |words: &str| wait(|done| catalog.videos(words, done));
    let videos = find("x").unwrap();
    let official: Vec<_> = videos.iter().map(|video| video.is_official).collect();
    assert_eq!(official, [false, true, false]);
    let ids: Vec<_> = videos.iter().map(|video| &*video.track.id.0).collect();
    assert_eq!(ids, ["3Vz-oMrXkRs", "ZWmrfgj0MZI", "u7K72X4eo_s"]);
    assert!(videos.iter().all(|video| video.track.duration.is_some()));
    assert_eq!(find("nothing"), Ok(Vec::new()));
    assert!(find("odd").is_err() && find("much").is_err());
}
