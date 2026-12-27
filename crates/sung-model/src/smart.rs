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
    /// One of these is enough, and not all of them.
    pub any: bool,
    /// Words in the name of its kind of music.
    pub genre: Arc<str>,
    /// Came into the library in the last so many days.
    pub added: Option<u16>,
    /// Played at least so many times.
    pub plays_least: Option<u32>,
    /// Played at most so many times. Ignored if it is less than `plays_least`.
    pub plays_most: Option<u32>,
    /// Given at least so many stars.
    pub stars: Option<u8>,
    /// At most so many songs: the first in their order.
    pub most: Option<u16>,
    /// The order they are in.
    pub order: SmartOrder,
}

/// What comes first in a playlist that fills itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SmartOrder {
    /// By title.
    #[default]
    Title,
    /// What came into the library last.
    Added,
    /// What was played most.
    MostPlayed,
    /// What was heard last.
    LastHeard,
    /// What was not heard for longest, or never.
    LongestUnheard,
    /// What has the most stars.
    Stars,
    /// What came out last.
    Newest,
    /// Mixed, and another way each day.
    Chance,
}

impl Rules {
    /// Whether nothing was chosen, so that every song would do.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Whether what was liked makes a difference.
    pub fn ask_likes(&self) -> bool {
        self.liked
    }

    /// Whether what was heard makes a difference.
    pub fn ask_plays(&self) -> bool {
        self.unheard != Unheard::Any
            || self.plays_least.is_some()
            || self.plays_most.is_some()
            || matches!(
                self.order,
                SmartOrder::MostPlayed | SmartOrder::LastHeard | SmartOrder::LongestUnheard
            )
    }

    /// Whether stars make a difference.
    pub fn ask_stars(&self) -> bool {
        self.stars.is_some() || self.order == SmartOrder::Stars
    }

    /// Whether what files and sources say beyond the songs makes a difference.
    pub fn ask_tags(&self) -> bool {
        self.from_year.is_some()
            || self.to_year.is_some()
            || !self.genre.is_empty()
            || self.order == SmartOrder::Newest
    }

    /// Whether more has to be known about the songs than they say. See [`Table`](crate::Table).
    pub fn ask_table(&self) -> bool {
        self.ask_stars()
            || self.ask_tags()
            || self.added.is_some()
            || self.plays_least.is_some()
            || self.plays_most.is_some()
            || matches!(self.order, SmartOrder::MostPlayed | SmartOrder::Added)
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
