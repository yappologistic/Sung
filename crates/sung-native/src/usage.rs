//! What a process of this user holds, for tests that see whether that grows. Linux says it in
//! `/proc`, Windows and macOS only to those who call them.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "macos")]
pub use self::macos::{children, files, memory, threads};
#[cfg(windows)]
pub use self::windows::{children, files, memory, stop, threads};
