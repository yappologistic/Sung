//! The player as MPRIS describes it, worked out from a snapshot. Pure, so that what the shell is
//! told can be compared with what it was told before.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sung_model::{Clock, Repeat, Status, Track};
use zbus::{ObjectPath, Str, Variant};

use crate::board::Shown;

/// The object the specification reserves for "no track".
const NO_TRACK: &str = "/org/mpris/MediaPlayer2/TrackList/NoTrack";
const TRACKS: &str = "/org/mpris/MediaPlayer2/track/";
/// A position this far from where it should be by now was a jump.
const JUMP: Duration = Duration::from_millis(700);

#[derive(Clone, Debug, Default)]
pub(crate) struct View {
    pub(crate) snapshot: Shown,
    /// The cover as an address, once its file is there.
    pub(crate) art: Option<String>,
}

impl View {
    pub(crate) fn status(&self) -> &'static str {
        match self.snapshot.player.status {
            // A song that is being fetched was asked to play. Shells that see anything else
            // here make the play button jump twice on every skip.
            Status::Playing | Status::Loading => "Playing",
            Status::Paused => "Paused",
            Status::Idle | Status::Failed(_) => "Stopped",
        }
    }

    pub(crate) fn repeat(&self) -> &'static str {
        match self.snapshot.player.repeat {
            Repeat::Off => "None",
            Repeat::All => "Playlist",
            Repeat::One => "Track",
        }
    }

    pub(crate) fn has_track(&self) -> bool {
        self.snapshot.player.track.is_some()
    }

    pub(crate) fn can_seek(&self) -> bool {
        self.length().is_some()
    }

    pub(crate) fn length(&self) -> Option<Duration> {
        self.snapshot.player.track.as_ref()?.duration
    }

    pub(crate) fn position(&self, now: Instant) -> Duration {
        self.snapshot.player.clock.position(now, self.length())
    }

    /// The id of the current row of the queue. It is the row's and not the song's, because the
    /// same song may be there twice.
    pub(crate) fn track_id(&self) -> String {
        let queue = &self.snapshot.queue;
        let item = queue.current.and_then(|index| queue.items.get(index));
        match (item, self.has_track()) {
            (Some(item), true) => format!("{TRACKS}{}", item.key),
            _ => NO_TRACK.into(),
        }
    }

    /// <https://www.freedesktop.org/wiki/Specifications/mpris-spec/metadata/>. What is not
    /// known is left out; a length of 0 would be believed.
    pub(crate) fn metadata(&self) -> HashMap<&'static str, Variant<'static>> {
        let mut data = HashMap::new();
        if let Ok(path) = ObjectPath::try_from(self.track_id()) {
            data.insert("mpris:trackid", Variant::from(path));
        }
        let Some(track) = &self.snapshot.player.track else {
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
        if let Some(art) = &self.art {
            data.insert("mpris:artUrl", Variant::from(Str::from(art.clone())));
        }
        data
    }

    /// Whether the metadata of both would be the same.
    pub(crate) fn same_metadata(&self, other: &Self) -> bool {
        let same_track = match (&self.snapshot.player.track, &other.snapshot.player.track) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b) || Track::eq(a, b),
            (None, None) => true,
            _ => false,
        };
        same_track && self.art == other.art && self.track_id() == other.track_id()
    }

    /// Whether the position is somewhere it did not get to by playing. A new track starts anew
    /// and is no jump.
    pub(crate) fn jumped_from(&self, before: &Self) -> bool {
        if !self.has_track() || self.track_id() != before.track_id() {
            return false;
        }
        let Clock { taken, .. } = self.snapshot.player.clock;
        self.position(taken).abs_diff(before.position(taken)) > JUMP
    }
}

/// Times on the bus are microseconds.
pub(crate) fn micros(time: Duration) -> i64 {
    i64::try_from(time.as_micros()).unwrap_or(i64::MAX)
}

/// A file as an address. Only the bytes RFC 3986 lets stand in a path stay as they are.
pub(crate) fn file_address(path: &Path) -> String {
    use std::fmt::Write as _;
    use std::os::unix::ffi::OsStrExt as _;
    let mut address = String::from("file://");
    for byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(byte) {
            address.push(char::from(*byte));
        } else {
            let _ = write!(address, "%{byte:02X}");
        }
    }
    address
}

#[cfg(test)]
mod tests {
    use sung_model::{Player, Problem};

    use super::*;

    /// A shell shows pause for "Playing" and play for all else. While a song is fetched it is
    /// "Playing", or the button would jump twice at every skip.
    #[test]
    fn a_song_on_its_way_counts_as_playing() {
        for (status, said) in [
            (Status::Idle, "Stopped"),
            (Status::Loading, "Playing"),
            (Status::Playing, "Playing"),
            (Status::Paused, "Paused"),
            (Status::Failed(Problem::Offline), "Stopped"),
        ] {
            let mut view = View::default();
            view.snapshot.player = Arc::new(Player {
                status,
                ..Player::default()
            });
            assert_eq!(view.status(), said);
        }
    }
}
