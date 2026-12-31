//! Lyrics: [`parse`] reads the text of an LRC file or plain words, [`Lrclib`] asks lrclib.net,
//! [`finer()`] has the words of a song take the times out of others of it, and [`latin()`] writes a
//! line of another script in Latin letters.

mod finer;
mod latin;
mod lrc;
mod lrclib;
mod lyricsfile;

pub use finer::finer;
pub use latin::latin;
pub use lrc::{parse, shift};
pub use lrclib::Lrclib;
