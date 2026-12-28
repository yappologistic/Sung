//! Where the programs are that Sung starts and does not contain.
//!
//! On Linux they are the system's. Windows and macOS have none of them, so Sung brings them along.

#[cfg(not(target_os = "linux"))]
mod brought;
#[cfg(target_os = "linux")]
mod linux;

use std::path::Path;

#[cfg(not(target_os = "linux"))]
pub(crate) use brought::find;
#[cfg(not(target_os = "linux"))]
pub use brought::python;
#[cfg(target_os = "linux")]
pub(crate) use linux::find;
#[cfg(target_os = "linux")]
pub use linux::python;

use crate::Program;

impl Program {
    /// A Python to be given a script. It does not buffer what it writes, speaks UTF-8 whatever the
    /// system does, and leaves no compiled files behind.
    pub fn python(python: &Path) -> Self {
        let program = Self::new(python).args(["-u", "-B", "-X", "utf8"]);
        #[cfg(not(target_os = "linux"))]
        let program = brought::acquaint(program, python);
        program
    }
}
