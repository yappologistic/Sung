//! The rows the site makes its pages of, and what they are here.
//!
//! What is where in them was learned from `ytmusicapi` (<https://github.com/sigma67/ytmusicapi>,
//! MIT) and from the site's answers. A row says what it is by where it leads: an album's id begins
//! with `MPRE`, an artist's with `UC`, a playlist's with `VL`. The words beside the title are not
//! named, only separated by dots, so they are told apart by their links and their look.
//!
//! A row of a kind that is not known is left out, and a list of which nothing is left is no empty
//! list but a [`Trouble::Shape`]: see [`all`].

use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use sung_model::{
    AlbumRef, Art, ArtistRef, Collection, CollectionId, CollectionKind, Source, Track, TrackId,
};

use crate::Video;
use crate::lean::{at, list, text, whole};
use crate::site::Trouble;

/// A row of a list, with columns.
pub(crate) const WIDE: &str = "musicResponsiveListItemRenderer";
/// A picture with words under it.
const TILE: &str = "musicTwoRowItemRenderer";
const COLUMN: &str = "musicResponsiveListItemFlexColumnRenderer/text/runs";
/// The button that plays a row, over its picture.
const PLAYS: &str = "overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/\
                     playNavigationEndpoint/watchEndpoint/videoId";
/// What kind of film it plays, beside that.
const FILM: &str = "overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/\
                    playNavigationEndpoint/watchEndpoint/watchEndpointMusicSupportedConfigs/\
                    watchEndpointMusicConfig/musicVideoType";
pub(crate) const LEADS: &str = "navigationEndpoint/browseEndpoint/browseId";
pub(crate) const PICTURES: &str = "thumbnail/musicThumbnailRenderer/thumbnail/thumbnails";
/// What stands between two things in a line of words.
pub(crate) const DOT: &str = " \u{2022} ";

/// What becomes of the rows of a list. One that makes no sense is left out. If there are some and
/// none does, it is this program that does not know the site any more, and "nothing found" would
/// be a lie. `is_known` says of a row that is left out whether that is right.
pub(crate) fn all<T>(
    rows: &[Value],
    make: impl Fn(&Value) -> Option<T>,
    is_known: impl Fn(&Value) -> bool,
) -> Result<Vec<T>, Trouble> {
    let found: Vec<T> = rows.iter().filter_map(make).collect();
    if found.is_empty() && !rows.is_empty() && !rows.iter().any(is_known) {
        return Err(Trouble::Shape);
    }
    Ok(found)
}

/// Words with a link, or a separator between two of them.
fn is_separator(run: &Value) -> bool {
    text(run, "text").is_none_or(|text| matches!(text.trim(), "\u{2022}" | "," | "&" | ""))
}

fn is_length(text: &str) -> bool {
    text.contains(':')
        && text
            .split(':')
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
}

/// "3:45" or "1:02:03".
pub(crate) fn length(text: &str) -> Option<Duration> {
    if !is_length(text) {
        return None;
    }
    let seconds = text.split(':').try_fold(0_u64, |sum, part| {
        sum.checked_mul(60)?.checked_add(part.parse().ok()?)
    });
    Track::length(Duration::from_secs(seconds?))
}

fn is_year(text: &str) -> bool {
    text.len() == 4 && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// "765M plays" or "1.2M views". Answers are asked for in English, so these are all there are.
fn is_count(text: &str) -> bool {
    let is_number = text.starts_with(|first: char| first.is_ascii_digit());
    let ends = [
        "plays",
        "play",
        "views",
        "view",
        "likes",
        "like",
        "subscribers",
        "audience",
    ];
    let last = text.rsplit(' ').next();
    is_number && text.contains(' ') && last.is_some_and(|last| ends.contains(&last))
}

/// What a line such as "Song • Miles Davis • Kind of Blue • 9:23" says.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Line {
    pub(crate) artists: Vec<ArtistRef>,
    pub(crate) album: Option<AlbumRef>,
    pub(crate) duration: Option<Duration>,
    pub(crate) year: Option<Arc<str>>,
}

