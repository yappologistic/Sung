//! The engine behind the interface.
//!
//! One thread owns the queue and everything that changes. Commands and answers from elsewhere are
//! messages in its inbox, so there is one order of events and nothing to lock. What the interface
//! sees is a [`Snapshot`](sung_model::Snapshot), replaced after each batch of messages that
//! changed something.
//!
//! While nothing plays the thread sleeps until a message comes. While something plays it also
//! wakes to make the next song ready and, every five seconds, to save the position.
//!
//! What waits happens elsewhere: songs and pages are asked for in `sung-catalog`'s programs,
//! downloads and lyrics run on threads of their own, sound is `sung-audio`'s. Each is owned by
//! what asked for it and ends when that is dropped.

mod art;
mod bench;
mod blending;
mod cache;
mod cider;
mod colours;
mod cookies;
mod core;
mod covers;
mod engine;
mod errands;
mod facts;
mod fetch;
mod films;
mod follows;
mod jobs;
mod kept;
mod later;
mod levels;
mod listens;
mod local;
mod m3u;
mod needs;
mod notices;
mod own;
mod pages;
mod palette;
mod paths;
mod player;
mod queue;
mod radio;
mod random;
mod reading;
mod renew;
mod reporting;
mod server;
mod shaping;
mod sleep;
mod stages;
mod undo;
mod videos;
mod words;

pub use art::{ArtError, Artwork};
pub use engine::{Engine, Parts, StartError};
pub use paths::Paths;
pub use stages::show_stages;
pub use sung_audio::{Curve, PITCHES, Speakers, Tape};
pub use sung_covers::Places;
pub use sung_process::begin_again;
pub use sung_store::{Place, Sight, Way, proxy};
