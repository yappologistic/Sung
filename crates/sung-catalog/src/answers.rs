//! The site's answers as pages: where in them the rows are, and what stands over them.

use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use sung_model::{
    Album, Artist, Collection, CollectionId, CollectionKind, LyricLine, More, SearchFilter, Shelf,
    Track,
};

use crate::Video;
use crate::lean::{at, list, text, whole};
use crate::rows::{self, AlbumRow, all};
use crate::site::Trouble;

/// One kind of result, or the best match among all of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    Best,
    Songs,
    Albums,
    Artists,
    Playlists,
    Videos,
}

impl Kind {
    /// What a filter other than the one for everything asks for.
    pub(crate) fn of(filter: SearchFilter) -> Self {
        match filter {
            // Podcasts are of two kinds, and `podcasts::search` asks for both.
            SearchFilter::All | SearchFilter::Podcasts => Self::Best,
            SearchFilter::Songs => Self::Songs,
            SearchFilter::Albums => Self::Albums,
            SearchFilter::Artists => Self::Artists,
            SearchFilter::Playlists => Self::Playlists,
            SearchFilter::Videos => Self::Videos,
        }
    }

    /// How the site's page asks for it, as `ytmusicapi` found out. `None` for no filter.
    pub(crate) fn params(self) -> Option<&'static str> {
        match self {
            Self::Best => None,
            Self::Songs => Some("EgWKAQIIAWoMEA4QChADEAQQCRAF"),
            Self::Albums => Some("EgWKAQIYAWoMEA4QChADEAQQCRAF"),
            Self::Artists => Some("EgWKAQIgAWoMEA4QChADEAQQCRAF"),
            Self::Playlists => Some("Eg-KAQwIABAAGAAgACgBMABqChAEEAMQCRAFEAo%3D"),
            Self::Videos => Some("EgWKAQIQAWoMEA4QChADEAQQCRAF"),
        }
    }

    /// A part of the heading over its list. The site pads short lists with one of another kind.
    fn heading(self) -> &'static str {
        match self {
            Self::Best => "",
            Self::Songs => "Song",
            Self::Albums => "Album",
            Self::Artists => "Artist",
            Self::Playlists => "playlist",
            Self::Videos => "Video",
        }
    }
}

/// One step of a list of results: about 20 of a kind.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Step {
    pub(crate) songs: Vec<Arc<Track>>,
    pub(crate) groups: Vec<Collection>,
    /// What to say for the next step.
    pub(crate) next: Option<Arc<str>>,
    /// How many rows the site sent, for the helper, which counts them.
    pub(crate) rows: usize,
}

/// What the site's search field shows under it while one types.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Hint {
    /// Words that begin like those that were typed, the likeliest first.
    pub(crate) words: Vec<Arc<str>>,
    /// The best match, if that is a group.
    pub(crate) best: Option<Collection>,
}

const SECTIONS: &str = "tabRenderer/content/sectionListRenderer";

/// The part of a page that has its lists.
pub(crate) fn sections<'a>(page: &'a Value, columns: &str) -> Option<&'a Value> {
    let tabs = at(page, "contents")?.get(columns)?.get("tabs")?;
    at(tabs, "0").and_then(|tab| at(tab, SECTIONS))
}

fn songs(
    rows: &[Value],
    make: impl Fn(&Value) -> Option<Track>,
) -> Result<Vec<Arc<Track>>, Trouble> {
    all(rows, |row| make(row).map(Arc::new), rows::is_known)
}

pub(crate) fn next_token(list: &Value) -> Option<Arc<str>> {
    let place = "continuations/0/nextContinuationData/continuation";
    text(list, place).map(Into::into)
}

/// The first step of one kind of result.
pub(crate) fn step(kind: Kind, answer: &Value) -> Result<Step, Trouble> {
    shelf_of(kind, answer)?.map_or_else(|| Ok(Step::default()), |shelf| rows_of(kind, shelf))
}

/// The videos among the results of a search for them.
pub(crate) fn videos(answer: &Value) -> Result<Vec<Video>, Trouble> {
    let shelf = shelf_of(Kind::Videos, answer)?;
    let rows = shelf.map_or(&[][..], |shelf| list(shelf, "contents"));
    all(rows, rows::found_video, rows::is_known)
}

