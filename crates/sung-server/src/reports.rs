//! Tells the server what is played, in order and on a thread of its own.

use std::collections::VecDeque;
use std::io;
use std::sync::Arc;
use std::thread::{Builder, JoinHandle};
use std::time::{Duration, SystemTime};

use parking_lot::{Condvar, Mutex};
use sung_model::Track;
use sung_net::Cancel;

use crate::Connection;

/// The most that waits. When a server is this slow the oldest is not told any more.
const WAITING: usize = 32;
/// How long the end of the program waits for what is not told yet.
const GOODBYE: Duration = Duration::from_millis(300);
/// It asks and waits.
const STACK: usize = 512 * 1024;

/// Something that happened to a song.
#[derive(Clone, Debug, PartialEq)]
pub enum Report {
    /// It began to sound.
    Started(Arc<Track>),
    /// Enough of it was heard to count. When it began.
    Heard(Arc<Track>, SystemTime),
    /// It is here now. Said now and then, and when it is stopped or goes on.
    At {
        /// The song.
        track: Arc<Track>,
        /// How far it is.
        at: Duration,
        /// Whether it stands still.
        paused: bool,
    },
    /// Another one is played, or none.
    Stopped {
        /// The song.
        track: Arc<Track>,
        /// How far it was.
        at: Duration,
    },
}

impl Report {
    /// The song it is about.
    pub fn track(&self) -> &Arc<Track> {
        match self {
            Self::Started(track)
            | Self::Heard(track, _)
            | Self::At { track, .. }
            | Self::Stopped { track, .. } => track,
        }
    }
}

/// Tells reports in order. What cannot be told is forgotten: a server that is away has nothing to
/// play either. Dropping it waits a moment for the rest.
#[derive(Debug)]
pub struct Reports {
    shared: Arc<Shared>,
    cancel: Cancel,
    thread: Option<JoinHandle<()>>,
}

#[derive(Debug, Default)]
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Debug, Default)]
struct State {
    waiting: VecDeque<Report>,
    /// One is being told.
    is_busy: bool,
    is_over: bool,
}

impl Reports {
    /// Reports to whichever server `connection` is for at the time.
    pub fn new(connection: Connection) -> io::Result<Self> {
        let (shared, cancel) = (Arc::<Shared>::default(), Cancel::new());
        let (theirs, ends) = (Arc::clone(&shared), cancel.clone());
        let thread = Builder::new()
            .name("reports".into())
            .stack_size(STACK)
            .spawn(move || {
                while let Some(report) = theirs.next() {
                    // Whoever connects says what is wrong with the server.
                    let _ = connection.report(&report, &ends);
                }
            })?;
        Ok(Self {
            shared,
            cancel,
            thread: Some(thread),
        })
    }

    /// Tells this after what waits. Of places in a song only the last is worth telling.
    pub fn tell(&self, report: Report) {
        let mut state = self.shared.state.lock();
        if matches!(report, Report::At { .. }) {
            state
                .waiting
                .pop_back_if(|last| matches!(last, Report::At { .. }));
        }
        if state.waiting.len() == WAITING {
            state.waiting.pop_front();
        }
        state.waiting.push_back(report);
        self.shared.changed.notify_all();
    }
}

impl Shared {
    fn next(&self) -> Option<Report> {
        let mut state = self.state.lock();
        state.is_busy = false;
        self.changed.notify_all();
        loop {
            if let Some(report) = state.waiting.pop_front() {
                state.is_busy = true;
                return Some(report);
            }
            if state.is_over {
                return None;
            }
            self.changed.wait(&mut state);
        }
    }
}

impl Drop for Reports {
    fn drop(&mut self) {
        let mut state = self.shared.state.lock();
        state.is_over = true;
        self.shared.changed.notify_all();
        let is_waiting = |state: &mut State| state.is_busy || !state.waiting.is_empty();
        let late = self
            .shared
            .changed
            .wait_while_for(&mut state, is_waiting, GOODBYE);
        if late.timed_out() {
            state.waiting.clear();
        }
        drop(state);
        self.cancel.cancel();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
