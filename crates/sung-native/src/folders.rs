//! What Windows and macOS know about folders and disks that a library does not say.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "macos")]
pub use self::macos::is_package;
#[cfg(windows)]
pub use self::windows::is_removable;
