//! What the engine can say about the library that is not a list of music to play.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use crate::{Collection, CollectionId, Loadable, OtherWords, Table, Track, TrackId};

/// Something to know. Asked with [`Command::Ask`](crate::Command::Ask), answered in
/// [`Snapshot::facts`](crate::Snapshot::facts), kept up to date until
/// [`Command::Unask`](crate::Command::Unask).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Question {
    /// What was listened to in a time. Answered with [`Fact::Statistics`].
    Statistics(Span),
    /// Every day of the last year. Answered with [`Fact::Calendar`].
    Calendar,
    /// What a playlist was before. Answered with [`Fact::Versions`].
    Versions(CollectionId),
    /// Songs of a playlist that are there twice or whose file is gone. Answered with
    /// [`Fact::Untidy`].
    Untidy(CollectionId),
    /// Everything known about a song. Answered with [`Fact::Details`].
    Details(TrackId),
    /// What the library knows about its songs, for the columns of a list. Answered with
    /// [`Fact::Table`].
    Table,
    /// What is on the disk. Answered with [`Fact::Storage`].
    Storage,
    /// What Sung works with that is not on this computer. Answered with [`Fact::Needs`].
    Needs,
    /// What other words there are for a song. Answered with [`Fact::Words`].
    Words(TrackId),
}

/// An answer to a [`Question`].
#[derive(Clone, Debug, PartialEq)]
pub enum Fact {
    /// To [`Question::Statistics`].
    Statistics(Statistics),
    /// To [`Question::Calendar`].
    Calendar(Calendar),
    /// To [`Question::Versions`], the latest first.
    Versions(Arc<[Version]>),
    /// To [`Question::Untidy`], in the order of the playlist.
    Untidy(Arc<[Untidy]>),
    /// To [`Question::Details`].
    Details(Box<Details>),
    /// To [`Question::Table`].
    Table(Arc<Table>),
    /// To [`Question::Storage`].
    Storage(Storage),
    /// To [`Question::Needs`], the most needed first. Usually empty.
    Needs(Arc<[Need]>),
    /// To [`Question::Words`], the likeliest first.
    Words(Arc<[OtherWords]>),
}

/// An answer or why it is not there yet.
pub type Answer = Arc<Loadable<Fact>>;

/// A day by the clock on the wall.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Date {
    /// The year.
    pub year: i16,
    /// The month, from 1.
    pub month: u8,
    /// The day, from 1.
    pub day: u8,
}

/// A time to count in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Span {
    /// The last 7 days.
    Week,
    /// The last 30 days.
    Month,
    /// The last 365 days.
    Year,
    /// All of it.
    All,
    /// One day.
    Day(Date),
}

/// How much something was heard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heard<T> {
    /// What.
    pub what: T,
    /// For how long.
    pub time: Duration,
    /// How often.
    pub plays: u32,
}

/// What was listened to in a [`Span`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Statistics {
    /// For how long.
    pub time: Duration,
    /// How many plays.
    pub plays: u32,
    /// The ten songs heard longest, the longest first.
    pub songs: Arc<[Heard<Arc<Track>>]>,
    /// The ten albums heard longest.
    pub albums: Arc<[Heard<Collection>]>,
    /// The ten artists heard longest.
    pub artists: Arc<[Heard<Collection>]>,
}

/// A day in the [`Calendar`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Day {
    /// Which.
    pub date: Date,
    /// How long was listened.
    pub time: Duration,
    /// How many plays.
    pub plays: u32,
    /// 0 for a day without music, else 1 to 4: a quarter of the days with music each.
    pub strength: u8,
}

/// The days of the last year.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Calendar {
    /// Without a gap, the oldest first. The first is a Monday, the last is today, so there are
    /// at most 371 and a row of seven is a week.
    pub days: Arc<[Day]>,
    /// Days in a row with music until now. Today without music does not end it.
    pub streak: u32,
    /// The most there ever were.
    pub longest: u32,
}

/// What a playlist was before a change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    /// Names it in [`Edit::RestoreVersion`](crate::Edit::RestoreVersion).
    pub id: u64,
    /// Until when it was like this.
    pub at: SystemTime,
    /// How many songs it had.
    pub songs: usize,
    /// What it was called.
    pub title: Arc<str>,
}

/// Why a row of a playlist may be one too many.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// The same song is further up.
    Twice,
    /// Its file is not there any more.
    Gone,
}

/// A row that [`Edit::RemoveRows`](crate::Edit::RemoveRows) could take out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Untidy {
    /// Its place in the playlist, from 0.
    pub index: usize,
    /// The song.
    pub track: Arc<Track>,
    /// Why.
    pub fault: Fault,
}

/// Everything known about a song. What is `None` is not known and not drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Details {
    /// The song.
    pub track: Arc<Track>,
    /// What its tags or its source say beyond the track.
    pub tags: Tags,
    /// What its sound is.
    pub sound: Sound,
    /// Its file, if it is one of the person's own.
    pub file: Option<Arc<Path>>,
    /// The size of that file, or of the copy that was kept.
    pub size: Option<u64>,
    /// How loud it was measured to be, in LUFS.
    pub loudness: Option<f32>,
    /// What the person adds, in decibels.
    pub trim: f32,
    /// How often it was played.
    pub plays: u32,
    /// What the person rated it on its server, 1 to 5, or 0 for not at all. `None` for a song that
    /// cannot be rated. Changed with [`Edit::Rate`](crate::Edit::Rate).
    pub rating: Option<u8>,
    /// When it was played last.
    pub last_played: Option<SystemTime>,
}

/// What a file's tags or a source's page say about a song beyond the [`Track`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tags {
    /// Whose album it is on.
    pub album_artist: Option<Arc<str>>,
    /// Who wrote it.
    pub composer: Option<Arc<str>>,
    /// What kind of music it is.
    pub genre: Option<Arc<str>>,
    /// When it came out.
    pub year: Option<u16>,
    /// Its place on the disc.
    pub number: Option<u16>,
    /// Which disc.
    pub disc: Option<u16>,
}

/// What the sound of a song is, as the decoder found it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sound {
    /// The codec, as in "FLAC".
    pub codec: Option<Arc<str>>,
    /// Bits per second.
    pub bit_rate: Option<u32>,
    /// Samples per second.
    pub sample_rate: Option<u32>,
    /// Bits per sample, for a codec that has them.
    pub depth: Option<u8>,
    /// Channels.
    pub channels: Option<u8>,
}

/// Something Sung does not bring along and cannot do without.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    /// Decodes every song.
    Ffmpeg,
    /// Runs the two that follow.
    Python,
    /// Finds music in the online catalogue.
    Catalogue,
    /// Finds the sound of a song there.
    Addresses,
}

impl Need {
    /// What to look for to install it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Ffmpeg => "ffmpeg",
            Self::Python => "python",
            Self::Catalogue => "ytmusicapi",
            Self::Addresses => "yt-dlp",
        }
    }
}

/// What is on the disk, in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Storage {
    /// Songs that were played and kept.
    pub songs: u64,
    /// How many of them.
    pub song_count: usize,
    /// Pictures.
    pub pictures: u64,
}