/// The list of one kind of result. `None` if nothing was found.
fn shelf_of(kind: Kind, answer: &Value) -> Result<Option<&Value>, Trouble> {
    let sections = sections(answer, "tabbedSearchResultsRenderer")
        .and_then(|sections| at(sections, "contents")?.as_array())
        .ok_or(Trouble::Shape)?;
    let shelves = || {
        let shelves = sections.iter();
        shelves.filter_map(|section| section.get("musicShelfRenderer"))
    };
    let is_right = |shelf: &&Value| whole(shelf, "title/runs").contains(kind.heading());
    let shelf = shelves().find(is_right);
    // Without a result there is a word about that.
    let is_said = || {
        let mut sections = sections.iter();
        sections.any(|section| section.get("itemSectionRenderer").is_some())
    };
    if shelf.is_some() || is_said() || shelves().next().is_some() {
        Ok(shelf)
    } else {
        Err(Trouble::Shape)
    }
}

/// The steps after the first.
pub(crate) fn next_step(kind: Kind, answer: &Value) -> Result<Step, Trouble> {
    let shelf = at(answer, "continuationContents/musicShelfContinuation");
    // One that has run out of rows says nothing.
    shelf.map_or_else(|| Ok(Step::default()), |shelf| rows_of(kind, shelf))
}

fn rows_of(kind: Kind, shelf: &Value) -> Result<Step, Trouble> {
    let rows = list(shelf, "contents");
    let mut step = Step {
        next: next_token(shelf).filter(|_| !rows.is_empty()),
        rows: rows.len(),
        ..Step::default()
    };
    if matches!(kind, Kind::Songs | Kind::Videos) {
        step.songs = songs(rows, |row| rows::found_song(row, false))?;
    } else {
        step.groups = all(rows, |row| rows::found_group(row, false), rows::is_known)?;
    }
    Ok(step)
}

/// The best match of a search without a filter, if there is one and it is a group.
pub(crate) fn best(answer: &Value) -> Result<Option<Collection>, Trouble> {
    let sections = sections(answer, "tabbedSearchResultsRenderer").ok_or(Trouble::Shape)?;
    let mut sections = list(sections, "contents").iter();
    let card = sections.find_map(|section| section.get("musicCardShelfRenderer"));
    Ok(card.and_then(rows::card))
}

/// What is shown under the search field.
pub(crate) fn hint(answer: &Value) -> Hint {
    // One visitor in seven gets them in the form of a page.
    let sections = list(answer, "contents").iter();
    let rows = sections.flat_map(|section| {
        let page = list(section, "sectionListRenderer/contents").iter();
        let shelves = page.flat_map(|shelf| list(shelf, "musicShelfRenderer/contents"));
        list(section, "searchSuggestionsSectionRenderer/contents")
            .iter()
            .chain(shelves)
    });
    let mut hint = Hint::default();
    let mut is_first = true;
    for row in rows {
        let words = "searchSuggestionRenderer/navigationEndpoint/searchEndpoint/query";
        if let Some(words) = text(row, words) {
            hint.words.push(words.into());
        } else if std::mem::take(&mut is_first) {
            hint.best = rows::found_group(row, true);
        }
    }
    hint
}

/// Shelves of Home, without those that have no group on them, and how to ask for the next.
pub(crate) fn home(answer: &Value) -> Result<(Vec<Shelf>, Option<Arc<str>>), Trouble> {
    let sections = sections(answer, "singleColumnBrowseResultsRenderer")
        .or_else(|| at(answer, "continuationContents/sectionListContinuation"))
        .ok_or(Trouble::Shape)?;
    let shelves = list(sections, "contents").iter();
    let shelves = shelves.filter_map(|section| {
        let shelf = carousel(section)?;
        (!shelf.items.is_empty()).then_some(shelf)
    });
    Ok((shelves.collect(), next_token(sections)))
}

/// How many shelves an answer for Home has, those with nothing to show among them.
pub(crate) fn home_count(answer: &Value) -> usize {
    let sections = sections(answer, "singleColumnBrowseResultsRenderer")
        .or_else(|| at(answer, "continuationContents/sectionListContinuation"));
    sections.map_or(0, |sections| list(sections, "contents").len())
}

