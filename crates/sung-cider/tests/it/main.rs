//! Against a stand-in that speaks as Cider does. Nothing here looks for the real one.

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "helpers here are only called by tests, where a failure should stop the test"
)]

mod pages;
mod player;
mod rig;
