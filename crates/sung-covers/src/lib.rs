//! Covers beyond the picture that a song's source has for it.
//!
//! - [`Film`] is a file that moves: a GIF, an animated `WebP`, an MP4 or a `WebM`. A [`Projector`]
//!   shows one, picture by picture, while somebody looks at its [`Screen`].
//! - [`Reel`] is where the pictures of a song's video are. A [`Cinema`] shows them in step with the
//!   song, whose sound comes from elsewhere, to whoever looks at its [`Canvas`].
//! - [`Shop`] asks the open pages of Apple Music which album a song is from, and whether that has a
//!   cover that moves. No account is needed.
//!
//! `ffmpeg` reads the films, in a process of its own, because a file from anywhere is not to be
//! trusted and it is there for the music anyway.

mod cinema;
mod film;
mod names;
mod projector;
mod reel;
mod shop;
mod stream;

pub use cinema::{Canvas, Cinema, Look};
pub use film::{Film, Unusable, beside};
pub use projector::{Picture, Projector, Screen};
pub use reel::Reel;
pub use shop::{Album, Places, Shop, Song};
