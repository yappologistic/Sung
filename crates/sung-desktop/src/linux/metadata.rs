//! The song as MPRIS describes it.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use zbus::{ObjectPath, Str, Variant};

use crate::view::{View, file_address};

/// The object the specification reserves for "no track".
const NO_TRACK: &str = "/org/mpris/MediaPlayer2/TrackList/NoTrack";
const TRACKS: &str = "/org/mpris/MediaPlayer2/track/";

/// The id of the current row of the queue.
pub(super) fn track_id(view: &View) -> String {
    view.row()
        .map_or_else(|| NO_TRACK.into(), |key| format!("{TRACKS}{key}"))
}

/// <https://www.freedesktop.org/wiki/Specifications/mpris-spec/metadata/>. What is not
/// known is left out; a length of 0 would be believed.
pub(super) fn metadata(view: &View) -> HashMap<&'static str, Variant<'static>> {
    let mut data = HashMap::new();
    if let Ok(path) = ObjectPath::try_from(track_id(view)) {
        data.insert("mpris:trackid", Variant::from(path));
    }
    let Some(track) = &view.snapshot.player.track else {
        return data;
    };
    let text = |text: &Arc<str>| Variant::from(Str::from(text.to_string()));
    data.insert("xesam:title", text(&track.title));
    if !track.artists.is_empty() {
        let names: Vec<String> = track.artists.iter().map(|a| a.name.to_string()).collect();
        data.insert("xesam:artist", Variant::from(names));
    }
    if let Some(album) = &track.album {
        data.insert("xesam:album", text(&album.title));
    }
    if let Some(length) = track.duration {
        data.insert("mpris:length", Variant::from(micros(length)));
    }
    if let Some(art) = &view.art {
        data.insert("mpris:artUrl", Variant::from(Str::from(file_address(art))));
    }
    data
}

/// Times on the bus are microseconds.
pub(super) fn micros(time: Duration) -> i64 {
    i64::try_from(time.as_micros()).unwrap_or(i64::MAX)
}
