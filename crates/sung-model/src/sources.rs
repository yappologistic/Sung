//! The places music comes from that a person has to connect first.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use crate::{Collection, Problem, Source, Track, TrackId};

/// How a connection is doing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Link {
    /// Never set up, or taken away.
    #[default]
    Off,
    /// Asking it.
    Connecting,
    /// It works.
    Ready,
    /// Nobody answers there: the program is closed, or its interface for others is turned off.
    /// Asked again by itself while the window is used.
    Absent,
    /// It answered and wants a token, or another one than it was given.
    Refused,
    /// Anything else.
    Failed(Problem),
}

/// Cider, the program that plays Apple Music for Sung.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cider {
    /// How the connection is doing.
    pub link: Link,
    /// Where it is asked, for the field in Settings.
    pub address: Arc<str>,
    /// Whether a token is kept. The token itself never leaves the engine.
    pub has_token: bool,
}

impl Cider {
    /// Where Cider answers unless somebody changed it.
    pub const ADDRESS: &str = "http://localhost:10767";
}

impl Default for Cider {
    fn default() -> Self {
        Self {
            link: Link::Off,
            address: Self::ADDRESS.into(),
            has_token: false,
        }
    }
}

/// A music server of the person's own. One can be connected at a time, of either kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Server {
    /// How the connection is doing. [`Link::Refused`] is a wrong name or password.
    pub link: Link,
    /// Which kind it is: [`Source::Subsonic`], which Navidrome speaks as well, or
    /// [`Source::Jellyfin`].
    pub source: Source,
    /// Where it is, for the field in Settings. Empty before there was one.
    pub address: Arc<str>,
    /// Who the person is there.
    pub user: Arc<str>,
    /// What it calls itself, as in "Navidrome 0.58". Empty until it has answered.
    pub name: Arc<str>,
    /// The parts its music is kept in. With fewer than two there is nothing to choose.
    pub folders: Arc<[ServerFolder]>,
    /// The part that is shown, by its id. `None` is all of it.
    pub folder: Option<Arc<str>>,
    /// The playlists there that the person may change. All of them are in
    /// [`View::Playlists`](crate::View::Playlists).
    pub playlists: Arc<[Collection]>,
    /// The songs that are liked there. Ask [`Snapshot::likes`](crate::Snapshot::likes).
    pub liked: Arc<HashSet<TrackId>>,
    /// Whether it can rate songs and keep a queue: Subsonic can, Jellyfin cannot.
    pub rates: bool,
}

impl Default for Server {
    fn default() -> Self {
        Self {
            link: Link::Off,
            source: Source::Subsonic,
            address: Arc::default(),
            user: Arc::default(),
            name: Arc::default(),
            folders: Arc::default(),
            folder: None,
            playlists: Arc::default(),
            liked: Arc::default(),
            rates: false,
        }
    }
}

/// A part of what a server holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerFolder {
    /// Names it in [`Command::ChooseServerFolder`](crate::Command::ChooseServerFolder).
    pub id: Arc<str>,
    /// What to show.
    pub name: Arc<str>,
}

/// The person's own files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Files {
    /// The folders that are looked through, at most [`Files::FOLDERS`].
    pub folders: Arc<[MusicFolder]>,
    /// How many songs are known, those added one by one included.
    pub songs: usize,
    /// Whether any of them says what kind of music it is.
    pub genres: bool,
    /// Whether somebody is looking for more.
    pub scan: Scan,
    /// Songs whose file was not there when it was looked for last. Draw them pale, and offer
    /// [`Command::Locate`](crate::Command::Locate) or
    /// [`Command::ForgetFiles`](crate::Command::ForgetFiles).
    pub gone: Arc<HashMap<TrackId, Arc<Track>>>,
}

impl Files {
    /// The most folders there can be.
    pub const FOLDERS: usize = 64;
}

/// A folder that is looked through, with everything in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MusicFolder {
    /// Where it is.
    pub path: Arc<Path>,
    /// How many songs were found in it.
    pub songs: usize,
    /// Whether it is there. The disk may not be plugged in; its songs are kept until it is.
    pub is_there: bool,
}

/// How a look through the folders is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scan {
    /// Nobody is looking.
    #[default]
    Idle,
    /// Going through the folders. How many files of music were seen so far.
    Looking(usize),
    /// Reading the files that are new or changed.
    Reading {
        /// So many are done.
        done: usize,
        /// Of so many.
        of: usize,
    },
}

/// `ListenBrainz`, or a server like it, which is told what was listened to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listens {
    /// How the connection is doing.
    pub link: Link,
    /// Where it is asked.
    pub address: Arc<str>,
    /// Who the token belongs to. Empty until it has answered.
    pub user: Arc<str>,
    /// Songs that wait to be sent, at most 500. They are tried again by themselves, and at once
    /// with [`Command::SendListens`](crate::Command::SendListens).
    pub waiting: usize,
}

impl Listens {
    /// The one that everybody uses.
    pub const ADDRESS: &str = "https://api.listenbrainz.org";
}

impl Default for Listens {
    fn default() -> Self {
        Self {
            link: Link::Off,
            address: Self::ADDRESS.into(),
            user: Arc::default(),
            waiting: 0,
        }
    }
}

/// Every connection.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sources {
    /// Apple Music.
    pub cider: Cider,
    /// The person's server.
    pub server: Server,
    /// The person's files.
    pub files: Files,
    /// Where listens are reported to.
    pub listens: Listens,
    /// When the cookies for the online catalogue were brought here, if there are any.
    pub cookies: Option<SystemTime>,
}
