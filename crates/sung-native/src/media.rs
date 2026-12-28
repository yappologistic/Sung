//! What the player controls of a system are told and what they ask for, in words that Windows and
//! macOS have both.

use std::path::PathBuf;
use std::time::Duration;

#[cfg(target_os = "macos")]
pub use crate::macos::media::Controls;
#[cfg(windows)]
pub use crate::windows::media::Controls;

/// A song.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Song {
    /// Its name.
    pub title: String,
    /// Whose it is. Empty if nobody knows.
    pub artist: String,
    /// What it is on. Empty if nobody knows.
    pub album: String,
    /// The file of its cover.
    pub cover: Option<PathBuf>,
}

/// What the player does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// It plays.
    Playing,
    /// It has a song and waits.
    Paused,
    /// There is nothing to go on with.
    Stopped,
}

/// The player at one moment. The system works out by itself how the song goes on.
#[derive(Clone, Debug)]
pub struct Now {
    /// The song it has.
    pub song: Option<Song>,
    /// What it does.
    pub state: State,
    /// Where the song is.
    pub at: Duration,
    /// How long the song is. Without a length there is no going to a place in it.
    pub length: Option<Duration>,
    /// Seconds of the song in a second while it plays.
    pub rate: f64,
    /// Whether there is anything to play, with or without a song.
    pub can_play: bool,
    /// Whether the order is a random one.
    pub shuffle: bool,
    /// What happens at the end.
    pub repeat: Repeat,
}

/// What happens at the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repeat {
    /// Nothing.
    Off,
    /// All begins again.
    All,
    /// The song begins again.
    One,
}

/// What somebody asks for with a media key or in the controls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Asked {
    /// Go on.
    Play,
    /// Wait.
    Pause,
    /// One or the other.
    Toggle,
    /// The next song.
    Next,
    /// The song before.
    Previous,
    /// Go there in the song.
    Seek(Duration),
    /// A random order, or no longer.
    Shuffle(bool),
    /// Another thing at the end.
    Repeat(Repeat),
    /// Another speed.
    Rate(f64),
}
