//! Lyrics: [`parse`] reads the text of an LRC file or plain words, [`Lrclib`] asks lrclib.net, and
//! [`latin()`] writes a line of another script in Latin letters.

mod latin;
mod lrc;
mod lrclib;

pub use latin::latin;
pub use lrc::{parse, shift};
pub use lrclib::Lrclib;
