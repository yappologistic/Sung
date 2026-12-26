//! Lyrics: [`parse`] reads the text of an LRC file or plain words, [`Lrclib`] asks lrclib.net.

mod lrc;
mod lrclib;

pub use lrc::{parse, shift};
pub use lrclib::Lrclib;
