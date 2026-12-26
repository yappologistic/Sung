//! Running a program for what it says, from its start to its end.

use std::fmt;
use std::io::Read as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Duration;

use parking_lot::Mutex;

use crate::{Error, Killer, Program, STACK};

/// How long it may take to end once its output has.
const GOODBYE: Duration = Duration::from_secs(2);

/// Ends the programs of one piece of work from another thread. Clones are the same, and several
/// threads may run programs for one.
#[derive(Clone, Default)]
pub struct Stop(Arc<Inner>);

#[derive(Default)]
struct Inner {
    asked: AtomicBool,
    running: Mutex<Running>,
}

/// The programs under way, each under a number of its own.
#[derive(Default)]
struct Running {
    last: u64,
    programs: Vec<(u64, Killer)>,
}

impl fmt::Debug for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Stop").finish_non_exhaustive()
    }
}

impl Stop {
    /// One that nobody has asked yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Ends the programs that run, and every one that is started for this later.
    pub fn stop(&self) {
        self.0.asked.store(true, Ordering::Release);
        for (_, killer) in &self.0.running.lock().programs {
            killer.kill();
        }
    }

    /// Whether [`Self::stop`] was called.
    pub fn is_stopped(&self) -> bool {
        self.0.asked.load(Ordering::Acquire)
    }

    /// A guard that stops when it is dropped.
    pub fn on_drop(&self) -> StopOnDrop {
        StopOnDrop(self.clone())
    }
}

/// Calls [`Stop::stop`] when dropped.
#[derive(Debug)]
#[must_use = "dropping this at once stops the work"]
pub struct StopOnDrop(Stop);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.stop();
    }
}

/// What came of a program.
#[derive(Clone, Debug)]
pub struct Finished {
    /// Whether it ended by itself, without an error, and said no more than it was allowed to.
    pub well: bool,
    /// What it wrote to its output.
    pub output: Vec<u8>,
    /// The last thing it said on its error stream.
    pub words: String,
}

/// Ends a program after some time, unless what comes back is dropped before.
fn watch(killer: Killer, time: Duration, name: String) -> Result<Sender<()>, Error> {
    let (over, ended) = channel();
    std::thread::Builder::new()
        .name("limit".into())
        .stack_size(STACK)
        .spawn(move || {
            if ended.recv_timeout(time) == Err(RecvTimeoutError::Timeout) {
                killer.kill();
            }
        })
        .map_err(|error| Error::Refused { name, error })?;
    Ok(over)
}

impl Program {
    /// Runs it to its end. One that writes more than `most` bytes, or takes longer than
    /// [`Self::at_most`], is ended. Blocks, so call it from a worker thread; `stop` ends it from
    /// another.
    pub fn finish(self, most: usize, stop: &Stop) -> Result<Finished, Error> {
        let (time, name) = (self.most, self.name.clone());
        let mut running = self.spawn()?;
        // Dropped at the end of this function, which ends the watch.
        let _over = time
            .map(|time| watch(running.killer(), time, name))
            .transpose()?;
        let number = {
            let mut now = stop.0.running.lock();
            now.last += 1;
            let number = now.last;
            now.programs.push((number, running.killer()));
            number
        };
        // Whoever asked before the line above found nothing to end.
        if stop.is_stopped() {
            running.killer().kill();
        }
        let mut output = Vec::new();
        if let Some(from) = running.take_output() {
            let limit = (most as u64).saturating_add(1);
            // An error in the middle shows in how it ended.
            let _ = from.take(limit).read_to_end(&mut output);
        }
        let is_whole = output.len() <= most;
        if !is_whole {
            running.killer().kill();
        }
        let well = running.wait(GOODBYE) == Some(true) && is_whole && !stop.is_stopped();
        let mut now = stop.0.running.lock();
        now.programs.retain(|(other, _)| *other != number);
        drop(now);
        Ok(Finished {
            well,
            output,
            words: running.last_words(),
        })
    }
}
