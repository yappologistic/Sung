//! What every part of Sung agrees on: songs, collections, the messages the interface sends to
//! the engine ([`Command`]) and the picture of the world the engine sends back ([`Snapshot`]).
//!
//! No I/O, no clock and no threads live here. Everything is cheap to clone, because strings and
//! lists are shared, and everything is `Send + Sync`, because snapshots cross threads.

mod command;
mod facts;
mod library;
mod link;
mod looks;
mod lyrics;
mod secret;
mod settings;
mod smart;
mod snapshot;
mod sources;
mod text;
mod track;

pub use command::{Clearing, Command, Crop, Edit, PageRequest, SearchFilter, SleepAfter, View};
pub use facts::{
    Answer, Calendar, Date, Day, Details, Fact, Fault, Heard, Need, Question, Sound, Span,
    Statistics, Storage, Tags, Untidy, Version,
};
pub use library::{
    Album, Artist, Collection, CollectionId, CollectionKind, Playlist, Session, Shelf,
};
pub use link::Target;
pub use looks::{BANDS, Bands, Colour, Frame, Moving, MovingChoice};
pub use lyrics::{LyricLine, Lyrics, LyricsSource};
pub use secret::Secret;
pub use settings::{
    Appearance, Layout, Quality, ServerQuality, Setting, Settings, Sort, SortBy, StartPage,
};
pub use smart::{Rules, Smart, Unheard};
pub use snapshot::{
    Clock, Device, Library, Loadable, More, Notice, NoticeKind, Offer, Origin, Page, PageBody,
    Player, Problem, Queue, QueueItem, Repeat, SearchResults, Sleep, Snapshot, Status, TimeLeft,
};
pub use sources::{Cider, Files, Link, Listens, MusicFolder, Scan, Server, ServerFolder, Sources};
pub use text::{fold, has_words};
pub use track::{AlbumRef, Art, ArtistRef, Source, Track, TrackId};
