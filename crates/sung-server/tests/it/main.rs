//! Both kinds of server, played by a stand-in that speaks what they speak and is as strict.

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::disallowed_methods,
    clippy::indexing_slicing,
    reason = "helpers here are only called by tests, where a failure should stop the test"
)]

mod changing;
mod entering;
mod odd;
mod pages;
mod playing;
mod rig;
