//! `sung-net` against a real server on this machine.

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "helpers here are only called by tests, where a failure should stop the test"
)]

mod client;
mod lying;
mod server;
// It reads what the process holds from `/proc`.
#[cfg(target_os = "linux")]
mod soak;
