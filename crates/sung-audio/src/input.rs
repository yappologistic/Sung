//! Where the data of a song comes from.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use parking_lot::{Condvar, Mutex};

/// Where the data of a song is.
#[derive(Clone, Debug)]
pub enum Input {
    /// A file that is all there.
    File(PathBuf),
    /// A file that is still being written.
    Feed(Feed),
}

/// A file that is being written while it is played. Clones are the same file.
///
/// The writer calls [`Self::grow`] after each write and [`Self::finish`] or [`Self::fail`] at the
/// end. A `Feed` that is dropped by its writer without either would leave a decoder waiting for
/// as long as the song is loaded, so the writer always calls one of them.
#[derive(Clone, Debug)]
pub struct Feed(Arc<Shared>);

#[derive(Debug)]
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Debug)]
struct State {
    path: PathBuf,
    have: u64,
    end: Option<Ending>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ending {
    Whole,
    Cut,
}

/// What a reader finds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum More {
    /// The file can be read up to here.
    UpTo(u64),
    /// Nothing more will come and nothing is missing.
    End,
    /// Nothing more will come, but the file is not whole.
    Cut,
    /// The reader was told to stop.
    Stopped,
}

impl Feed {
    /// A file at `path` with nothing in it yet.
    pub fn new(path: PathBuf) -> Self {
        Self(Arc::new(Shared {
            state: Mutex::new(State {
                path,
                have: 0,
                end: None,
            }),
            changed: Condvar::new(),
        }))
    }

    /// The first `have` bytes can be read now.
    pub fn grow(&self, have: u64) {
        self.0.state.lock().have = have;
        self.0.changed.notify_all();
    }

    /// The file is whole. `keep` may move it and returns where it is from now on; nobody opens it
    /// meanwhile.
    pub fn finish(&self, keep: impl FnOnce() -> PathBuf) {
        let mut state = self.0.state.lock();
        let path = keep();
        if let Ok(about) = std::fs::metadata(&path) {
            state.have = about.len();
        }
        state.path = path;
        state.end = Some(Ending::Whole);
        self.0.changed.notify_all();
    }

    /// No more will come.
    pub fn fail(&self) {
        let mut state = self.0.state.lock();
        state.end.get_or_insert(Ending::Cut);
        self.0.changed.notify_all();
    }

    /// The path of the file if it is whole.
    pub fn whole(&self) -> Option<PathBuf> {
        let state = self.0.state.lock();
        (state.end == Some(Ending::Whole)).then(|| state.path.clone())
    }

    /// Where the file is now.
    pub(crate) fn open(&self) -> std::io::Result<std::fs::File> {
        // Held while opening, so that the file is not renamed between the two.
        let state = self.0.state.lock();
        let path: &Path = &state.path;
        std::fs::File::open(path)
    }

    /// Waits until there is more than `read` bytes, or no more will come, or `stop` is set.
    pub(crate) fn more(&self, read: u64, stop: &AtomicBool) -> More {
        let mut state = self.0.state.lock();
        loop {
            if stop.load(Ordering::Acquire) {
                return More::Stopped;
            }
            if state.have > read {
                return More::UpTo(state.have);
            }
            match state.end {
                Some(Ending::Whole) => return More::End,
                Some(Ending::Cut) => return More::Cut,
                None => self.0.changed.wait(&mut state),
            }
        }
    }

    /// Lets everyone who waits in [`Self::more`] look at their `stop` again.
    pub(crate) fn nudge(&self) {
        // Taking the lock orders this after a reader's look at `stop` and before its wait.
        drop(self.0.state.lock());
        self.0.changed.notify_all();
    }
}
