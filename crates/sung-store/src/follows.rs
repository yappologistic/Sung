//! The artists and podcasts that somebody follows.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sung_model::{Collection, TrackId};

use crate::Store;

/// The name of the note that holds them.
pub(crate) const FOLLOWS: &str = "follows";

/// All of it. Times are in seconds since 1970.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedFollows {
    /// Whom, the last one chosen last.
    pub rows: Vec<Followed>,
    /// The long recordings that were heard to their end, the latest last.
    pub heard: Vec<TrackId>,
}

/// One of them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Followed {
    /// Who or what.
    pub group: Collection,
    /// When it was looked at last, 0 before the first time.
    pub looked: u64,
    /// The ids of what is no news any more, or never was.
    pub known: Vec<Arc<str>>,
    /// What is new, the latest first.
    pub news: Vec<News>,
}

/// A new album, or a new episode.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct News {
    /// The id of the album or of the episode.
    pub id: Arc<str>,
    /// How it is shown. An episode leads to its podcast.
    pub shown: Collection,
    /// When it came, or was found.
    pub at: u64,
}

impl Store {
    /// Saves whom somebody follows. Replaces what was saved before, so the caller sees to it that
    /// there is an end to it.
    pub fn save_follows(&self, follows: &SavedFollows) {
        self.note(FOLLOWS, follows);
    }
}
