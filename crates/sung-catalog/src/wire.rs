//! What the helper writes, and the model's types made from it.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Duration;

use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer};
use serde_json::Value;
use sung_model as model;
use sung_model::{Art, ArtistRef, CollectionId, CollectionKind, Source, TrackId};

use crate::Part;

pub(crate) fn all<A, B: From<A>>(items: Vec<A>) -> Vec<B> {
    items.into_iter().map(B::from).collect()
}

pub(crate) fn songs(tracks: Vec<Track>) -> Vec<Arc<model::Track>> {
    tracks
        .into_iter()
        .map(|track| Arc::new(track.into()))
        .collect()
}

/// The rows of a list. One that makes no sense costs only itself, unless none does: then it is the
/// list that makes none.
fn rows<'a, D: Deserializer<'a>, T: DeserializeOwned>(from: D) -> Result<Vec<T>, D::Error> {
    let rows = Vec::<Value>::deserialize(from)?;
    let mut wrong = None;
    let mut found = Vec::with_capacity(rows.len());
    for row in rows {
        match serde_json::from_value(row) {
            Ok(row) => found.push(row),
            Err(error) => wrong = Some(error),
        }
    }
    match wrong {
        Some(error) if found.is_empty() => Err(D::Error::custom(error)),
        _ => Ok(found),
    }
}

