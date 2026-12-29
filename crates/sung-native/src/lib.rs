//! What Sung asks of Windows and macOS that no safe library offers. Everywhere else unsafe code is
//! forbidden. Here each piece is small, says why it is sound, and is safe to use from outside.
//!
//! On Linux there is nothing: the desktop is reached over D-Bus and the kernel through `rustix`.

#[cfg(any(windows, target_os = "macos"))]
pub mod folders;
#[cfg(target_os = "macos")]
pub mod fonts;
#[cfg(any(windows, target_os = "macos"))]
pub mod line;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(windows, target_os = "macos"))]
pub mod media;
#[cfg(windows)]
pub mod pipe;
#[cfg(any(windows, target_os = "macos"))]
pub mod screen;
#[cfg(any(windows, target_os = "macos"))]
pub mod sound;
#[cfg(any(windows, target_os = "macos"))]
pub mod usage;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "macos")]
pub use macos::{alert, power, process, queue, title};
#[cfg(windows)]
pub use windows::{alert, console, environment, identity, job, power, process, room, toast};
