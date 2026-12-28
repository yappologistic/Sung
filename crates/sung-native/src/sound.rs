//! The outputs of the computer, news about them, and sound on its way to one. The same on Windows
//! and macOS, whose own words stay below.
//!
//! - [`outputs()`] lists them.
//! - [`News`] says when to look again.
//! - [`Stream`] plays through one, in stereo.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

use std::sync::Arc;

#[cfg(target_os = "macos")]
pub use self::macos::{News, Stream, outputs};
#[cfg(windows)]
pub use self::windows::{News, Stream, outputs};

/// Something sound can go to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    /// Stays the same for as long as the system knows it, across restarts too.
    pub id: Arc<str>,
    /// What the system calls it.
    pub name: Arc<str>,
    /// It ends at somebody's ears, and it says so.
    pub is_ears: bool,
    /// The system chose it.
    pub is_chosen: bool,
}

/// Samples in a frame: left, right.
const CHANNELS: u16 = 2;
/// How many frames are asked for at a time: 43 ms at 48 kHz.
const FRAMES: u32 = 2048;
