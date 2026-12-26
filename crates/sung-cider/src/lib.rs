//! Apple Music through Cider, a program that plays it and answers other programs on this
//! computer.
//!
//! ```text
//!  Remote ── its thread ── Driver ──┐
//!                                   ├── Connection ── Cider
//!  a page, on a thread of its own ──┘
//! ```
//!
//! Cider makes the sound. [`Remote`] tells it what to play and reads where it is once a second,
//! because Cider does not say so by itself. What the readings mean is decided by a state machine
//! that knows neither the network nor the clock. [`Connection`] asks Apple's catalogue and the
//! person's library, which Cider passes on.
//!
//! The interface that Cider has for this: <https://cider.sh/docs/client/rpc>. What it passes on:
//! <https://developer.apple.com/documentation/applemusicapi>.

mod connection;
mod driver;
mod pages;
mod remote;
mod rows;

pub use connection::{Account, Connection, Trouble, address};
pub use driver::{Event, Song};
pub use pages::{Answer, page};
pub use remote::Remote;
