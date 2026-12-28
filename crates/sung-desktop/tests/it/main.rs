//! Integration tests for `sung-desktop`: on Linux against a real message bus that only the test
//! uses, and elsewhere against what the system has.

#![expect(
    clippy::unwrap_used,
    reason = "helpers here are only called by tests, where a failure should stop the test"
)]

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "linux")]
mod mpris;
#[cfg(not(target_os = "linux"))]
mod others;
mod player;
#[cfg(target_os = "linux")]
mod power;
mod remote;
#[cfg(target_os = "linux")]
mod tray;
#[cfg(windows)]
mod windows;

/// Where a player and those who call it find each other.
#[cfg(target_os = "linux")]
use mpris::Bus as Place;
#[cfg(not(target_os = "linux"))]
use others::Place;
