//! Noticing that something in a folder changed.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(not(target_os = "linux"))]
mod others;

use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

#[cfg(target_os = "linux")]
pub use linux::Watch;
#[cfg(not(target_os = "linux"))]
pub use others::Watch;

/// About music it is said once nothing has happened for this long: an album is copied file by
/// file.
const QUIET: Duration = Duration::from_millis(1_500);
/// It is said after this long in any case.
const LATEST: Duration = Duration::from_secs(15);
/// The longest tick a system counts in: Linux can be built with this one, others are finer.
const TICK: Duration = Duration::from_millis(10);

/// What happened and was not said yet.
struct News {
    quiet: Duration,
    /// When the first of it happened, and the last.
    times: Option<(Instant, Instant)>,
}

impl News {
    fn new(quiet: Duration) -> Self {
        Self { quiet, times: None }
    }

    /// Something happened just now.
    fn came(&mut self) {
        let now = Instant::now();
        self.times = Some((self.times.map_or(now, |(first, _)| first), now));
    }

    /// How long until it is to be said. `None` if there is nothing.
    fn left(&self) -> Option<Duration> {
        let (first, last) = self.times?;
        let due = (last + self.quiet).min(first + LATEST);
        Some(due.saturating_duration_since(Instant::now()))
    }

    fn told(&mut self) {
        self.times = None;
    }
}

/// Whether a folder changed after `since`, or so shortly before that nobody can tell: the time of
/// a file is that of the last tick of the system, which is up to 10 ms ago.
fn is_newer(folder: &Path, since: SystemTime) -> bool {
    let changed = std::fs::metadata(folder).and_then(|about| about.modified());
    let since = since.checked_sub(TICK).unwrap_or(since);
    changed.is_ok_and(|at| at > since)
}