/// A shelf that runs off the edge of the page, with the groups on it.
pub(crate) fn carousel(section: &Value) -> Option<Shelf> {
    let shelf = section
        .get("musicCarouselShelfRenderer")
        .or_else(|| section.get("musicImmersiveCarouselShelfRenderer"))?;
    let title = whole(
        shelf,
        "header/musicCarouselShelfBasicHeaderRenderer/title/runs",
    );
    // A row of which nothing is known is a song, a video or a podcast.
    let items = list(shelf, "contents").iter().filter_map(rows::tile);
    Some(Shelf {
        title: title.into(),
        items: items.collect(),
    })
}

/// The page of a group that is not there has no content at all.
pub(crate) fn columns(answer: &Value) -> Result<(&Value, &Value), Trouble> {
    if answer.get("contents").is_none() {
        return Err(Trouble::Unavailable);
    }
    let place = "contents/twoColumnBrowseResultsRenderer";
    let columns = at(answer, place).ok_or(Trouble::Shape)?;
    let head = at(columns, "tabs/0")
        .and_then(|tab| at(tab, SECTIONS))
        .and_then(|sections| at(sections, "contents/0/musicResponsiveHeaderRenderer"))
        .ok_or(Trouble::Shape)?;
    let list =
        at(columns, "secondaryContents/sectionListRenderer/contents/0").ok_or(Trouble::Shape)?;
    Ok((head, list))
}

const PICTURES: &str = "thumbnail/musicThumbnailRenderer/thumbnail/thumbnails";

/// An album.
pub(crate) fn album(id: &str, answer: &Value) -> Result<Album, Trouble> {
    let (head, rows) = columns(answer)?;
    let title: Arc<str> = whole(head, "title/runs").into();
    if title.is_empty() {
        return Err(Trouble::Shape);
    }
    let about = rows::line(list(head, "subtitle/runs"), true);
    let artists = rows::line(list(head, "straplineTextOne/runs"), false).artists;
    let art = rows::art(head, PICTURES);
    let whole = AlbumRow {
        name: sung_model::AlbumRef {
            title: Arc::clone(&title),
            id: Some(id.into()),
        },
        artists: &artists,
        art: art.as_ref(),
    };
    let rows = at(rows, "musicShelfRenderer/contents")
        .and_then(Value::as_array)
        .ok_or(Trouble::Shape)?;
    let tracks = songs(rows, |row| rows::listed_song(row, Some(&whole)))?;
    let kind = text(head, "subtitle/runs/0/text").unwrap_or("Album");
    let line = rows::Line {
        artists: artists.clone(),
        year: about.year.clone(),
        ..rows::Line::default()
    };
    Ok(Album {
        summary: Collection {
            id: CollectionId {
                kind: CollectionKind::Album,
                id: id.into(),
            },
            title,
            detail: rows::album_line(kind, &line),
            art,
        },
        artists,
        year: about.year,
        extra: Arc::new(crate::extra::of_album(answer, head, rows)),
        tracks: tracks.into(),
        discs: Arc::default(),
    })
}

/// The head of a playlist, its first songs and how to ask for the next.
#[derive(Debug)]
pub(crate) struct Listed {
    pub(crate) title: Arc<str>,
    pub(crate) author: Option<Arc<str>>,
    /// How many songs it says it has.
    pub(crate) count: usize,
    pub(crate) art: Option<sung_model::Art>,
    pub(crate) songs: Songs,
}

/// Songs of a playlist and how to ask for the next.
#[derive(Debug, Default)]
pub(crate) struct Songs {
    pub(crate) tracks: Vec<Arc<Track>>,
    /// How many rows the site sent, those that cannot be played among them.
    pub(crate) rows: usize,
    pub(crate) next: Option<Arc<str>>,
}

