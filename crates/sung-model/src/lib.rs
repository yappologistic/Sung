//! What every part of Sung agrees on: songs, collections, the messages the interface sends to
//! the engine ([`Command`]) and the picture of the world the engine sends back ([`Snapshot`]).
//!
//! No I/O, no clock and no threads live here. Everything is cheap to clone, because strings and
//! lists are shared, and everything is `Send + Sync`, because snapshots cross threads.

mod colours;
mod command;
mod desk;
mod facts;
mod finds;
mod folders;
mod keys;
mod library;
mod link;
mod looks;
mod lyrics;
mod secret;
mod settings;
mod smart;
mod snapshot;
mod sound;
mod sources;
mod stage;
mod table;
mod taste;
mod text;
mod track;
mod voices;

pub use colours::{OwnColours, Shades};
pub use command::{Clearing, Command, Crop, Edit, PageRequest, SearchFilter, SleepAfter, View};
pub use desk::{Desk, DeskChoice, proxy_address};
pub use facts::{
    Answer, Calendar, Date, Day, Details, Fact, Fault, Heard, Need, Question, Sound, Span,
    Statistics, Storage, Tags, Untidy, Version,
};
pub use finds::{
    COUNTRIES, Charts, EVERYWHERE, Explore, Explored, Extra, Find, Finds, Follows, Front, LightUp,
    LineSpace, Listened, Looks, Mood, Ranked, Trend, country,
};
pub use folders::{Folder, FolderEdit};
pub use keys::{ALT, CTRL, Chord, Keys, NoChord, Press, Refusal, Shortcut};
pub use library::{
    Album, Artist, Collection, CollectionId, CollectionKind, Note, Playlist, Session, Shelf, Show,
};
pub use link::Target;
pub use looks::{BANDS, Bands, Colour, Frame, Moving, MovingChoice, Showing, Video};
pub use lyrics::{Beat, LyricLine, Lyrics, LyricsSource, OtherWords};
pub use secret::Secret;
pub use settings::{
    Appearance, Layout, Quality, ServerQuality, Setting, Settings, Sort, SortBy, StartPage,
};
pub use smart::{Rules, Smart, SmartOrder, Unheard};
pub use snapshot::{
    Clock, Device, Library, Loadable, More, Notice, NoticeKind, Offer, Origin, Outlet, Page,
    PageBody, Player, Problem, Queue, QueueItem, Repeat, SearchResults, Sleep, Snapshot, Status,
    TimeLeft,
};
pub use sound::{
    Crossfeed, Edit as SongEdit, Fitted, Loudness, OwnTone, Room, Shape, Shaping, TONES, Tone,
};
pub use sources::{Cider, Files, Link, Listens, MusicFolder, Scan, Server, ServerFolder, Sources};
pub use stage::{Backdrop, MiniShape, Scene, Season, Staged, Staging};
pub use table::{Column, Columns, Known, Table, time_of};
pub use taste::{NotForMe, Unwanted};
pub use text::{fold, has_words, hex};
pub use track::{AlbumRef, Art, ArtistRef, Source, Track, TrackId};
pub use voices::{Piece, Voices, pieces};
