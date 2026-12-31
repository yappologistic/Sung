//! Snapshots of a library that does not exist, for scenes and tests.
//!
//! Every song, artist and cover here is made up, and the covers are drawn by code, so nothing
//! has to be fetched and a picture of a screen can be shown to anyone. The same call always
//! gives the same data.
//!
//! Pure functions over [`sung_model`], without I/O or threads. The exceptions are
//! [`assert_no_leak`], which soak tests use to see whether this process keeps growing, what
//! belongs to it, and [`film()`], which has `ffmpeg` make one.

pub mod covers;
mod dice;
mod facts;
mod film;
mod finds;
mod moving;
mod songs;
mod usage;
mod world;

pub use dice::Dice;
pub use film::{Film, film, number_in_film};
pub use moving::{bands, frame, showing};
pub use songs::{album, artist, collection, playlist, track, tracks};
pub use usage::{
    Usage, alone, assert_no_leak, children, family, kill, runs, stop, strays, threads,
};
pub use world::{State, lyrics, player, snapshot};
