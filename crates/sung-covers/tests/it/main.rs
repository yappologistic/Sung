//! Films made and read by the real `ffmpeg`, and a shop played by a stand-in that answers in the
//! form of the real one.

#![expect(
    clippy::unwrap_used,
    clippy::disallowed_methods,
    clippy::indexing_slicing,
    reason = "helpers here are only called by tests, where a failure should stop the test"
)]

mod cinema;
mod film;
mod live;
mod shop;

/// The numbers of every `ffmpeg` that this test has running.
fn programs() -> Vec<u32> {
    sung_testkit::children(std::process::id(), "ffmpeg").unwrap()
}

/// How many threads the one it has running has.
fn threads() -> usize {
    sung_testkit::Usage::of(programs()[0]).unwrap().threads
}

/// One for each thing there is to do: reading, taking apart, decoding, colouring, writing and the
/// first one. More than that is one for each core somewhere.
const PARTS: usize = 8;