/// Reads a line. What is in front of the first dot and has no link says which kind of thing it is
/// and nothing about it, if `is_mixed`: lists of one kind do not say it.
pub(crate) fn line(runs: &[Value], is_mixed: bool) -> Line {
    let mut line = Line::default();
    let is_kind = |at: usize, run: &Value| {
        is_mixed
            && at == 0
            && self::at(run, "navigationEndpoint").is_none()
            && runs.get(1).and_then(|run| text(run, "text")) == Some(DOT)
    };
    for (at, run) in runs.iter().enumerate() {
        let Some(words) = text(run, "text").filter(|_| !is_separator(run) && !is_kind(at, run))
        else {
            continue;
        };
        let id = text(run, LEADS);
        if let Some(id) = id.filter(|id| id.starts_with("MPRE") || id.contains("release_detail")) {
            line.album = Some(AlbumRef {
                title: words.into(),
                id: Some(id.into()),
            });
        } else if self::at(run, "navigationEndpoint").is_none() && is_length(words) {
            line.duration = length(words);
        } else if self::at(run, "navigationEndpoint").is_none() && is_year(words) {
            line.year = Some(words.into());
        } else if self::at(run, "navigationEndpoint").is_some() || !is_count(words) {
            line.artists.push(ArtistRef {
                name: words.into(),
                id: id.map(Into::into),
            });
        }
    }
    line
}

/// The largest of the pictures at a place.
pub(crate) fn art(from: &Value, place: &str) -> Option<Art> {
    let largest = list(from, place).last()?;
    // Anything else would be the path of a file here.
    let url = text(largest, "url").filter(|url| url.starts_with("http"))?;
    Some(Art(url.into()))
}

fn is_explicit(row: &Value, badges: &str) -> bool {
    let icon = "musicInlineBadgeRenderer/icon/iconType";
    let mut badges = list(row, badges).iter();
    badges.any(|badge| text(badge, icon) == Some("MUSIC_EXPLICIT_BADGE"))
}

/// The words in a column of a wide row.
pub(crate) fn column(row: &Value, number: usize) -> &[Value] {
    let column = list(row, "flexColumns").get(number);
    column.map_or(&[], |column| list(column, COLUMN))
}

fn is_playable(row: &Value) -> bool {
    text(row, "musicItemRendererDisplayPolicy")
        != Some("MUSIC_ITEM_RENDERER_DISPLAY_POLICY_GREY_OUT")
}

/// Whether it is a row for something that is known and not wanted: a song that cannot be played
/// here, or something other than music.
pub(crate) fn is_known(item: &Value) -> bool {
    let Some(row) = item.get(WIDE).or_else(|| item.get(TILE)) else {
        // Between the rows stand tokens for the next ones and messages.
        return item.get("continuationItemRenderer").is_some();
    };
    let leads = text(row, LEADS).or_else(|| {
        text(
            row,
            "title/runs/0/navigationEndpoint/browseEndpoint/browseId",
        )
    });
    !is_playable(row) || leads.is_some() || at(row, "navigationEndpoint").is_some()
}

/// A song in a list of results. `is_mixed` if the list has other things as well.
pub(crate) fn found_song(item: &Value, is_mixed: bool) -> Option<Track> {
    let row = item.get(WIDE)?;
    let id = text(row, PLAYS).filter(|_| is_playable(row))?;
    let title = text(column(row, 0).first()?, "text")?;
    let line = line(column(row, 1), is_mixed);
    Some(Track {
        id: TrackId(id.into()),
        source: Source::YouTube,
        remote: id.into(),
        title: title.into(),
        artists: line.artists,
        album: line.album,
        duration: line.duration,
        art: art(row, PICTURES),
        explicit: is_explicit(row, "badges"),
    })
}

/// A video in a list of them, and whether it is the one that was made for its song. Others are of
/// a concert, or somebody's own with a picture that stands still.
pub(crate) fn found_video(item: &Value) -> Option<Video> {
    let track = found_song(item, false)?;
    let kind = item.get(WIDE).and_then(|row| text(row, FILM));
    Some(Video {
        track,
        is_official: kind == Some("MUSIC_VIDEO_TYPE_OMV"),
    })
}

