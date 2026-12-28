//! The engine from command to sound: a real helper program with an invented catalogue, a real
//! HTTP server on this computer, real decoders, and an output that a thread of the test pulls
//! instead of a device.

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::disallowed_methods,
    clippy::indexing_slicing,
    reason = "helpers here are only called by tests, where a failure should stop the test"
)]

mod ahead;
mod anything;
mod cider;
mod empty;
mod exploring;
mod files;
mod follows;
mod found;
mod keeping;
mod library;
mod listens;
mod lists;
mod live;
mod local;
mod looks;
mod loudness;
mod manner;
mod music;
#[cfg(target_os = "linux")]
mod older;
mod pages;
mod parts;
mod playing;
mod queueing;
mod quitting;
mod renewing;
mod rig;
mod server;
mod soak;
mod sound;
mod trouble;
mod videos;
mod words;
