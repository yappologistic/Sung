//! Windows and macOS.

mod controls;
mod notices;
mod presence;
mod remote;
#[cfg(target_os = "macos")]
mod toast;

use std::io;

pub use presence::{Presence, Sign};
#[cfg(target_os = "macos")]
pub use remote::show;
pub use remote::{follow, pass_on, quit, status};

use crate::identity::Identity;

/// Why the desktop cannot be reached.
pub type Error = io::Error;

/// The name a player is reached by: the one given, or that of the program.
fn name(identity: Identity, address: Option<&str>) -> &str {
    address.unwrap_or(identity.desktop_entry)
}

/// Says in a window of the system what somebody has to know, where there is none of the player.
pub fn tell(_: Identity, _: Option<&str>, title: &str, body: &str) {
    sung_native::alert::say(title, body);
}