/// A playlist.
pub(crate) fn playlist(answer: &Value) -> Result<Listed, Trouble> {
    let (head, rows) = columns(answer)?;
    let shelf = rows
        .get("musicPlaylistShelfRenderer")
        .ok_or(Trouble::Shape)?;
    let title = whole(head, "title/runs");
    if title.is_empty() {
        return Err(Trouble::Shape);
    }
    // "1.7M views • 1,100 songs • 52 minutes", of which the first and the last may be missing.
    let counted = |run: &Value| {
        let words = text(run, "text")?;
        let number = words
            .strip_suffix("songs")
            .or_else(|| words.strip_suffix("song"))
            .or_else(|| words.strip_suffix("tracks"))
            .or_else(|| words.strip_suffix("track"))?;
        let digits: String = number.chars().filter(char::is_ascii_digit).collect();
        digits.parse().ok()
    };
    let author = "facepile/avatarStackViewModel/text/content";
    Ok(Listed {
        title: title.into(),
        author: text(head, author).map(Into::into),
        count: list(head, "secondSubtitle/runs")
            .iter()
            .find_map(counted)
            .unwrap_or(0),
        art: rows::art(head, PICTURES),
        songs: playlist_songs(list(shelf, "contents"))?,
    })
}

/// The songs that follow in a playlist.
pub(crate) fn more_songs(answer: &Value) -> Result<Songs, Trouble> {
    let place = "onResponseReceivedActions/0/appendContinuationItemsAction/continuationItems";
    playlist_songs(list(answer, place))
}

fn playlist_songs(rows: &[Value]) -> Result<Songs, Trouble> {
    let token = rows.last().and_then(|last| {
        let next = at(last, "continuationItemRenderer/continuationEndpoint")?;
        let one = text(next, "continuationCommand/token");
        // It may stand in a list of things to do.
        let several = list(next, "commandExecutorCommand/commands").iter();
        let mut several = several.filter(|command| {
            text(command, "continuationCommand/request") == Some("CONTINUATION_REQUEST_TYPE_BROWSE")
        });
        one.or_else(|| several.find_map(|command| text(command, "continuationCommand/token")))
    });
    Ok(Songs {
        tracks: songs(rows, |row| rows::listed_song(row, None))?,
        rows: rows.len() - usize::from(token.is_some()),
        next: token.map(Into::into),
    })
}

/// An artist with the five songs on the page, which have no lengths, and the playlist that has all
/// of them.
pub(crate) fn artist(id: &str, answer: &Value) -> Result<(Artist, Option<Arc<str>>), Trouble> {
    if answer.get("contents").is_none() {
        return Err(Trouble::Unavailable);
    }
    let sections = sections(answer, "singleColumnBrowseResultsRenderer")
        .or_else(|| sections(answer, "twoColumnBrowseResultsRenderer"))
        .ok_or(Trouble::Shape)?;
    let head = at(answer, "header/musicImmersiveHeaderRenderer").ok_or(Trouble::Shape)?;
    let name = whole(head, "title/runs");
    if name.is_empty() {
        return Err(Trouble::Shape);
    }
    let sections = list(sections, "contents");
    let mut popular = Vec::new();
    let mut longer = None;
    let shelves = sections
        .iter()
        .filter_map(|section| section.get("musicShelfRenderer"));
    if let Some(shelf) = shelves.into_iter().next() {
        popular = songs(list(shelf, "contents"), |row| rows::listed_song(row, None))?;
        let all = "title/runs/0/navigationEndpoint/browseEndpoint/browseId";
        longer = text(shelf, all).map(Into::into);
    }
    let shelves = [
        ("Albums", "Albums"),
        ("Singles & EPs", "Singles and EPs"),
        ("Featured on", "Featured on"),
        ("Playlists by ", "Playlists by them"),
        ("Fans might also like", "Similar artists"),
    ];
    let shelves = shelves.into_iter().filter_map(|(theirs, ours)| {
        let mut all = sections.iter().filter_map(carousel);
        // One of them has the artist's name at its end.
        let is_it = |title: &str| {
            let named = theirs.ends_with(' ') && title.starts_with(theirs);
            named || title.eq_ignore_ascii_case(theirs)
        };
        let shelf = all.find(|shelf| is_it(&shelf.title))?;
        (!shelf.items.is_empty()).then(|| Shelf {
            title: ours.into(),
            items: shelf.items,
        })
    });
    let artist = Artist {
        summary: Collection {
            id: CollectionId {
                kind: CollectionKind::Artist,
                id: id.into(),
            },
            title: name.into(),
            detail: "Artist".into(),
            art: rows::art(head, PICTURES),
        },
        popular: popular.into(),
        shelves: shelves.collect(),
        extra: Arc::new(crate::extra::of_artist(head, sections)),
    };
    Ok((artist, longer))
}

