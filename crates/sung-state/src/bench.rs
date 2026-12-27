//! Songs being looked at one after the other, each by a process of its own that ends quickly.

use std::collections::VecDeque;
use std::io;
use std::path::{Path, PathBuf};

use sung_model::TrackId;

/// The most songs waiting. Beyond that the oldest is left for its next time.
const WAITING: usize = 8;

/// The one that is looked at, by a `T` that gives up when it is dropped, and those that wait.
#[derive(Debug)]
pub(crate) struct Bench<T> {
    at_work: Option<(TrackId, T)>,
    waiting: VecDeque<(TrackId, PathBuf)>,
}

impl<T> Default for Bench<T> {
    fn default() -> Self {
        Self {
            at_work: None,
            waiting: VecDeque::new(),
        }
    }
}

impl<T> Bench<T> {
    /// Whether a song has its turn or waits for it.
    pub(crate) fn has(&self, id: &TrackId) -> bool {
        let at_work = self.at_work.iter().map(|(other, _)| other);
        let waiting = self.waiting.iter().map(|(other, _)| other);
        at_work.chain(waiting).any(|other| other == id)
    }

    /// Puts a song at the end. `start` is for [`Self::go_on`].
    pub(crate) fn add(
        &mut self,
        id: &TrackId,
        path: PathBuf,
        start: impl FnMut(&TrackId, &Path) -> io::Result<T>,
    ) {
        if self.waiting.len() == WAITING {
            self.waiting.pop_front();
        }
        self.waiting.push_back((id.clone(), path));
        self.go_on(start);
    }

    /// Lets the next one have its turn, after this one if it was that one's.
    pub(crate) fn done(
        &mut self,
        id: &TrackId,
        start: impl FnMut(&TrackId, &Path) -> io::Result<T>,
    ) {
        self.at_work.take_if(|(other, _)| other == id);
        self.go_on(start);
    }

    /// Without a thread for it a song has its turn another time.
    fn go_on(&mut self, mut start: impl FnMut(&TrackId, &Path) -> io::Result<T>) {
        while self.at_work.is_none()
            && let Some((id, path)) = self.waiting.pop_front()
        {
            self.at_work = start(&id, &path).ok().map(|work| (id, work));
        }
    }

    /// Gives up on all of them.
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }
}