/// A song of an album or a playlist. What an album says about all of its songs is in `album`.
pub(crate) fn listed_song(item: &Value, album: Option<&AlbumRow<'_>>) -> Option<Track> {
    let row = item.get(WIDE)?;
    let id = text(row, PLAYS).filter(|_| is_playable(row))?;
    let title = text(column(row, 0).first()?, "text")?;
    let mut said = Line::default();
    for number in 1..list(row, "flexColumns").len() {
        let more = line(column(row, number), false);
        if said.artists.is_empty() {
            said.artists = more.artists;
        }
        said.album = said.album.or(more.album);
        said.duration = said.duration.or(more.duration);
    }
    let fixed = at(
        row,
        "fixedColumns/0/musicResponsiveListItemFixedColumnRenderer/text",
    );
    let fixed =
        fixed.and_then(|fixed| text(fixed, "simpleText").or_else(|| text(fixed, "runs/0/text")));
    let own = art(row, PICTURES);
    let (artists, name, picture) = match album {
        Some(album) => (
            if said.artists.is_empty() {
                album.artists.to_vec()
            } else {
                said.artists
            },
            Some(album.name.clone()),
            own.or_else(|| album.art.cloned()),
        ),
        None => (said.artists, said.album, own),
    };
    Some(Track {
        id: TrackId(id.into()),
        source: Source::YouTube,
        remote: id.into(),
        title: title.into(),
        artists,
        album: name,
        duration: fixed.and_then(length).or(said.duration),
        art: picture,
        explicit: is_explicit(row, "badges"),
    })
}

/// The song of such a row, and how often it was played if the row says so.
pub(crate) fn plays(item: &Value) -> Option<(TrackId, Arc<str>)> {
    let row = item.get(WIDE)?;
    let id = text(row, PLAYS)?;
    let columns = (1..list(row, "flexColumns").len()).flat_map(|number| column(row, number));
    let mut said = columns.filter_map(|run| text(run, "text"));
    let count = said.find(|text| is_count(text) && text.contains("play"))?;
    Some((TrackId(id.into()), count.into()))
}

/// What an album says about all of its songs.
#[derive(Debug)]
pub(crate) struct AlbumRow<'a> {
    pub(crate) name: AlbumRef,
    pub(crate) artists: &'a [ArtistRef],
    pub(crate) art: Option<&'a Art>,
}

/// A song in a queue the site made up: radio, or the song itself.
pub(crate) fn queued_song(item: &Value) -> Option<Track> {
    let wrapped = "playlistPanelVideoWrapperRenderer/primaryRenderer/playlistPanelVideoRenderer";
    let row = item
        .get("playlistPanelVideoRenderer")
        .or_else(|| at(item, wrapped))?;
    if row.get("unplayableText").is_some() {
        return None;
    }
    let id = text(row, "videoId")?;
    let line = line(list(row, "longBylineText/runs"), false);
    Some(Track {
        id: TrackId(id.into()),
        source: Source::YouTube,
        remote: id.into(),
        title: text(row, "title/runs/0/text")?.into(),
        artists: line.artists,
        album: line.album,
        duration: text(row, "lengthText/runs/0/text").and_then(length),
        art: art(row, "thumbnail/thumbnails"),
        explicit: is_explicit(row, "badges"),
    })
}

/// Which kind of group an id is of, and the id without what pages put in front of it.
pub(crate) fn group_id(browse: &str) -> Option<CollectionId> {
    let (kind, id) = if browse.starts_with("MPRE") {
        (CollectionKind::Album, browse)
    } else if browse.starts_with("UC") || browse.starts_with("MPLAUC") {
        (CollectionKind::Artist, browse)
    } else {
        // Pages name a playlist with a leading VL, players without.
        (CollectionKind::OnlinePlaylist, browse.strip_prefix("VL")?)
    };
    (!id.is_empty()).then(|| CollectionId {
        kind,
        id: id.into(),
    })
}

/// The small line under a title.
fn joined<'a>(parts: impl IntoIterator<Item = &'a str>) -> String {
    let mut joined = String::new();
    for part in parts.into_iter().filter(|part| !part.is_empty()) {
        if !joined.is_empty() {
            joined.push_str(" · ");
        }
        joined.push_str(part);
    }
    joined
}

/// "Album · Miles Davis · 1959".
pub(crate) fn album_line(kind: &str, line: &Line) -> Arc<str> {
    let names: Vec<&str> = line.artists.iter().map(|artist| &*artist.name).collect();
    let year = line.year.as_deref().unwrap_or_default();
    joined([kind, &names.join(", "), year]).into()
}

