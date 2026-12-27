//! Where the engine leaves the newest state for the bus.

use std::sync::{Arc, Weak};

use parking_lot::{Condvar, Mutex};
use sung_model::{Library, Player, Queue, Snapshot, Sources, Status};

/// The part of a snapshot the desktop is told about. The library is not kept alive for it.
#[derive(Clone, Debug)]
#[expect(clippy::struct_excessive_bools, reason = "each is told by itself")]
pub(crate) struct Shown {
    pub(crate) player: Arc<Player>,
    pub(crate) queue: Arc<Queue>,
    /// How fast songs play, in percent.
    pub(crate) speed: u16,
    /// Whether to say when another song begins.
    pub(crate) notifications: bool,
    /// Whether the song is liked.
    pub(crate) liked: bool,
    /// Whether there is something to play, in the player or in the library.
    pub(crate) playable: bool,
    /// Whether there is to be a sign in the tray.
    pub(crate) tray: bool,
    /// Whether the computer is to stay awake now.
    pub(crate) awake: bool,
    /// Whether somebody wants to know when the computer runs on its battery.
    pub(crate) saves: bool,
    /// Where `liked` was looked up. They are only compared, and do not keep what they stand for.
    likes: (Weak<Library>, Weak<Sources>),
}

impl Shown {
    fn new(now: &Snapshot, last: Option<&Self>) -> Self {
        let likes = (Arc::downgrade(&now.library), Arc::downgrade(&now.sources));
        let id = |player: &Player| player.track.as_ref().map(|track| track.id.clone());
        let song = id(&now.player);
        // The list of likes may be long, and most of what changes is about something else.
        let known = last.filter(|last| {
            Weak::ptr_eq(&last.likes.0, &likes.0)
                && Weak::ptr_eq(&last.likes.1, &likes.1)
                && id(&last.player) == song
        });
        let liked = match known {
            Some(last) => last.liked,
            None => song.is_some_and(|song| now.likes(&song)),
        };
        Self {
            player: Arc::clone(&now.player),
            queue: Arc::clone(&now.queue),
            speed: Self::speed_of(now),
            notifications: now.settings.notifications,
            liked,
            playable: now.player.track.is_some() || now.library.has_music(),
            tray: now.settings.desk.background,
            awake: now.settings.desk.awake
                && matches!(now.player.status, Status::Playing | Status::Loading),
            saves: now.settings.desk.save_power,
            likes,
        }
    }

    /// Whether the desktop would be told the same.
    fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.player, &other.player)
            && Arc::ptr_eq(&self.queue, &other.queue)
            && (self.speed, self.notifications, self.liked, self.tray)
                == (other.speed, other.notifications, other.liked, other.tray)
            && (self.awake, self.saves, self.playable) == (other.awake, other.saves, other.playable)
    }

    /// The chosen speed, unless another program plays the song: that one knows nothing of it.
    fn speed_of(now: &Snapshot) -> u16 {
        let sounds_here = now
            .player
            .track
            .as_ref()
            .is_none_or(|track| track.sounds_here());
        if sounds_here { now.settings.speed } else { 100 }
    }
}

impl Default for Shown {
    fn default() -> Self {
        Self {
            player: Arc::default(),
            queue: Arc::default(),
            speed: 100,
            notifications: false,
            liked: false,
            playable: false,
            tray: false,
            awake: false,
            saves: false,
            likes: Default::default(),
        }
    }
}

/// Holds the newest state until it is told to the desktop. It never holds two: what was not
/// told in time is replaced. Clones are the same board, so the engine can write on one from
/// before there is a bus, and does not depend on a window that asks.
#[derive(Clone, Debug, Default)]
pub struct Board(Arc<Shared>);

#[derive(Debug, Default)]
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Debug, Default)]
struct State {
    waiting: Option<Shown>,
    /// What was written last, to see that a change was about something else.
    last: Option<Shown>,
    closed: bool,
}

impl Board {
    /// Writes down the newest state. Never waits for the bus, and does nothing if nothing changed
    /// that the desktop is told about.
    pub fn put(&self, now: &Snapshot) {
        self.write(now, true);
    }

    /// Writes down a state from the start, unless there was a newer one already.
    pub fn begin(&self, now: &Snapshot) {
        self.write(now, false);
    }

    fn write(&self, now: &Snapshot, newer: bool) {
        let mut state = self.0.state.lock();
        if state.closed || (!newer && state.last.is_some()) {
            return;
        }
        let shown = Shown::new(now, state.last.as_ref());
        let known = state.last.as_ref().is_some_and(|last| last.is_same(&shown));
        state.last = Some(shown.clone());
        if known {
            return;
        }
        state.waiting = Some(shown);
        drop(state);
        self.0.changed.notify_one();
    }

    /// Waits for a state that was not taken yet. `None` once the board is closed.
    pub(crate) fn take(&self) -> Option<Shown> {
        let mut state = self.0.state.lock();
        loop {
            if state.closed {
                return None;
            }
            if let Some(shown) = state.waiting.take() {
                return Some(shown);
            }
            self.0.changed.wait(&mut state);
        }
    }

    /// Lets go of what it holds and ends the wait.
    pub(crate) fn close(&self) {
        *self.0.state.lock() = State {
            closed: true,
            ..State::default()
        };
        self.0.changed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The desktop is connected beside the engine, which may have gone on by then.
    #[test]
    fn a_state_from_the_start_does_not_replace_a_newer_one() {
        let (old, new) = (Snapshot::default(), Snapshot::default());
        let is =
            |board: &Board, now: &Snapshot| Arc::ptr_eq(&board.take().unwrap().player, &now.player);
        let board = Board::default();
        board.begin(&old);
        assert!(is(&board, &old));
        let board = Board::default();
        board.put(&new);
        board.begin(&old);
        assert!(is(&board, &new));
    }
}
