//! Windows and macOS.

use std::io::{self, Write};
use std::path::PathBuf;

use sung_model::{Art, Command};

use crate::board::Board;
use crate::identity::Identity;
use crate::order::{CLOSED, Order, Wish};

/// Why the desktop cannot be reached.
pub type Error = io::Error;

/// Sung in the player controls of the system. Dropping it leaves them.
#[derive(Debug)]
pub struct Presence;

impl Presence {
    /// Joins the player controls.
    pub fn start(
        _identity: Identity,
        _address: Option<&str>,
        _board: Board,
        _send: impl Fn(Command) + Send + Sync + 'static,
        _wish: impl Fn(Wish) + Send + Sync + 'static,
        _art: impl Fn(&Art) -> Option<PathBuf> + Send + 'static,
    ) -> Result<Self, Error> {
        Ok(Self)
    }
}

/// Has the player that runs do something. Returns whether there was one that answered.
pub fn pass_on(_: Identity, _: Option<&str>, _: &Order) -> bool {
    false
}

/// One line of JSON about what plays there.
pub fn status(_: Identity, _: Option<&str>) -> String {
    CLOSED.to_owned()
}

/// Writes such a line at every change until nobody reads it any more.
pub fn follow(_: Identity, _: Option<&str>, out: &mut impl Write) -> io::Result<()> {
    writeln!(out, "{CLOSED}")
}

/// Says something in a notification.
pub fn tell(_: Identity, _: Option<&str>, _: &str, _: &str) {}
