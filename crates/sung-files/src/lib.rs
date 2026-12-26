//! The person's own music files.
//!
//! [`look()`] goes through folders, compares what is there with what was known, and reads the tags
//! of what is new or changed. It blocks for as long as that takes, says how far it is, and keeps
//! nothing itself: whoever called writes it down. [`Watch`] says when it is worth looking again.
//!
//! Files are only ever read.

mod look;
mod read;
mod walk;
mod watch;

pub use look::{Known, KnownFile, Looked, Step, look, read_all};
pub use read::{Found, read, sound, tags, track_id};
pub use walk::{is_music, plain_name};
pub use watch::Watch;