/// A list on its own, read like those in a page.
#[derive(Debug, Deserialize)]
#[serde(bound = "T: DeserializeOwned", transparent)]
pub(crate) struct Rows<T>(#[serde(deserialize_with = "rows")] pub(crate) Vec<T>);

/// A length in seconds. Zero means that it is not known.
pub(crate) fn length(seconds: Option<f64>) -> Option<Duration> {
    model::Track::length(Duration::try_from_secs_f64(seconds?).ok()?)
}

#[derive(Debug, Deserialize)]
pub(crate) struct Named {
    #[serde(alias = "title")]
    name: Arc<str>,
    id: Option<Arc<str>>,
}

impl From<Named> for ArtistRef {
    fn from(from: Named) -> Self {
        Self {
            name: from.name,
            id: from.id,
        }
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct Track {
    id: Arc<str>,
    title: Arc<str>,
    artists: Vec<Named>,
    album: Option<Named>,
    seconds: Option<f64>,
    art: Option<Arc<str>>,
    explicit: bool,
}

impl From<Track> for model::Track {
    fn from(from: Track) -> Self {
        Self {
            id: TrackId(Arc::clone(&from.id)),
            source: Source::YouTube,
            remote: from.id,
            title: from.title,
            artists: all(from.artists),
            album: from.album.map(|album| model::AlbumRef {
                title: album.name,
                id: album.id,
            }),
            duration: length(from.seconds),
            art: from.art.map(Art),
            explicit: from.explicit,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Album,
    Playlist,
    Artist,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Collection {
    kind: Kind,
    id: Arc<str>,
    title: Arc<str>,
    detail: Arc<str>,
    art: Option<Arc<str>>,
}

impl From<Collection> for model::Collection {
    fn from(from: Collection) -> Self {
        Self {
            id: CollectionId {
                kind: match from.kind {
                    Kind::Album => CollectionKind::Album,
                    Kind::Playlist => CollectionKind::OnlinePlaylist,
                    Kind::Artist => CollectionKind::Artist,
                },
                id: from.id,
            },
            title: from.title,
            detail: from.detail,
            art: from.art.map(Art),
        }
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct Shelf {
    title: Arc<str>,
    #[serde(deserialize_with = "rows")]
    items: Vec<Collection>,
}

impl From<Shelf> for model::Shelf {
    fn from(from: Shelf) -> Self {
        Self {
            title: from.title,
            items: all(from.items).into(),
        }
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct Search {
    top: Option<Collection>,
    #[serde(deserialize_with = "rows")]
    tracks: Vec<Track>,
    #[serde(deserialize_with = "rows")]
    albums: Vec<Collection>,
    #[serde(deserialize_with = "rows")]
    artists: Vec<Collection>,
    #[serde(deserialize_with = "rows")]
    playlists: Vec<Collection>,
    next: Option<u32>,
}

/// Whether there is more after what came.
fn more(next: Option<u32>) -> model::More {
    match next {
        Some(_) => model::More::There,
        None => model::More::End,
    }
}

impl From<Search> for Part<model::SearchResults> {
    fn from(from: Search) -> Self {
        let what = model::SearchResults {
            top: from.top.map(Into::into),
            tracks: songs(from.tracks).into(),
            albums: all(from.albums).into(),
            artists: all(from.artists).into(),
            playlists: all(from.playlists).into(),
            more: more(from.next),
            ..model::SearchResults::default()
        };
        Self {
            what,
            next: from.next.map(|next| next.to_string().into()),
            is_last: true,
        }
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct Album {
    summary: Collection,
    artists: Vec<Named>,
    year: Option<Arc<str>>,
    #[serde(deserialize_with = "rows")]
    tracks: Vec<Track>,
    #[serde(default)]
    extra: Extra,
}

impl From<Album> for model::Album {
    fn from(from: Album) -> Self {
        Self {
            summary: from.summary.into(),
            artists: all(from.artists),
            year: from.year,
            tracks: songs(from.tracks).into(),
            discs: Arc::default(),
            extra: from.extra.into(),
        }
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct Playlist {
    summary: Collection,
    #[serde(deserialize_with = "rows")]
    tracks: Vec<Track>,
    next: Option<u32>,
    #[serde(default)]
    show: Option<Show>,
}

/// What a podcast says, with a note for each of its episodes.
#[derive(Debug, Deserialize)]
struct Show {
    about: Arc<str>,
    notes: Vec<model::Note>,
}

impl From<Playlist> for Part<model::Playlist> {
    fn from(from: Playlist) -> Self {
        let what = model::Playlist {
            summary: from.summary.into(),
            editable: false,
            more: more(from.next),
            tracks: songs(from.tracks).into(),
            show: from.show.map(|show| {
                Arc::new(model::Show {
                    about: show.about,
                    notes: show.notes.into(),
                })
            }),
        };
        Self {
            what,
            next: from.next.map(|next| next.to_string().into()),
            is_last: true,
        }
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct Artist {
    summary: Collection,
    #[serde(deserialize_with = "rows")]
    popular: Vec<Track>,
    shelves: Vec<Shelf>,
    #[serde(default)]
    extra: Extra,
}

impl From<Artist> for model::Artist {
    fn from(from: Artist) -> Self {
        Self {
            summary: from.summary.into(),
            popular: songs(from.popular).into(),
            shelves: all(from.shelves).into(),
            extra: from.extra.into(),
        }
    }
}

/// What the helper says of an artist or an album beyond their songs.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Extra {
    about: Arc<str>,
    audience: Arc<str>,
    plays: HashMap<Arc<str>, Arc<str>>,
    videos: Vec<Track>,
    versions: Vec<Collection>,
}

impl From<Extra> for Arc<model::Extra> {
    fn from(from: Extra) -> Self {
        let plays = from.plays.into_iter();
        Self::new(model::Extra {
            about: crate::extra::about(&from.about),
            audience: from.audience,
            plays: Arc::new(plays.map(|(id, count)| (TrackId(id), count)).collect()),
            videos: songs(from.videos).into(),
            versions: all(from.versions).into(),
        })
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct Mood {
    name: Arc<str>,
    id: Arc<str>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Ranked {
    #[serde(flatten)]
    what: Collection,
    #[serde(default)]
    trend: String,
}

/// A page of what there is for everybody.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Explored {
    Front {
        #[serde(deserialize_with = "rows")]
        albums: Vec<Collection>,
        #[serde(deserialize_with = "rows")]
        videos: Vec<Track>,
        #[serde(deserialize_with = "rows")]
        moods: Vec<Mood>,
    },
    Charts {
        #[serde(deserialize_with = "rows")]
        lists: Vec<Collection>,
        #[serde(deserialize_with = "rows")]
        artists: Vec<Ranked>,
    },
    Shelves(Vec<Shelf>),
    Songs(Rows<Track>),
}

impl From<Explored> for model::Explored {
    fn from(from: Explored) -> Self {
        match from {
            Explored::Front {
                albums,
                videos,
                moods,
            } => {
                let moods = moods.into_iter().map(|mood| model::Mood {
                    name: mood.name,
                    // The library does not say it.
                    colour: 0,
                    id: mood.id,
                });
                Self::Front(Arc::new(model::Front {
                    albums: all(albums).into(),
                    videos: songs(videos).into(),
                    moods: moods.collect(),
                }))
            }
            Explored::Charts { lists, artists } => {
                let artists = artists.into_iter().map(|artist| model::Ranked {
                    trend: match &*artist.trend {
                        "up" => model::Trend::Up,
                        "down" => model::Trend::Down,
                        _ => model::Trend::Same,
                    },
                    artist: artist.what.into(),
                });
                Self::Charts(Arc::new(model::Charts {
                    lists: all(lists).into(),
                    artists: artists.collect(),
                    ..model::Charts::default()
                }))
            }
            Explored::Shelves(shelves) => Self::Shelves(all(shelves).into()),
            Explored::Songs(videos) => Self::Songs(songs(videos.0).into()),
        }
    }
}

/// A line of lyrics, its times in milliseconds.
#[derive(Debug, Deserialize)]
pub(crate) struct Line {
    text: Arc<str>,
    start: Option<u64>,
    end: Option<u64>,
}

impl From<Line> for model::LyricLine {
    fn from(from: Line) -> Self {
        Self {
            start: from.start.map(Duration::from_millis),
            end: from.end.map(Duration::from_millis),
            text: crate::answers::words(&from.text),
            ..Self::default()
        }
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct Sound {
    url: String,
    headers: BTreeMap<String, String>,
    seconds: Option<f64>,
    #[serde(default)]
    how: String,
}

impl From<Sound> for crate::Sound {
    fn from(from: Sound) -> Self {
        Self {
            url: from.url,
            headers: from.headers.into_iter().collect(),
            duration: length(from.seconds),
            loudness: None,
            how: from.how,
        }
    }
}
