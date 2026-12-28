//! How much of a screen a window can have.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "macos")]
use self::macos as system;
#[cfg(windows)]
use self::windows as system;

/// The largest content, in points, of a window whose frame is all seen, beside the taskbar or the
/// Dock and below the menu bar. It is that of the screen which `at` is on, in the pixels that a
/// window's place is given in, and that of the first screen if it is on none. `None` if the system
/// does not say.
pub fn room(at: (i32, i32), scale: f64) -> Option<(f32, f32)> {
    system::room(at, scale)
}
