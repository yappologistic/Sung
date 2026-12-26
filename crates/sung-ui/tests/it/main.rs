//! The pieces by themselves, pressed and typed at without a window.

#![expect(
    clippy::panic,
    reason = "helpers here are only called by tests, where a failure should stop the test"
)]

mod coming;
mod controls;
mod covers;
mod rig;
mod slider;
mod words;
