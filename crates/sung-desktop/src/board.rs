//! Where the engine leaves the newest state for the bus.

use std::sync::Arc;

use parking_lot::{Condvar, Mutex};
use sung_model::{Player, Queue, Snapshot};

/// The part of a snapshot the desktop is told about. The library is not kept alive for it.
#[derive(Clone, Debug)]
pub(crate) struct Shown {
    pub(crate) player: Arc<Player>,
    pub(crate) queue: Arc<Queue>,
    /// How fast songs play, in percent.
    pub(crate) speed: u16,
    /// Whether to say when another song begins.
    pub(crate) notifications: bool,
}

impl Shown {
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
        let speed = Shown::speed_of(now);
        let mut state = self.0.state.lock();
        let known = state.last.as_ref().is_some_and(|last| {
            !newer
                || Arc::ptr_eq(&last.player, &now.player)
                    && Arc::ptr_eq(&last.queue, &now.queue)
                    && last.speed == speed
                    && last.notifications == now.settings.notifications
        });
        if known || state.closed {
            return;
        }
        let shown = Shown {
            player: Arc::clone(&now.player),
            queue: Arc::clone(&now.queue),
            speed,
            notifications: now.settings.notifications,
        };
        state.last = Some(shown.clone());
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
