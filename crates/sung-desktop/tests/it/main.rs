//! Integration tests for `sung-desktop`, against a real message bus that only the test uses.

#![expect(
    clippy::unwrap_used,
    reason = "helpers here are only called by tests, where a failure should stop the test"
)]

mod mpris;
mod power;
mod remote;
mod tray;
