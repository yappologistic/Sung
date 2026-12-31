//! How often Discord is told something: no more than a few times in a window of time, since it
//! drops what comes faster than that.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// The times of the last updates that were sent, and no more than the limit. Bounded.
#[derive(Debug)]
pub(crate) struct Pace {
    limit: usize,
    window: Duration,
    sent: VecDeque<Instant>,
}

impl Pace {
    /// At most `limit` updates in any `window`.
    pub(crate) fn new(window: Duration, limit: usize) -> Self {
        Self {
            limit: limit.max(1),
            window,
            sent: VecDeque::with_capacity(limit.max(1)),
        }
    }

    /// Forgets what is older than the window.
    fn prune(&mut self, at: Instant) {
        while let Some(first) = self.sent.front() {
            if at.saturating_duration_since(*first) >= self.window {
                self.sent.pop_front();
            } else {
                break;
            }
        }
    }

    /// How long to wait before another update may be sent, or `None` when one may be sent now.
    pub(crate) fn wait(&mut self, at: Instant) -> Option<Duration> {
        self.prune(at);
        if self.sent.len() < self.limit {
            return None;
        }
        let first = *self.sent.front()?;
        Some((first + self.window).saturating_duration_since(at))
    }

    /// Writes down that an update was sent at `at`. Only after it was said that one may be.
    pub(crate) fn sent(&mut self, at: Instant) {
        self.prune(at);
        if self.sent.len() >= self.limit {
            let _ = self.sent.pop_front();
        }
        self.sent.push_back(at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_more_than_the_limit_is_sent_in_a_window() {
        let start = Instant::now();
        let mut pace = Pace::new(Duration::from_secs(20), 4);
        for second in [0, 1, 2, 3] {
            let at = start + Duration::from_secs(second);
            assert_eq!(pace.wait(at), None, "{second}");
            pace.sent(at);
        }
        let at = start + Duration::from_secs(4);
        assert_eq!(pace.wait(at), Some(Duration::from_secs(16)));
        // A moment before, still not.
        assert_eq!(
            pace.wait(start + Duration::from_secs(19)),
            Some(Duration::from_secs(1))
        );
        // At twenty seconds the first has left the window.
        assert_eq!(pace.wait(start + Duration::from_secs(20)), None);
        pace.sent(start + Duration::from_secs(20));
        // What was sent at one second is still inside it.
        assert_eq!(pace.wait(start + Duration::from_secs(21)), None);
    }

    #[test]
    fn an_update_that_was_never_sent_does_not_count() {
        let start = Instant::now();
        let mut pace = Pace::new(Duration::from_secs(20), 2);
        pace.sent(start);
        assert_eq!(pace.wait(start + Duration::from_secs(1)), None);
        assert_eq!(pace.wait(start + Duration::from_secs(21)), None);
    }
}
