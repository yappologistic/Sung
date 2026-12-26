//! Films made and read by the real `ffmpeg`, and a shop played by a stand-in that answers in the
//! form of the real one.

#![expect(
    clippy::unwrap_used,
    clippy::disallowed_methods,
    clippy::indexing_slicing,
    reason = "helpers here are only called by tests, where a failure should stop the test"
)]

mod film;
mod live;
mod shop;
