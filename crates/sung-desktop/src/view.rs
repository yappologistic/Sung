//! The player as the desktop is told about it, worked out from a snapshot. Pure, so that what the
//! desktop is told can be compared with what it was told before.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sung_model::{Clock, Repeat, Status, Track};

use crate::board::Shown;

/// A position this far from where it should be by now was a jump.
const JUMP: Duration = Duration::from_millis(700);

#[derive(Clone, Debug, Default)]
pub(crate) struct View {
    pub(crate) snapshot: Shown,
    /// The file of the cover, once it is there.
    pub(crate) art: Option<PathBuf>,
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

    /// The key of the current row of the queue. It is the row's and not the song's, because the same
    /// song may be there twice.
    pub(crate) fn row(&self) -> Option<u64> {
        let queue = &self.snapshot.queue;
        let item = queue.items.get(queue.current?)?;
        self.has_track().then_some(item.key)
    }

    /// Whether the metadata of both would be the same.
    pub(crate) fn same_metadata(&self, other: &Self) -> bool {
        let same_track = match (&self.snapshot.player.track, &other.snapshot.player.track) {
            (Some(a), Some(b)) => std::sync::Arc::ptr_eq(a, b) || Track::eq(a, b),
            (None, None) => true,
            _ => false,
        };
        same_track && self.art == other.art && self.row() == other.row()
    }

    /// Whether the position is somewhere it did not get to by playing. A new track starts anew
    /// and is no jump.
    pub(crate) fn jumped_from(&self, before: &Self) -> bool {
        if !self.has_track() || self.row() != before.row() {
            return false;
        }
        let Clock { taken, .. } = self.snapshot.player.clock;
        self.position(taken).abs_diff(before.position(taken)) > JUMP
    }
}

/// A file as an address. Only the bytes RFC 3986 lets stand in a path stay as they are.
pub(crate) fn file_address(path: &Path) -> String {
    use std::fmt::Write as _;
    let mut address = String::from("file://");
    let bytes = path.as_os_str().as_encoded_bytes();
    // `C:\a b` is `file:///C:/a%20b`: https://www.rfc-editor.org/rfc/rfc8089#appendix-E.2
    if cfg!(windows) {
        address.push('/');
    }
    for (at, byte) in bytes.iter().enumerate() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(byte) {
            address.push(char::from(*byte));
        } else if cfg!(windows) && *byte == b'\\' {
            address.push('/');
        } else if cfg!(windows) && at == 1 && *byte == b':' {
            address.push(':');
        } else {
            let _ = write!(address, "%{byte:02X}");
        }
    }
    address
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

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
