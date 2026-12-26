//! A line on standard error for every step between asking for a song and hearing it, for finding
//! out where the time goes. Off unless [`show_stages`] was called, and then it costs nothing.

use std::io::Write as _;
use std::sync::OnceLock;
use std::time::Instant;

/// Since when the steps are shown.
static SINCE: OnceLock<Instant> = OnceLock::new();

/// Shows the steps from now on, with the milliseconds since this moment. No titles and no
/// addresses are among them.
pub fn show_stages() {
    SINCE.get_or_init(Instant::now);
}

/// Shows a step.
pub(crate) fn stage(what: impl FnOnce() -> String) {
    if let Some(since) = SINCE.get() {
        // Nothing is left to do if even this cannot be written.
        let _ = writeln!(
            std::io::stderr(),
            "{:>7} ms  {}",
            since.elapsed().as_millis(),
            what()
        );
    }
}
