//! What there is for everybody: what is new, the charts, moods and kinds of music. The answers in
//! `tests/answers` are real ones of December 2026, cut to a few rows, with invented names.

use std::sync::Arc;

use sung_catalog::{Error, Part};
use sung_model::{Charts, CollectionKind, Explore, Explored, Front, Trend};

use crate::site::{Reply, Site, real};
use crate::{all, modules, open, open_at, wait};

fn site() -> Site {
    Site::new(|ask| {
        let name = match &*ask.name {
            "browse FEmusic_explore" => "explore",
            "browse FEmusic_charts" => "charts",
            "browse FEmusic_new_releases_albums" => "new_albums",
            "browse FEmusic_new_releases_videos" => {
                // The grid of the albums, with the videos of the first page in it.
                let shelf = real("explore").replace("musicCarouselShelfRenderer", "gridRenderer");
                return Reply::Json(
                    shelf.replace("\"contents\":[{\"musicTwo", "\"items\":[{\"musicTwo"),
                );
            }
            "browse FEmusic_moods_and_genres_category" => "mood",
            name if name.starts_with("browse VLOLAK") => "chart",
            _ => return Reply::Json("{}".into()),
        };
        Reply::Json(real(name))
    })
}

fn front(page: &Explored) -> &Front {
    match page {
        Explored::Front(front) => front,
        other => unreachable!("{other:?}"),
    }
}

fn charts(page: &Explored) -> &Charts {
    match page {
        Explored::Charts(charts) => charts,
        other => unreachable!("{other:?}"),
    }
}

fn last(parts: Vec<Part<Explored>>) -> Explored {
    parts.into_iter().last().unwrap().what
}

#[test]
fn each_shelf_is_known_by_what_is_on_it() {
    let (site, dir) = (site(), tempfile::tempdir().unwrap());
    let catalog = open_at(&site, dir.path(), None);
    let page = last(all(|each| catalog.explore(Explore::Front, each)));
    let front = front(&page);
    let albums: Vec<_> = front.albums.iter().map(|album| &*album.detail).collect();
    assert_eq!(albums, ["Single · Little Engines", "Album · Amber Rooms"]);
    assert!(
        front
            .albums
            .iter()
            .all(|one| one.id.kind == CollectionKind::Album)
    );
    let [video, other] = &*front.videos else {
        unreachable!("{:?}", front.videos)
    };
    assert_eq!(
        (&*video.title, video.artist_line().as_ref()),
        ("Winter Tides", "Silver Lanterns")
    );
    assert!(video.art.is_some() && video.id != other.id && video.remote == video.id.0);
    let moods: Vec<_> = front
        .moods
        .iter()
        .map(|mood| (&*mood.name, mood.colour))
        .collect();
    assert_eq!(
        moods,
        [("Copper Rooms", 0xa4_c5ff), ("Winter Harbour", 0x00_a513)]
    );
    assert!(front.moods.iter().all(|mood| !mood.id.is_empty()));
}

/// The names of the shelves may change with the hour, and one may be missing or in another place.
#[test]
fn neither_names_nor_places_of_shelves_matter() {
    let whole = real("explore");
    let named = whole.replace("New music videos", "Fresh");
    let without = {
        let mut page: serde_json::Value = serde_json::from_str(&whole).unwrap();
        let place = "/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents";
        let shelves = page.pointer_mut(place).unwrap().as_array_mut().unwrap();
        shelves.retain(|shelf| !shelf.to_string().contains("musicNavigationButton"));
        shelves.reverse();
        page.to_string()
    };
    let read = |answer: String| {
        let site = Site::new(move |_| Reply::Json(answer.clone()));
        let dir = tempfile::tempdir().unwrap();
        let catalog = open_at(&site, dir.path(), None);
        last(all(|each| catalog.explore(Explore::Front, each)))
    };
    let (whole, named, without) = (read(whole), read(named), read(without));
    assert_eq!(whole, named);
    let wanted = Front {
        moods: Arc::default(),
        ..front(&whole).clone()
    };
    assert_eq!(*front(&without), wanted);
}

