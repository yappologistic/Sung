//! Podcasts: shows and their episodes.
//!
//! To the site a show is a playlist with a page of its own, and an episode a video, so here a show
//! is a playlist too, and all that plays, queues and keeps one works for it. Only what is said
//! about each episode is more than a playlist has.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use sung_model::{
    ArtistRef, Collection, CollectionId, CollectionKind, More, Note, Playlist, SearchResults, Show,
    Source, Track, TrackId,
};
use sung_net::Cancel;

use crate::Part;
use crate::answers::{self, more, next_token};
use crate::lean::{at, list, text, whole};
use crate::rows::{self, DOT, LEADS, PICTURES, WIDE, all, column};
use crate::site::{Site, Trouble};

/// Finds shows only, and episodes only, as the filters on the site's own page do.
const SHOWS: &str = "EgWKAQJQAWoMEA4QChADEAQQCRAF";
const EPISODES: &str = "EgWKAQJIAWoMEA4QChADEAQQCRAF";
/// The most episodes of a show.
const MOST: usize = 1000;
/// The most letters of what is said about one. The longest there are have some 4,000.
const LETTERS: usize = 4000;

const EPISODE: &str = "musicMultiRowListItemRenderer";

/// A length in words: "5 hr 56 min", "24 min", "50 sec".
pub(crate) fn spoken(words: &str) -> Option<Duration> {
    let words: Vec<&str> = words.split_whitespace().collect();
    let (pairs, []) = words.as_chunks::<2>() else {
        return None;
    };
    let seconds = pairs.iter().try_fold(0_u64, |sum, [number, unit]| {
        let of = match unit.trim_end_matches('s') {
            "hr" | "hour" => 3600,
            "min" | "minute" => 60,
            "sec" | "second" => 1,
            _ => return None,
        };
        sum.checked_add(number.parse::<u64>().ok()?.checked_mul(of)?)
    });
    Track::length(Duration::from_secs(seconds?))
}

/// The first letters of a text, up to [`LETTERS`].
fn short(text: &str) -> Arc<str> {
    let end = text.char_indices().nth(LETTERS).map(|(end, _)| end);
    text.get(..end.unwrap_or(text.len())).unwrap_or(text).into()
}

/// An episode in a list of them, with what is said about it. Its line is "214 views • 5h ago", and
/// one that has nobody's views yet says only when it came.
pub(crate) fn episode(item: &Value, show: &[ArtistRef]) -> Option<(Arc<Track>, Note)> {
    let row = item.get(EPISODE)?;
    let id = text(row, "onTap/watchEndpoint/videoId").or_else(|| {
        let page = text(
            row,
            "title/runs/0/navigationEndpoint/browseEndpoint/browseId",
        );
        page?.strip_prefix("MPED")
    })?;
    let said = list(row, "subtitle/runs");
    let when = said.last().and_then(|run| text(run, "text"));
    let length = list(
        row,
        "playbackProgress/musicPlaybackProgressRenderer/durationText/runs",
    );
    let track = Track {
        id: TrackId(id.into()),
        source: Source::YouTube,
        remote: id.into(),
        title: text(row, "title/runs/0/text")?.into(),
        artists: show.to_vec(),
        album: None,
        duration: length.iter().find_map(|run| spoken(text(run, "text")?)),
        art: rows::art(row, PICTURES),
        explicit: false,
    };
    let note = Note {
        when: when.unwrap_or_default().into(),
        text: short(&whole(row, "description/runs")),
    };
    Some((Arc::new(track), note))
}

/// What is no episode and is known all the same.
fn is_other(item: &Value) -> bool {
    item.get("continuationItemRenderer").is_some()
}

struct Episodes {
    list: Vec<(Arc<Track>, Note)>,
    next: Option<Arc<str>>,
}

fn episodes(shelf: &Value, show: &[ArtistRef]) -> Result<Episodes, Trouble> {
    let rows = list(shelf, "contents");
    Ok(Episodes {
        list: all(rows, |row| episode(row, show), is_other)?,
        next: next_token(shelf),
    })
}

/// A show: its newest episodes, or with `after` those that follow. That is how many there were
/// before and what the site said to say for more.
pub(crate) fn show(
    site: &Site,
    id: &str,
    after: Option<(usize, &str)>,
    cancel: &Cancel,
) -> Result<Part<Playlist>, Trouble> {
    match after {
        None => begun(id, &site.ask("browse", json!({"browseId": id}), cancel)?),
        Some((rows, token)) => {
            let answer = site.ask("browse", json!({"continuation": token}), cancel)?;
            followed(id, rows, &answer)
        }
    }
}

