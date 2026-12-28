//! This program's own environment.

use std::ffi::{OsStr, OsString};

/// Adds variables, for this program and those it starts. Unlike on other systems this is sound at
/// any time.
pub fn add(added: impl IntoIterator<Item = (impl AsRef<OsStr>, OsString)>) {
    for (name, value) in added {
        #[expect(unsafe_code, reason = "sound on Windows, as its documentation says")]
        // SAFETY: <https://doc.rust-lang.org/std/env/fn.set_var.html> allows it on Windows, with
        // other threads as well.
        unsafe {
            std::env::set_var(name, value);
        }
    }
}
