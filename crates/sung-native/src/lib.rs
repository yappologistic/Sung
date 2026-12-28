//! What Sung asks of Windows and macOS that no safe library offers. Everywhere else unsafe code is
//! forbidden. Here each piece is small, says why it is sound, and is safe to use from outside.
//!
//! On Linux there is nothing: the desktop is reached over D-Bus and the kernel through `rustix`.

#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub use windows::{console, environment, job};
