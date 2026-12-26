//! Playlists that fill themselves.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::{CollectionId, Source};

/// How long ago a song has to have been heard for a [`Rules`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unheard {
    /// It does not matter.
    #[default]
    Any,
    /// Not in the last so many days: 7, 30, 90 or 365 are offered.
    Days(u16),
    /// It was never heard.
    Never,
}

/// What a song has to be like. Every rule has to hold; an empty one always does. A song that does
/// not say its year or its length fails a rule about it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    /// Words in the title, in any case and order.
    pub title: Arc<str>,
    /// Words in the names of its artists.
    pub artist: Arc<str>,
    /// Words in the title of its album.
    pub album: Arc<str>,
    /// Where it comes from.
    pub source: Option<Source>,
    /// Out in this year or later.
    pub from_year: Option<u16>,
    /// Out in this year or before. Ignored if it is before `from_year`.
    pub to_year: Option<u16>,
    /// At least so many seconds long.
    pub shortest: Option<u32>,
    /// At most so many seconds long. Ignored if it is less than `shortest`.
    pub longest: Option<u32>,
    /// Liked.
    pub liked: bool,
    /// Not heard for some time.
    pub unheard: Unheard,
}

impl Rules {
    /// Whether nothing was chosen, so that every song would do.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// A playlist that holds whatever fits its rules. It is among
/// [`Library::playlists`](crate::Library::playlists) as well.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Smart {
    /// Its page, which is a playlist that cannot be edited.
    pub id: CollectionId,
    /// Its title.
    pub title: Arc<str>,
    /// Its rules.
    pub rules: Rules,
}

impl Smart {
    /// The most there can be.
    pub const MOST: usize = 32;
}
