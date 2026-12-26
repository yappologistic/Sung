//! Integration tests for `sung-lyrics`. The site is a small server on this computer.

#![expect(
    clippy::unwrap_used,
    reason = "helpers here are only called by tests, where a failure should stop the test"
)]

mod lrc;
mod lrclib;