/// The page of a show.
pub(crate) fn begun(id: &str, answer: &Value) -> Result<Part<Playlist>, Trouble> {
    let (head, rows) = answers::columns(answer)?;
    let title = whole(head, "title/runs");
    if title.is_empty() {
        return Err(Trouble::Shape);
    }
    let author = at(head, "straplineTextOne/runs/0");
    let show = ArtistRef {
        name: title.as_str().into(),
        id: author.and_then(|run| text(run, LEADS)).map(Into::into),
    };
    let shelf = rows.get("musicShelfRenderer").ok_or(Trouble::Shape)?;
    let found = episodes(shelf, &[show])?;
    let about = "description/musicDescriptionShelfRenderer/description/runs";
    let summary = Collection {
        id: named(id),
        title: title.into(),
        detail: author
            .and_then(|run| text(run, "text"))
            .unwrap_or("Podcast")
            .into(),
        art: rows::art(head, PICTURES),
    };
    Ok(part(summary, short(&whole(head, about)), found, 0))
}

/// The episodes after those that are there.
pub(crate) fn followed(id: &str, rows: usize, answer: &Value) -> Result<Part<Playlist>, Trouble> {
    let summary = Collection {
        id: named(id),
        title: "".into(),
        detail: "".into(),
        art: None,
    };
    let shelf = at(answer, "continuationContents/musicShelfContinuation");
    // One that has run out of rows says nothing.
    let none = Episodes {
        list: Vec::new(),
        next: None,
    };
    let found = shelf.map_or(Ok(none), |shelf| episodes(shelf, &[]))?;
    Ok(part(summary, "".into(), found, rows))
}

fn part(summary: Collection, about: Arc<str>, found: Episodes, before: usize) -> Part<Playlist> {
    let rows = before + found.list.len();
    let next = found.next.filter(|_| rows < MOST && !found.list.is_empty());
    let next: Option<Arc<str>> = next.map(|token| format!("{rows}:{token}").into());
    let (tracks, notes): (Vec<_>, Vec<_>) = found.list.into_iter().unzip();
    Part {
        what: Playlist {
            summary,
            editable: false,
            more: more(next.as_ref()),
            tracks: tracks.into(),
            show: Some(Arc::new(Show {
                about,
                notes: notes.into(),
            })),
        },
        next,
        is_last: true,
    }
}

fn named(id: &str) -> CollectionId {
    CollectionId {
        kind: CollectionKind::OnlinePlaylist,
        id: id.into(),
    }
}

/// What some words find among shows and episodes: first the shows, then both.
pub(crate) fn search(
    site: &Site,
    query: &str,
    cancel: &Cancel,
    give: &mut dyn FnMut(Part<SearchResults>),
) -> Result<(), Trouble> {
    let ask = |params: &str| site.ask("search", json!({"query": query, "params": params}), cancel);
    let mut found = SearchResults {
        playlists: found(&ask(SHOWS)?, found_show)?.into(),
        more: More::Coming,
        ..SearchResults::default()
    };
    give(Part {
        what: found.clone(),
        next: None,
        is_last: false,
    });
    found.tracks = self::found(&ask(EPISODES)?, found_episode)?.into();
    found.more = more(None);
    give(Part::whole(found));
    Ok(())
}

/// The rows of an answer to a search, which may have none.
pub(crate) fn found<T>(
    answer: &Value,
    make: impl Fn(&Value) -> Option<T>,
) -> Result<Vec<T>, Trouble> {
    let sections = answers::sections(answer, "tabbedSearchResultsRenderer");
    let sections = list(sections.ok_or(Trouble::Shape)?, "contents");
    let shelf = sections
        .iter()
        .find_map(|one| one.get("musicShelfRenderer"));
    let rows = shelf.map_or(&[][..], |shelf| list(shelf, "contents"));
    // Each kind stands among the other's results now and then.
    all(rows, make, rows::is_known)
}

/// A show among results.
pub(crate) fn found_show(item: &Value) -> Option<Collection> {
    let row = item.get(WIDE)?;
    let id = text(row, LEADS).filter(|id| id.starts_with(CollectionId::SHOW))?;
    let author = column(row, 1).iter().filter_map(|run| text(run, "text"));
    let mut author = author.filter(|words| *words != DOT && *words != "Podcast");
    Some(Collection {
        id: named(id),
        title: text(column(row, 0).first()?, "text")?.into(),
        detail: author.next_back().unwrap_or("Podcast").into(),
        art: rows::art(row, PICTURES),
    })
}

/// An episode among results. Its line is "2d ago • The show".
pub(crate) fn found_episode(item: &Value) -> Option<Arc<Track>> {
    let row = item.get(WIDE)?;
    let title = column(row, 0).first()?;
    let id = text(title, LEADS)?.strip_prefix("MPED")?;
    let show = column(row, 1).iter().rfind(|run| at(run, LEADS).is_some());
    let show = show
        .and_then(|run| text(run, "text"))
        .map(|name| ArtistRef {
            name: name.into(),
            id: None,
        });
    Some(Arc::new(Track {
        id: TrackId(id.into()),
        source: Source::YouTube,
        remote: id.into(),
        title: text(title, "text")?.into(),
        artists: show.into_iter().collect(),
        album: None,
        duration: None,
        art: rows::art(row, PICTURES),
        explicit: false,
    }))
}
