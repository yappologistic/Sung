//! Which controls the player bar shows at a width, and what is left for the title.
//!
//! Plain arithmetic, so it can be checked for every width without drawing anything. Controls
//! join in one fixed order as the bar widens and the first that does not fit ends the row, so
//! nothing ever leaves while the bar grows.

use sung_theme::{metrics, space};

/// A control of the bar that may be missing. The cover, the title and play never are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The next song.
    Next,
    /// The song before.
    Previous,
    /// The seek slider with its two times.
    Seek,
    /// Opens the queue.
    Queue,
    /// Opens the volume.
    Volume,
    /// Opens the lyrics.
    Lyrics,
    /// Likes the song.
    Like,
    /// Shuffle.
    Shuffle,
    /// Repeat.
    Repeat,
}

/// The order in which parts join.
const ORDER: [Part; 9] = [
    Part::Next,
    Part::Previous,
    Part::Seek,
    Part::Queue,
    Part::Volume,
    Part::Lyrics,
    Part::Like,
    Part::Shuffle,
    Part::Repeat,
];

/// What a bar of some width holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fold {
    parts: &'static [Part],
    /// The width of the title and artist.
    pub title: f32,
    /// The width of the seek slider without its times. 0 when it is not there.
    pub seek: f32,
}

impl Fold {
    /// Whether a part is shown.
    pub fn has(&self, part: Part) -> bool {
        self.parts.contains(&part)
    }

    /// The parts shown, in the order they joined.
    pub fn parts(&self) -> &'static [Part] {
        self.parts
    }
}

/// The room left of the first part that can go: the padding, the cover, play and their gaps.
pub const FIXED: f32 =
    2.0 * space::S + metrics::PLAYER_COVER + space::M + space::M + metrics::PLAY + space::S;
/// Between the last button and the slider's first time.
pub const SEEK_GAP: f32 = space::M;

/// The least the title keeps beside previous and next, and beside anything more.
const TITLE_FLOOR: [f32; 2] = [metrics::TITLE_LEAST, metrics::TITLE_LESS];

/// Folds a bar `width` wide.
pub fn fold(width: f32) -> Fold {
    let mut room = width - FIXED;
    let mut count = 0;
    let [least, less] = TITLE_FLOOR;
    for part in ORDER {
        let (need, floor) = match part {
            Part::Next | Part::Previous => (metrics::TARGET, least),
            Part::Seek => (metrics::SEEK_LEAST + SEEK_GAP, less),
            _ => (metrics::TARGET, less),
        };
        if room - need < floor {
            break;
        }
        room -= need;
        count += 1;
    }
    let parts = ORDER.get(..count).unwrap_or_default();
    // The title grows to its most, then the slider, then the title takes the rest.
    let title = room.min(metrics::TITLE_MOST);
    let mut seek = 0.0;
    let mut rest = room - title;
    if parts.contains(&Part::Seek) {
        let grown = rest.min(metrics::SEEK_MOST - metrics::SEEK_LEAST);
        seek = metrics::SEEK_LEAST + grown - 2.0 * metrics::SEEK_TIME;
        rest -= grown;
    }
    Fold {
        parts,
        title: (title + rest).max(0.0),
        seek,
    }
}
