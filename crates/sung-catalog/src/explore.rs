//! What the site has for everybody: new music, charts, moods and kinds.
//!
//! A page is a row of shelves, and a shelf is known by what is on it and not by its name or place:
//! the site moves them about, and leaves out one that has nothing for a country.

use std::sync::Arc;

use serde_json::{Value, json};
use sung_model::{
    Charts, Collection, Explore, Explored, Front, Mood, Ranked, Shelf, Source, Track, TrackId,
    Trend,
};
use sung_net::Cancel;

use crate::Part;
use crate::answers;
use crate::lean::{at, list, text, whole};
use crate::rows::{self, all};
use crate::site::{Site, Trouble};

/// The most that is kept of a page: new albums are some 160, and a mood has up to 20 shelves of
/// 50.
const MOST: usize = 200;
/// The songs of a chart that stand on the page itself. The rest is in its playlist.
const RANKS: usize = 40;

const SHELF: &str = "musicCarouselShelfRenderer";
const TILE: &str = "musicTwoRowItemRenderer";
const ROW: &str = "musicResponsiveListItemRenderer";

fn browse(site: &Site, body: Value, cancel: &Cancel) -> Result<Value, Trouble> {
    site.ask("browse", body, cancel)
}

/// A page of what there is for everybody. Charts come in two parts, of which the first has no
/// songs yet.
pub(crate) fn page(
    site: &Site,
    what: &Explore,
    cancel: &Cancel,
    give: &mut dyn FnMut(Part<Explored>),
) -> Result<(), Trouble> {
    let ask = |id: &str| browse(site, json!({"browseId": id}), cancel);
    let page = match what {
        Explore::Front => Explored::Front(Arc::new(front(&ask("FEmusic_explore")?)?)),
        Explore::Albums => Explored::Shelves(shelves(&ask("FEmusic_new_releases_albums")?)?),
        Explore::Videos => Explored::Songs(videos(&ask("FEmusic_new_releases_videos")?)?),
        Explore::Mood(id) => {
            let of = "FEmusic_moods_and_genres_category";
            let answer = browse(site, json!({"browseId": of, "params": &**id}), cancel)?;
            Explored::Shelves(shelves(&answer)?)
        }
        Explore::Charts(country) => {
            let body = json!({
                "browseId": "FEmusic_charts",
                "formData": {"selectedValues": [&**country]},
            });
            return charts(site, &browse(site, body, cancel)?, cancel, give);
        }
    };
    give(Part::whole(page));
    Ok(())
}

/// The parts of a page in one column.
fn sections(answer: &Value) -> Result<&[Value], Trouble> {
    if answer.get("contents").is_none() {
        return Err(Trouble::Unavailable);
    }
    let sections = answers::sections(answer, "singleColumnBrowseResultsRenderer");
    Ok(list(sections.ok_or(Trouble::Shape)?, "contents"))
}

/// What there is to discover, without the shelves that nothing here knows.
pub(crate) fn front(answer: &Value) -> Result<Front, Trouble> {
    let mut front = Front::default();
    for shelf in sections(answer)?.iter().filter_map(|part| part.get(SHELF)) {
        let rows = list(shelf, "contents");
        // Each shelf is one of these or none.
        let (albums, moods): (Vec<_>, Vec<_>) = (
            rows.iter().filter_map(rows::tile).collect(),
            rows.iter().filter_map(mood).collect(),
        );
        if !albums.is_empty() {
            front.albums = albums.into();
        } else if !moods.is_empty() {
            front.moods = moods.into();
        } else if rows.iter().any(|row| row.get(TILE).is_some()) {
            front.videos = songs(rows, video).into();
        }
    }
    if front.is_empty() {
        return Err(Trouble::Shape);
    }
    Ok(front)
}

fn songs(rows: &[Value], make: impl Fn(&Value) -> Option<Track>) -> Vec<Arc<Track>> {
    let songs = rows.iter().filter_map(make).map(Arc::new);
    songs.take(MOST).collect()
}

/// A mood or a kind of music on its button.
fn mood(item: &Value) -> Option<Mood> {
    let button = item.get("musicNavigationButtonRenderer")?;
    let leads = at(button, "clickCommand/browseEndpoint")?;
    if text(leads, "browseId") != Some("FEmusic_moods_and_genres_category") {
        return None;
    }
    let name = whole(button, "buttonText/runs");
    let colour = at(button, "solid/leftStripeColor").and_then(Value::as_u64);
    Some(Mood {
        name: (!name.is_empty()).then(|| name.into())?,
        // It has its transparency in front.
        colour: colour
            .and_then(|colour| u32::try_from(colour & 0xff_ffff).ok())
            .unwrap_or_default(),
        id: text(leads, "params")?.into(),
    })
}

/// A video on a shelf.
pub(crate) fn video(item: &Value) -> Option<Track> {
    let tile = item.get(TILE)?;
    let id = text(tile, "navigationEndpoint/watchEndpoint/videoId")?;
    let said = rows::line(list(tile, "subtitle/runs"), false);
    Some(Track {
        id: TrackId(id.into()),
        source: Source::YouTube,
        remote: id.into(),
        title: text(tile, "title/runs/0/text")?.into(),
        artists: said.artists,
        album: None,
        duration: None,
        art: rows::art(
            tile,
            "thumbnailRenderer/musicThumbnailRenderer/thumbnail/thumbnails",
        ),
        explicit: false,
    })
}

