//! The columns of a wide list of songs, and what stands in those that the songs themselves do not
//! fill.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sung_language::mark;

use crate::{SortBy, TrackId};

/// A column of a wide list of songs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    /// The title. It is always there.
    Title,
    /// Who it is by. It is always there too.
    Artist,
    /// The album.
    Album,
    /// When it came out.
    Year,
    /// What kind of music it is.
    Genre,
    /// When it came into the library.
    Added,
    /// How often it was played.
    Plays,
    /// When it was heard last.
    Heard,
    /// How many stars it was given.
    Stars,
    /// Where it comes from.
    Source,
    /// How long it is. Its width is always the same.
    Length,
}

impl Column {
    /// All of them, in the order they stand in.
    pub const ALL: [Self; 11] = [
        Self::Title,
        Self::Artist,
        Self::Album,
        Self::Year,
        Self::Genre,
        Self::Added,
        Self::Plays,
        Self::Heard,
        Self::Stars,
        Self::Source,
        Self::Length,
    ];

    /// What it is called.
    pub fn name(self) -> &'static str {
        match self {
            Self::Title => mark!("Title"),
            Self::Artist => mark!("Artist"),
            Self::Album => mark!("Album"),
            Self::Year => mark!("Year"),
            Self::Genre => mark!("Genre"),
            Self::Added => mark!("Added"),
            Self::Plays => mark!("Plays"),
            Self::Heard => mark!("Last heard"),
            Self::Stars => mark!("Stars"),
            Self::Source => mark!("Source"),
            Self::Length => mark!("Length"),
        }
    }

    /// What a list is sorted by with it.
    pub fn sort(self) -> SortBy {
        match self {
            Self::Title => SortBy::Title,
            Self::Artist => SortBy::Artist,
            Self::Album => SortBy::Album,
            Self::Year => SortBy::Year,
            Self::Genre => SortBy::Genre,
            Self::Added => SortBy::Added,
            Self::Plays => SortBy::Plays,
            Self::Heard => SortBy::Heard,
            Self::Stars => SortBy::Stars,
            Self::Source => SortBy::Source,
            Self::Length => SortBy::Length,
        }
    }

    /// Whether a list cannot do without it.
    pub fn is_fixed(self) -> bool {
        matches!(self, Self::Title | Self::Artist)
    }

    /// How much of the room it takes by itself, against the others.
    fn usual(self) -> u16 {
        match self {
            Self::Title => 300,
            Self::Artist | Self::Album => 200,
            Self::Genre | Self::Added | Self::Heard | Self::Source => 120,
            // With room for the arrow beside the name while the list has this order.
            Self::Plays | Self::Stars => 90,
            Self::Year => 70,
            Self::Length => 1,
        }
    }

    /// The name it has in the settings.
    fn key(self) -> &'static str {
        match self {
            Self::Heard => "heard",
            Self::Stars => "stars",
            Self::Title => "title",
            Self::Artist => "artist",
            Self::Album => "album",
            Self::Year => "year",
            Self::Genre => "genre",
            Self::Added => "added",
            Self::Plays => "plays",
            Self::Source => "source",
            Self::Length => "length",
        }
    }
}

/// Which columns a list has, and how much of the room each takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "BTreeMap<String, u16>", into = "BTreeMap<String, u16>")]
pub struct Columns([u16; Column::ALL.len()]);

impl Default for Columns {
    fn default() -> Self {
        let first = [Column::Title, Column::Artist, Column::Album, Column::Length];
        let share = |column: Column| first.contains(&column).then(|| column.usual());
        Self(Column::ALL.map(|column| share(column).unwrap_or_default()))
    }
}

impl From<BTreeMap<String, u16>> for Columns {
    fn from(known: BTreeMap<String, u16>) -> Self {
        Self(Column::ALL.map(|column| {
            let share = known.get(column.key()).copied().unwrap_or_default();
            match share {
                0 if !column.is_fixed() => 0,
                0 => column.usual(),
                _ if column == Column::Length => column.usual(),
                share => share,
            }
        }))
    }
}

impl From<Columns> for BTreeMap<String, u16> {
    fn from(columns: Columns) -> Self {
        let shown = Column::ALL.into_iter().filter(|one| columns.has(*one));
        shown
            .map(|one| (one.key().to_owned(), columns.share(one)))
            .collect()
    }
}

impl Columns {
    /// Whether they are those a list has by itself.
    pub fn is_usual(&self) -> bool {
        *self == Self::default()
    }

    /// Whether a column is there.
    pub fn has(&self, column: Column) -> bool {
        self.share(column) > 0
    }

    /// How much of the room a column takes against the others. 0 if it is not there.
    pub fn share(&self, column: Column) -> u16 {
        self.0.get(column as usize).copied().unwrap_or_default()
    }

    /// Those that share the room, in their order: all but the length.
    pub fn shown(&self) -> impl Iterator<Item = Column> {
        let columns = *self;
        let all = Column::ALL.into_iter();
        all.filter(move |one| *one != Column::Length && columns.has(*one))
    }

    /// The same with a column more, or without it. A new one takes as much against the others as it
    /// does among those a list has by itself.
    #[must_use]
    pub fn turned(mut self, column: Column) -> Self {
        if column.is_fixed() {
            return self;
        }
        let share = if self.has(column) {
            0
        } else if column == Column::Length {
            column.usual()
        } else {
            let total = |share: fn(&Self, Column) -> u16| -> u32 {
                self.shown().map(|one| u32::from(share(&self, one))).sum()
            };
            let (now, usual) = (total(Self::share), total(|_, one| one.usual()));
            let share = u32::from(column.usual()) * now / usual.max(1);
            u16::try_from(share).unwrap_or(u16::MAX).max(1)
        };
        self.set(column, share);
        self
    }

    fn set(&mut self, column: Column, share: u16) {
        if let Some(place) = self.0.get_mut(column as usize) {
            *place = share;
        }
    }

    /// The same with columns as wide as they are drawn, in points. Only how they compare counts, so
    /// they are kept in quarters of one.
    #[must_use]
    pub fn drawn(mut self, widths: &[(Column, f32)]) -> Self {
        for (column, width) in widths {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "clamped to what fits"
            )]
            let share = (width * 4.0).round().clamp(1.0, f32::from(u16::MAX)) as u16;
            if self.has(*column) && *column != Column::Length {
                self.set(*column, share);
            }
        }
        self
    }

    /// Whether any of them is about something the songs do not say.
    pub fn need_table(&self) -> bool {
        self.shown().any(|column| column.sort().needs_table())
    }
}

/// What the library knows about a song beyond the song. Times are milliseconds since 1970.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Known {
    /// When it came out.
    pub year: Option<u16>,
    /// What kind of music it is.
    pub genre: Option<Arc<str>>,
    /// When it came into the library.
    pub added: Option<u64>,
    /// How often it was played.
    pub plays: u32,
    /// When it was heard last. 0 is some time ago.
    pub heard: Option<u64>,
    /// How many stars it was given, 0 for none.
    pub stars: u8,
}

/// The same for every song that anything is known about.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Table(HashMap<TrackId, Known>);

impl Table {
    /// Puts it together.
    pub fn new(known: HashMap<TrackId, Known>) -> Self {
        Self(known)
    }

    /// What is known about a song.
    pub fn of(&self, id: &TrackId) -> Option<&Known> {
        self.0.get(id)
    }
}

/// The time so many milliseconds after 1970 began.
pub fn time_of(millis: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_millis(millis)
}
