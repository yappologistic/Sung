//! When a song is worth a notification, and how much of its name.

use std::sync::Arc;

use sung_model::{Status, Track};

use crate::view::View;

/// The longest line, in letters. Nobody reads more of a title in five seconds.
const LETTERS: usize = 200;

/// A row of the queue, by its key. A song may play that is on none.
#[derive(Debug, PartialEq, Eq)]
struct Row(Option<u64>);

/// Remembers which song began last.
#[derive(Debug, Default)]
pub(crate) struct Begun {
    /// The row of the queue it was on, also when nobody was told of it.
    last: Option<Row>,
}

impl Begun {
    /// The song, if another one has begun and that is to be said.
    pub(crate) fn song<'a>(&mut self, now: &'a View) -> Option<&'a Arc<Track>> {
        let shown = &now.snapshot;
        if shown.player.status != Status::Playing {
            return None;
        }
        let track = shown.player.track.as_ref()?;
        // The song that plays while they are turned on, or while private listening ends, is
        // nothing new.
        if self.last.replace(Row(now.row())) == Some(Row(now.row())) {
            return None;
        }
        (shown.notifications && !shown.player.private).then_some(track)
    }
}

/// As much of it as is shown.
pub(crate) fn short(text: &str) -> String {
    text.chars().take(LETTERS).collect()
}