/// The shelves of a page, or its one grid as a shelf.
pub(crate) fn shelves(answer: &Value) -> Result<Arc<[Shelf]>, Trouble> {
    let sections = sections(answer)?;
    let shelf = |section: &Value| {
        let grid = section.get("gridRenderer").map(|grid| Shelf {
            title: whole(grid, "header/gridHeaderRenderer/title/runs").into(),
            items: list(grid, "items").iter().filter_map(rows::tile).collect(),
        });
        let shelf = grid.or_else(|| answers::carousel(section))?;
        let items = shelf.items.iter().take(MOST).cloned().collect();
        (!shelf.items.is_empty()).then_some(Shelf { items, ..shelf })
    };
    let shelves: Arc<[Shelf]> = sections.iter().filter_map(shelf).collect();
    if shelves.is_empty() && !sections.is_empty() {
        return Err(Trouble::Shape);
    }
    Ok(shelves)
}

/// The videos of a page that is one grid.
pub(crate) fn videos(answer: &Value) -> Result<Arc<[Arc<Track>]>, Trouble> {
    let grids = sections(answer)?.iter();
    let rows = grids.flat_map(|section| list(section, "gridRenderer/items"));
    let videos: Arc<[_]> = rows.filter_map(video).map(Arc::new).take(MOST).collect();
    if videos.is_empty() {
        return Err(Trouble::Shape);
    }
    Ok(videos)
}

/// Where a row of a chart says that it goes.
fn trend(row: &Value) -> Trend {
    let icon = "customIndexColumn/musicCustomIndexColumnRenderer/icon/iconType";
    match text(row, icon) {
        Some(icon) if icon.ends_with("UP") => Trend::Up,
        Some(icon) if icon.ends_with("DOWN") => Trend::Down,
        _ => Trend::Same,
    }
}

/// The rows of a chart that `make` knows, and where each goes.
fn ranked<T>(
    rows: &[Value],
    make: impl Fn(&Value) -> Option<T>,
) -> impl Iterator<Item = (T, Trend)> {
    let rows = rows.iter();
    let rows = rows.filter_map(move |row| Some((make(row)?, trend(row.get(ROW)?))));
    rows.take(RANKS)
}

/// The page of the charts, with the playlists in the order that people look for them: the one of
/// this day or week for songs and videos first, those of concerts last.
pub(crate) fn charts_page(answer: &Value) -> Result<Charts, Trouble> {
    let mut charts = Charts::default();
    for shelf in sections(answer)?.iter().filter_map(|part| part.get(SHELF)) {
        let rows = list(shelf, "contents");
        let lists: Vec<Collection> = rows.iter().filter_map(rows::tile).collect();
        if !lists.is_empty() {
            charts.lists = in_order(lists).into();
        } else if rows.iter().any(|row| row.get(ROW).is_some()) {
            // Genres have a shelf like it in some countries, and that is the second.
            let artist = |row: &Value| {
                let found = rows::found_group(row, false)?;
                Some(Collection {
                    detail: fans(row).unwrap_or(found.detail),
                    ..found
                })
            };
            if charts.artists.is_empty() {
                let artists = ranked(rows, artist);
                let artists = artists.map(|(artist, trend)| Ranked { artist, trend });
                charts.artists = artists.collect();
            }
        }
    }
    if charts.lists.is_empty() && charts.artists.is_empty() {
        return Err(Trouble::Shape);
    }
    Ok(charts)
}

/// "2.38M subscribers" of an artist's row.
fn fans(row: &Value) -> Option<Arc<str>> {
    let columns = "flexColumns/1/musicResponsiveListItemFlexColumnRenderer/text/runs";
    let words = whole(row.get(ROW)?, columns);
    (!words.is_empty()).then(|| words.into())
}

fn in_order(mut lists: Vec<Collection>) -> Vec<Collection> {
    let place = |list: &Collection| {
        let title = list.title.to_lowercase();
        let first = ["top songs", "trending", "daily", "music videos"];
        let place = first.iter().position(|words| title.contains(words));
        place.unwrap_or(first.len())
    };
    lists.sort_by_key(place);
    lists
}

/// The songs a chart begins with.
pub(crate) fn chart_songs(answer: &Value) -> Result<Vec<(Arc<Track>, Trend)>, Trouble> {
    let (_, rows) = answers::columns(answer)?;
    let shelf = rows
        .get("musicPlaylistShelfRenderer")
        .ok_or(Trouble::Shape)?;
    let rows = list(shelf, "contents");
    // Says so if none of them can be read.
    all(
        rows,
        |row| rows::listed_song(row, None).map(drop),
        rows::is_known,
    )?;
    let songs = ranked(rows, |row| rows::listed_song(row, None).map(Arc::new));
    Ok(songs.collect())
}

fn charts(
    site: &Site,
    answer: &Value,
    cancel: &Cancel,
    give: &mut dyn FnMut(Part<Explored>),
) -> Result<(), Trouble> {
    let mut charts = charts_page(answer)?;
    let first = charts.lists.first().map(|list| Arc::clone(&list.id.id));
    let Some(first) = first else {
        give(Part::whole(Explored::Charts(Arc::new(charts))));
        return Ok(());
    };
    give(Part {
        what: Explored::Charts(Arc::new(charts.clone())),
        next: None,
        is_last: false,
    });
    let body = json!({"browseId": format!("VL{first}")});
    // The page is good enough without them.
    if let Ok(songs) = browse(site, body, cancel).and_then(|answer| chart_songs(&answer)) {
        let (songs, trends): (Vec<_>, Vec<_>) = songs.into_iter().unzip();
        (charts.songs, charts.trends) = (songs.into(), trends.into());
    }
    give(Part::whole(Explored::Charts(Arc::new(charts))));
    Ok(())
}
