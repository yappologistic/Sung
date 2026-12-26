//! The person's own music server.
//!
//! ```text
//!  pages, edits, words, queue ── Connection ──┬── Subsonic
//!  what is played ── Reports ─────┘           └── Jellyfin
//! ```
//!
//! [`Connection`] knows which server there is and whether it answers. Both kinds of server can do
//! the same things here, but for ratings and a kept queue, which only Subsonic has. Every call
//! blocks until the server has answered, so it belongs on a worker thread.
//!
//! What the servers understand: <https://opensubsonic.netlify.app/docs/> and
//! <https://api.jellyfin.org/>.

mod connection;
mod ids;
mod jellyfin;
mod reports;
mod rows;
mod subsonic;

pub use connection::{
    About, Account, Added, Answer, Change, Connection, KeptQueue, Key, Place, Trouble, address,
};
pub use reports::{Report, Reports};
