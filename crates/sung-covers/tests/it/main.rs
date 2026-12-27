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

/// How many threads the one `ffmpeg` has that this test began.
fn threads() -> usize {
    let own = std::process::id().to_string();
    let found = std::process::Command::new("pgrep")
        .args(["-x", "-P", &own, "ffmpeg"])
        .output()
        .unwrap();
    let program = String::from_utf8(found.stdout).unwrap();
    std::fs::read_dir(format!("/proc/{}/task", program.trim()))
        .unwrap()
        .count()
}

/// One for each thing there is to do: reading, taking apart, decoding, colouring, writing and the
/// first one. More than that is one for each core somewhere.
const PARTS: usize = 8;