/// What the site would play after a song: songs, and where the words of the first are.
#[derive(Debug)]
pub(crate) struct Watch {
    pub(crate) songs: Vec<Arc<Track>>,
    pub(crate) lyrics: Option<Arc<str>>,
}

fn queued(rows: &[Value]) -> Result<Vec<Arc<Track>>, Trouble> {
    // Between the songs stands what turns the radio on.
    let is_known = |row: &Value| row.get("playlistPanelVideoRenderer").is_some();
    all(rows, |row| rows::queued_song(row).map(Arc::new), is_known)
}

/// The answer to what comes after a song.
pub(crate) fn watch(answer: &Value) -> Result<Watch, Trouble> {
    let place = "contents/singleColumnMusicWatchNextResultsRenderer/tabbedRenderer/\
                 watchNextTabbedResultsRenderer/tabs";
    let tabs = at(answer, place)
        .and_then(Value::as_array)
        .ok_or(Trouble::Shape)?;
    let queue = "tabRenderer/content/musicQueueRenderer/content/playlistPanelRenderer";
    let queue = tabs.first().and_then(|tab| at(tab, queue));
    // That is how it says that there is no such song.
    let queue = queue.ok_or(Trouble::Unavailable)?;
    let kind = "browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType";
    let words = tabs.iter().find_map(|tab| {
        let tab = tab
            .get("tabRenderer")
            .filter(|tab| tab.get("unselectable").is_none())?;
        let leads = at(tab, "endpoint/browseEndpoint")?;
        let is_words = text(leads, kind) == Some("MUSIC_PAGE_TYPE_TRACK_LYRICS");
        text(leads, "browseId").filter(|_| is_words)
    });
    Ok(Watch {
        songs: queued(list(queue, "contents"))?,
        lyrics: words.map(Into::into),
    })
}

/// The words of a song, with times if the answer has them.
pub(crate) fn lyrics(answer: &Value) -> Option<Vec<LyricLine>> {
    let timed = "contents/elementRenderer/newElement/type/componentType/model/timedLyricsModel/\
                 lyricsData/timedLyricsData";
    let lines = list(answer, timed);
    if !lines.is_empty() {
        let time = |line: &Value, which: &str| {
            let time = at(line, "cueRange")?.get(which)?;
            let time = time.as_u64().or_else(|| time.as_str()?.parse().ok())?;
            Some(Duration::from_millis(time))
        };
        let lines = lines.iter().map(|line| LyricLine {
            text: words(text(line, "lyricLine").unwrap_or_default()),
            start: time(line, "startTimeMilliseconds"),
            end: time(line, "endTimeMilliseconds"),
            ..LyricLine::default()
        });
        let mut lines: Vec<LyricLine> = lines.collect();
        // Times are of use when every line has them.
        if lines
            .iter()
            .any(|line| line.start.is_none() || line.end.is_none())
        {
            for line in &mut lines {
                (line.start, line.end) = (None, None);
            }
        }
        return Some(lines);
    }
    let plain = "contents/sectionListRenderer/contents/0/musicDescriptionShelfRenderer/\
                 description/runs/0/text";
    let lines = text(answer, plain)?.lines().map(|line| LyricLine {
        text: words(line),
        ..LyricLine::default()
    });
    Some(lines.collect())
}

/// A line of words, or nothing for a pause, which the catalogue marks with a note sign.
pub(crate) fn words(line: &str) -> Arc<str> {
    let is_pause = line.trim().trim_matches(['♪', '♫', ' ']).is_empty();
    if is_pause { "".into() } else { line.into() }
}

/// Whether there is more after what came.
pub(crate) fn more(next: Option<&Arc<str>>) -> More {
    match next {
        Some(_) => More::There,
        None => More::End,
    }
}

#[cfg(test)]
mod tests;
