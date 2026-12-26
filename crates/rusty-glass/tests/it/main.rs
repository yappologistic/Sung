//! What the crate promises, checked through its public API.

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "helpers here are only called by tests, where a failure should stop the test"
)]

mod large;
mod material;
mod opening;
mod outline;
mod rig;
mod screens;
mod smooth;
mod soak;
mod start;
