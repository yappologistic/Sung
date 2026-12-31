//! What the sign in the tray and its menu say and do, on every system.

use std::sync::Arc;

use parking_lot::RwLock;
use sung_language::{Language, tr};
use sung_model::Command;

use crate::order::{Order, Wish};
use crate::view::View;

/// The longest line in it, in letters.
const LETTERS: usize = 60;

/// A line of the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    /// The song. A press opens the window.
    Song,
    /// Play, or pause.
    Play,
    /// The next song.
    Next,
    /// The song before.
    Previous,
    /// Shows the window.
    Open,
    /// Ends the application.
    Quit,
    /// Nothing but the space between two groups.
    Between,
}

/// The lines in their order.
pub const LINES: [Entry; 8] = [
    Entry::Song,
    Entry::Between,
    Entry::Play,
    Entry::Next,
    Entry::Previous,
    Entry::Between,
    Entry::Open,
    Entry::Quit,
];

/// What the menu goes by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    /// The song, in one line.
    pub song: Option<String>,
    /// Whether it plays.
    pub plays: bool,
    /// Whether there is anything to play.
    pub playable: bool,
    /// The language it says it in.
    pub language: Language,
}

impl Said {
    /// What a line says in the menu of the program with this name, and whether it can be pressed.
    /// `None` for the space between two groups.
    pub fn line(&self, entry: Entry, name: &str) -> Option<(String, bool)> {
        let there = self.song.is_some();
        let words = |words: &str| words.to_owned();
        Some(match entry {
            Entry::Song => {
                let song = self.song.clone();
                (
                    song.unwrap_or_else(|| words(tr!("Nothing is playing"))),
                    there,
                )
            }
            Entry::Play if self.plays => (words(tr!("Pause")), there),
            Entry::Play => (words(tr!("Play")), self.playable),
            Entry::Next => (words(tr!("Next song")), there),
            Entry::Previous => (words(tr!("Previous song")), there),
            Entry::Open => (tr!("Open {name}", name), true),
            Entry::Quit => (words(tr!("Quit")), true),
            Entry::Between => return None,
        })
    }
}

/// What the sign and its menu do.
pub struct Hands {
    pub(crate) view: Arc<RwLock<View>>,
    pub(crate) send: Arc<dyn Fn(Command) + Send + Sync>,
    pub(crate) wish: Arc<dyn Fn(Wish) + Send + Sync>,
}

impl std::fmt::Debug for Hands {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Hands").finish_non_exhaustive()
    }
}

impl Hands {
    pub(crate) fn give(&self, order: Order) {
        order.give(&self.view, &*self.send);
    }

    /// Somebody chose a line.
    pub fn press(&self, entry: Entry) {
        match entry {
            Entry::Song | Entry::Open => self.open(None),
            Entry::Play => self.give(Order::Toggle),
            Entry::Next => self.give(Order::Next),
            Entry::Previous => self.give(Order::Previous),
            Entry::Quit => (self.wish)(Wish::Quit),
            Entry::Between => {}
        }
    }

    /// Somebody chose the sign itself. The token lets the window come to the front, where the
    /// desktop has such a thing.
    pub fn open(&self, token: Option<String>) {
        (self.wish)(Wish::Open(token));
    }

    /// What there is to say now.
    pub fn said(&self) -> Said {
        let view = self.view.read();
        let song = view.snapshot.player.track.as_ref().map(|track| {
            let artist = track.artist_line();
            let line = if artist.is_empty() {
                track.title.to_string()
            } else {
                format!("{} · {artist}", track.title)
            };
            if line.chars().count() > LETTERS {
                line.chars().take(LETTERS - 1).chain(['…']).collect()
            } else {
                line
            }
        });
        Said {
            song,
            plays: view.status() == "Playing",
            playable: view.snapshot.playable,
            language: sung_language::now(),
        }
    }
}