/// A group in a list of results, or `None` for anything else, such as a podcast.
pub(crate) fn found_group(item: &Value, is_mixed: bool) -> Option<Collection> {
    let row = item.get(WIDE)?;
    let id = group_id(text(row, LEADS)?)?;
    let title = text(column(row, 0).first()?, "text")?;
    let about = column(row, 1);
    let first = about.first().and_then(|run| text(run, "text"));
    let detail = match id.kind {
        CollectionKind::Album => album_line(first.unwrap_or("Album"), &line(about, true)),
        CollectionKind::Artist => "Artist".into(),
        _ => author(about, is_mixed).unwrap_or("Playlist").into(),
    };
    Some(Collection {
        id,
        title: title.into(),
        detail,
        art: art(row, PICTURES),
    })
}

/// Whose playlist it is: "Miles • 1.7M views", in a mixed list behind "Playlist • ". A line with
/// fewer parts does not say it.
fn author(about: &[Value], is_mixed: bool) -> Option<&str> {
    let first = if is_mixed { 2 } else { 0 };
    let name = about.get(first).filter(|_| about.len() == first + 3)?;
    text(name, "text")
}

/// The best match of a search on its card, or `None` if that is no group.
pub(crate) fn card(card: &Value) -> Option<Collection> {
    let title = at(card, "title/runs/0")?;
    let id = group_id(text(title, LEADS)?)?;
    let about = list(card, "subtitle/runs");
    let first = about.first().and_then(|run| text(run, "text"));
    let detail = match id.kind {
        CollectionKind::Album => album_line(first.unwrap_or("Album"), &line(about, true)),
        CollectionKind::Artist => "Artist".into(),
        _ => author(about, true).unwrap_or("Playlist").into(),
    };
    Some(Collection {
        id,
        title: text(title, "text")?.into(),
        detail,
        art: art(card, PICTURES),
    })
}

/// A group on a shelf, or `None` for anything else, such as a song or a podcast.
pub(crate) fn tile(item: &Value) -> Option<Collection> {
    let tile = item.get(TILE)?;
    let title = text(tile, "title/runs/0/text")?;
    let about = list(tile, "subtitle/runs");
    let leads = text(
        tile,
        "title/runs/0/navigationEndpoint/browseEndpoint/browseId",
    );
    let plays = "navigationEndpoint/watchPlaylistEndpoint/playlistId";
    let id = match leads {
        Some(leads) => group_id(leads)?,
        // A mix that has no page of its own.
        None => CollectionId {
            kind: CollectionKind::OnlinePlaylist,
            id: text(tile, plays)?.into(),
        },
    };
    let detail: Arc<str> = match id.kind {
        CollectionKind::Album => {
            let first = about.first().and_then(|run| text(run, "text"));
            let linked = |run: &&Value| at(run, "navigationEndpoint").is_some();
            // Names without a link are left out: the site puts other words among them.
            let artists = about.iter().filter(linked).filter_map(|run| {
                Some(ArtistRef {
                    name: text(run, "text")?.into(),
                    id: None,
                })
            });
            let mut words = about.iter().filter_map(|run| text(run, "text"));
            let line = Line {
                artists: artists.collect(),
                year: words.find(|text| is_year(text)).map(Into::into),
                ..Line::default()
            };
            let kind = first
                .filter(|first| !is_year(first) && !about.first().is_some_and(|run| linked(&run)));
            album_line(kind.unwrap_or("Album"), &line)
        }
        CollectionKind::Artist => "Artist".into(),
        _ if leads.is_none() => "Playlist".into(),
        _ => {
            let counted = |run: &Value| {
                text(run, "text").is_some_and(|text| {
                    text.starts_with(|first: char| first.is_ascii_digit()) && text.contains(' ')
                })
            };
            let named = about
                .first()
                .filter(|_| about.len() == 3 && about.last().is_some_and(counted));
            let words = named.and_then(|run| text(run, "text")).map(str::to_owned);
            let words = words.unwrap_or_else(|| whole(tile, "subtitle/runs"));
            if words.is_empty() {
                "Playlist".into()
            } else {
                words.into()
            }
        }
    };
    Some(Collection {
        id,
        title: title.into(),
        detail,
        art: art(
            tile,
            "thumbnailRenderer/musicThumbnailRenderer/thumbnail/thumbnails",
        ),
    })
}
