//! What a page of the catalogue says of an artist or an album beyond their songs.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::Value;
use sung_model::{Extra, Track, TrackId};

use crate::answers::carousel;
use crate::lean::{list, whole};
use crate::{explore, rows};

/// The most text about somebody, in letters. The longest there is has a few thousand.
const MOST: usize = 8_000;

/// Of an artist, from the head of their page and its sections.
pub(crate) fn of_artist(head: &Value, sections: &[Value]) -> Extra {
    let songs = sections
        .iter()
        .find_map(|section| section.get("musicShelfRenderer"));
    let videos = sections.iter().filter_map(|section| {
        let shelf = section.get("musicCarouselShelfRenderer")?;
        let place = "header/musicCarouselShelfBasicHeaderRenderer/title/runs";
        ["Videos", "Live performances"]
            .contains(&whole(shelf, place).as_str())
            .then(|| list(shelf, "contents"))
    });
    let videos: Vec<Arc<Track>> = videos
        .flatten()
        .filter_map(explore::video)
        .map(Arc::new)
        .collect();
    Extra {
        about: about(&whole(head, "description/runs")),
        audience: whole(head, "monthlyListenerCount/runs").into(),
        plays: plays(songs.map_or(&[], |songs| list(songs, "contents"))),
        videos: videos.into(),
        ..Extra::default()
    }
}

/// Of an album, from its head and its rows. What follows them is only for whoever has an account
/// but for the other versions.
pub(crate) fn of_album(answer: &Value, head: &Value, rows: &[Value]) -> Extra {
    let sections = "contents/twoColumnBrowseResultsRenderer/secondaryContents/\
                    sectionListRenderer/contents";
    let mut shelves = list(answer, sections).iter().filter_map(carousel);
    let versions = shelves.find(|shelf| &*shelf.title == "Other versions");
    let text = "description/musicDescriptionShelfRenderer/description/runs";
    Extra {
        about: about(&whole(head, text)),
        plays: plays(rows),
        versions: versions.map_or_else(Default::default, |shelf| shelf.items),
        ..Extra::default()
    }
}

/// The text without where it is from as an address, which nobody can follow here. The name of the
/// place stays: whoever wrote it is to be named.
pub(crate) fn about(text: &str) -> Arc<str> {
    let short = text
        .char_indices()
        .nth(MOST)
        .map_or(text, |(at, _)| &text[..at]);
    let short = match short.rfind("\n\nFrom Wikipedia") {
        Some(at) => format!("{}\n\nFrom Wikipedia, CC BY-SA", short[..at].trim_end()),
        None => short.trim().to_owned(),
    };
    short.into()
}

/// How often the songs of these rows were played.
fn plays(songs: &[Value]) -> Arc<HashMap<TrackId, Arc<str>>> {
    let said = songs.iter().filter_map(rows::plays);
    Arc::new(said.collect())
}