#[test]
fn a_chart_says_who_rises_and_brings_its_songs_after_it() {
    let (site, dir) = (site(), tempfile::tempdir().unwrap());
    let catalog = open_at(&site, dir.path(), None);
    let parts = all(|each| catalog.explore(Explore::Charts("GB".into()), each));
    let [first, whole] = &*parts else {
        unreachable!("{parts:?}")
    };
    let (first, whole) = (charts(&first.what), charts(&whole.what));
    // The page is there at once, and what was on it stays when the songs come.
    assert!(first.songs.is_empty() && !first.artists.is_empty());
    assert_eq!(
        (&first.lists, &first.artists),
        (&whole.lists, &whole.artists)
    );
    let titles: Vec<_> = whole.lists.iter().map(|list| &*list.title).collect();
    assert_eq!(
        titles,
        [
            "Trending 20 United Kingdom",
            "Daily Top Music Videos - United Kingdom",
            "Top 100 Music Videos United Kingdom",
            "Top 100 Live Performances - United Kingdom",
        ]
    );
    let ways: Vec<_> = whole.artists.iter().map(|artist| artist.trend).collect();
    assert_eq!(ways, [Trend::Same, Trend::Same, Trend::Up, Trend::Down]);
    assert_eq!(
        &*whole.artists.first().unwrap().artist.detail,
        "67.7M subscribers"
    );
    assert_eq!(
        *whole.trends,
        [Trend::Up, Trend::Up, Trend::Same, Trend::Up]
    );
    assert_eq!(whole.songs.len(), whole.trends.len());
    let song = whole.songs.first().unwrap();
    assert_eq!(song.duration.map(|length| length.as_secs()), Some(243));
}

#[test]
fn a_chart_without_its_songs_is_still_a_chart() {
    let site = Site::new(|ask| match &*ask.name {
        "browse FEmusic_charts" => Reply::Json(real("charts")),
        _ => Reply::Json(r#"{"contents": {"new": {}}}"#.into()),
    });
    let dir = tempfile::tempdir().unwrap();
    let catalog = open_at(&site, dir.path(), None);
    let page = last(all(|each| {
        catalog.explore(Explore::Charts("GB".into()), each)
    }));
    let charts = charts(&page);
    assert!(charts.songs.is_empty() && charts.lists.len() == 4);
}

#[test]
fn whole_shelves_and_moods_open_as_lists() {
    let (site, dir) = (site(), tempfile::tempdir().unwrap());
    let catalog = open_at(&site, dir.path(), None);
    let Explored::Shelves(albums) = last(all(|each| catalog.explore(Explore::Albums, each))) else {
        unreachable!()
    };
    let counts: Vec<_> = albums.iter().map(|shelf| shelf.items.len()).collect();
    assert_eq!(counts, [3]);
    let mood = Explore::Mood("quiet==".into());
    let Explored::Shelves(lists) = last(all(|each| catalog.explore(mood, each))) else {
        unreachable!()
    };
    assert_eq!(
        lists.iter().map(|shelf| shelf.items.len()).sum::<usize>(),
        4
    );
    assert!(lists.iter().all(|shelf| !shelf.title.is_empty()));
    let Explored::Songs(videos) = last(all(|each| catalog.explore(Explore::Videos, each))) else {
        unreachable!()
    };
    assert_eq!(videos.len(), 2);
}

/// Where the site has become another one, the helper is asked, and says the same things.
#[test]
fn the_helper_knows_these_pages_too() {
    let dir = tempfile::tempdir().unwrap();
    let catalog = open(dir.path(), modules());
    let page = last(all(|each| catalog.explore(Explore::Front, each)));
    let front = front(&page);
    let songs = |list: &[Arc<sung_model::Track>]| -> Vec<String> {
        list.iter().map(|track| track.id.0.to_string()).collect()
    };
    assert_eq!(songs(&front.videos), ["video000001"]);
    assert_eq!((front.albums.len(), front.moods.len()), (1, 1));
    let page = last(all(|each| {
        catalog.explore(Explore::Charts("SE".into()), each)
    }));
    let charts = charts(&page);
    assert_eq!(&*charts.lists.first().unwrap().title, "Top SE");
    let artist = charts.artists.first().unwrap();
    assert_eq!(
        (artist.trend, &*artist.artist.detail),
        (Trend::Up, "2M subscribers")
    );
    for (what, count) in [
        (Explore::Albums, 1),
        (Explore::Mood("quiet==".into()), 1),
        (Explore::Videos, 1),
    ] {
        let page = last(all(|each| catalog.explore(what.clone(), each)));
        let groups: usize = page.groups().map(<[_]>::len).sum();
        assert_eq!(groups + page.songs().len(), count, "{what:?}");
    }
}

#[test]
fn a_page_of_another_shape_is_no_empty_page() {
    let site = Site::new(|_| {
        let page = real("explore");
        Reply::Json(page.replace("musicCarouselShelfRenderer", "newShelfRenderer"))
    });
    let dir = tempfile::tempdir().unwrap();
    let catalog = open_at(&site, dir.path(), None);
    for what in [
        Explore::Front,
        Explore::Charts("GB".into()),
        Explore::Albums,
    ] {
        // There is no helper here, so it is this program that is too old for the site.
        let answer = wait(|each| catalog.explore(what, each));
        assert_eq!(answer.unwrap_err(), Error::Old("Sung".to_owned()));
    }
}
