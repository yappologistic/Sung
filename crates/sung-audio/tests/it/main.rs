//! `sung-audio` with real decoders and an output that plays into memory.

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::float_cmp,
    reason = "helpers here are only called by tests, where a failure should stop the test, and \
              the numbers are small and exact"
)]

mod about;
mod beginning;
mod device;
mod faults;
mod joins;
mod loudness;
mod overlap;
mod pace;
#[cfg(target_os = "linux")]
mod plugs;
mod realtime;
mod rig;
mod shape;
mod soak;
mod transport;
