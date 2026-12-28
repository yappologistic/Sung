//! What the engine knows, as the interface sees it.
//!
//! A [`Snapshot`] is immutable. The engine replaces the parts that changed and keeps the others,
//! so two snapshots can be compared part by part with [`Arc::ptr_eq`] and an unchanged part costs
//! nothing to draw again.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::colours::OwnColours;
use crate::{
    Album, Answer, Artist, Collection, CollectionId, Command, Explored, Fact, Folder, Follows,
    Lyrics, Moving, NotForMe, PageRequest, Playlist, Question, Session, Settings, Shelf, Smart,
    Sources, Track, TrackId, Video,
};

/// Why something did not work, in terms the interface has words for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// No connection, or a server that did not answer.
    Offline,
    /// The source wants a login.
    SignIn,
    /// The song or page is gone or blocked here.
    Unavailable,
    /// A program Sung needs is not installed. Its name.
    Missing(Arc<str>),
    /// The online catalogue has changed, and what reads it does not understand it any more. The name
    /// of that: a library that [`Command::Renew`] brings up to date, or Sung itself.
    Old(Arc<str>),
    /// Anything else, in the words of whatever failed.
    Other(Arc<str>),
}

/// Something that arrives later.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Loadable<T> {
    /// On its way.
    #[default]
    Loading,
    /// Here.
    Ready(T),
    /// It did not work.
    Failed(Problem),
}

/// What the player is doing.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Status {
    /// The queue is empty.
    #[default]
    Idle,
    /// Finding or fetching the current song. It will play when it can.
    Loading,
    /// Sound is coming out.
    Playing,
    /// Stopped where it was.
    Paused,
    /// The current song cannot be played.
    Failed(Problem),
}

/// What happens at the end of the queue.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Repeat {
    /// Stop, or go on with similar songs.
    #[default]
    Off,
    /// Start over.
    All,
    /// Play the same song again.
    One,
}

/// Where the song was at a moment. The position now follows from it, so nothing has to be sent
/// while a song simply plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clock {
    /// The position when `taken`.
    pub at: Duration,
    /// When that was.
    pub taken: Instant,
    /// Seconds of song per second: 0 while paused.
    pub rate: f32,
}

impl Clock {
    /// The position at `now`, never past `duration`.
    pub fn position(&self, now: Instant, duration: Option<Duration>) -> Duration {
        let passed = now.saturating_duration_since(self.taken);
        let at = self.at.saturating_add(passed.mul_f32(self.rate.max(0.0)));
        duration.map_or(at, |duration| at.min(duration))
    }
}

/// When the music stops by itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sleep {
    /// It does not.
    #[default]
    Off,
    /// At this moment.
    At(Instant),
    /// When the current song ends. Choosing another song takes this back.
    Song,
    /// When the queue ends.
    Queue,
}

/// How a song came to be in the queue.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Origin {
    /// Picked by hand.
    #[default]
    Manual,
    /// Part of an album, a playlist or a list that was played.
    Collection,
    /// Added by itself to keep the music going.
    Autoplay,
}

/// One row of the queue. The key stays with the row when it moves, and the same song twice has
/// two keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueItem {
    /// Names the row.
    pub key: u64,
    /// The song.
    pub track: Arc<Track>,
    /// How it got here.
    pub origin: Origin,
}

/// The queue, in the order it will play.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Queue {
    /// Every row, the played ones too.
    pub items: Arc<[QueueItem]>,
    /// The place of the current song.
    pub current: Option<usize>,
}

/// How much music is left.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TimeLeft {
    /// The time it takes to hear it, at the speed it plays.
    pub time: Duration,
    /// Songs whose length is not known and that `time` leaves out.
    pub unknown: usize,
}

/// An output the sound can go to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// What to name in [`Setting::Output`](crate::Setting::Output).
    pub id: Arc<str>,
    /// What to show.
    pub name: Arc<str>,
}

/// The output that is in use, as far as what is chosen for it goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outlet {
    /// Names it in [`Shape::Tone`](crate::Shape::Tone). Headphones in the jack of a computer have
    /// another one than its loudspeakers, though both are one [`Device`]. Empty while the output
    /// is not known.
    pub key: Arc<str>,
    /// What to show. Empty while it is not known.
    pub name: Arc<str>,
    /// It ends at somebody's ears, as far as the system says.
    pub ears: bool,
}

/// The player itself.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is something of its own that is so or not"
)]
#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    /// The current song.
    pub track: Option<Arc<Track>>,
    /// What it is doing.
    pub status: Status,
    /// Where it is.
    pub clock: Clock,
    /// 0 to 1.
    pub volume: f32,
    /// Silenced.
    pub muted: bool,
    /// Whether the order is random.
    pub shuffle: bool,
    /// What happens at the end.
    pub repeat: Repeat,
    /// The outputs there are.
    pub devices: Arc<[Device]>,
    /// The one in use.
    pub outlet: Arc<Outlet>,
    /// Both sides of the current song are the same, so that nothing is in its middle alone. This
    /// is only looked for while something about the middle is chosen.
    pub mono: bool,
    /// When it stops by itself.
    pub sleep: Sleep,
    /// How much louder than it is the current song plays because the person said so, in decibels.
    pub trim: f32,
    /// Nothing is remembered of what is played and searched for.
    pub private: bool,
    /// Whether its cover moves.
    pub moving: Moving,
    /// Whether it has a video.
    pub video: Video,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            track: None,
            status: Status::Idle,
            clock: Clock {
                at: Duration::ZERO,
                taken: Instant::now(),
                rate: 0.0,
            },
            volume: 1.0,
            muted: false,
            shuffle: false,
            repeat: Repeat::Off,
            devices: Arc::default(),
            outlet: Arc::new(Outlet {
                key: Arc::default(),
                name: Arc::default(),
                ears: false,
            }),
            mono: false,
            sleep: Sleep::Off,
            trim: 0.0,
            private: false,
            moving: Moving::None,
            video: Video::None,
        }
    }
}

/// The person's own music.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Library {
    /// Whether it has been read from disk yet. Until then an empty list means nothing.
    pub ready: bool,
    /// Liked songs, the newest first.
    pub liked: Arc<[Arc<Track>]>,
    /// Playlists, those that fill themselves included.
    pub playlists: Arc<[Collection]>,
    /// The rules of the playlists that fill themselves.
    pub smart: Arc<[Smart]>,
    /// Mixes of the person's own music: recently liked, not heard for a while, never heard. Only
    /// those that have songs.
    pub mixes: Arc<[Collection]>,
    /// What was pinned, in the order it was. At most [`Library::PINS`].
    pub pins: Arc<[Collection]>,
    /// The folders some of the playlists are in, in the order they were made.
    pub folders: Arc<[Folder]>,
    /// What stands in the rail, in the order it was put there. At most [`Library::PINS`].
    pub rail: Arc<[Collection]>,
    /// How many stars songs were given here, for those that have any.
    pub stars: Arc<HashMap<TrackId, u8>>,
    /// What is left out of what plays by itself.
    pub unwanted: Arc<NotForMe>,
    /// Queues that were put away, the one saved last first.
    pub sessions: Arc<[Session]>,
    /// Albums that have a song in the library.
    pub albums: Arc<[Collection]>,
    /// Artists that have a song in the library.
    pub artists: Arc<[Collection]>,
    /// Played songs, the latest first, each once.
    pub history: Arc<[Arc<Track>]>,
    /// Groups played lately, the latest first.
    pub recent: Arc<[Collection]>,
    /// What was searched for, the latest first.
    pub searches: Arc<[Arc<str>]>,
    /// The library of the C++ version, if there is one that was never copied: its directory, for
    /// [`Command::ImportOld`].
    pub importable: Option<Arc<Path>>,
}

impl Library {
    /// The most groups that can be pinned.
    pub const PINS: usize = 24;

    /// Whether a group is pinned.
    pub fn pinned(&self, id: &CollectionId) -> bool {
        self.pins.iter().any(|group| group.id == *id)
    }

    /// Whether there is anything in it that [`Command::Resume`] can begin with when the queue is
    /// empty.
    pub fn has_music(&self) -> bool {
        let songs = [&self.history, &self.liked];
        let groups = [&self.mixes, &self.playlists, &self.albums];
        songs.iter().any(|songs| !songs.is_empty())
            || groups.iter().any(|groups| !groups.is_empty())
    }

    /// Whether a song is liked here. Ask [`Snapshot::likes`], which knows the server as well.
    pub fn likes(&self, id: &TrackId) -> bool {
        self.liked.iter().any(|track| track.id == *id)
    }
}

/// What a search found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchResults {
    /// What the letters are likely to become, the likeliest first and without themselves. Only a
    /// search for everything online knows some.
    pub words: Arc<[Arc<str>]>,
    /// The best match, when the source names one.
    pub top: Option<Collection>,
    /// Songs.
    pub tracks: Arc<[Arc<Track>]>,
    /// Albums.
    pub albums: Arc<[Collection]>,
    /// Artists.
    pub artists: Arc<[Collection]>,
    /// Playlists.
    pub playlists: Arc<[Collection]>,
    /// Whether [`Command::More`] brings more.
    pub more: More,
}

impl SearchResults {
    /// Whether what was found is on its way, and there is nothing of it to be shown.
    pub fn is_awaited(&self) -> bool {
        let groups = [&self.albums, &self.artists, &self.playlists];
        self.more == More::Coming
            && self.top.is_none()
            && self.tracks.is_empty()
            && groups.iter().all(|groups| groups.is_empty())
    }
}

/// Whether a list goes on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum More {
    /// This is all of it.
    #[default]
    End,
    /// There is more to ask for.
    There,
    /// More is on its way.
    Coming,
}

/// The content of a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageBody {
    /// Home's shelves.
    Home(Arc<[Shelf]>),
    /// Search results, or what a source holds.
    Search(SearchResults),
    /// An album.
    Album(Album),
    /// A playlist or the liked songs.
    Playlist(Playlist),
    /// An artist.
    Artist(Artist),
    /// For [`PageRequest::Explore`].
    Explored(Explored),
}

/// A page that was asked for.
pub type Page = Arc<Loadable<PageBody>>;

/// How a notice should be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeKind {
    /// Something happened.
    Done,
    /// Something happened that [`Command::Undo`] takes back.
    Undoable,
    /// Something went wrong.
    Problem,
}

/// Something a notice lets the person do about what it says.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    /// What its button says.
    pub label: Arc<str>,
    /// What to send. The notice is dismissed with it.
    pub command: Box<Command>,
}

/// A short message at the bottom of the window.
#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    /// Names it for [`Command::Dismiss`].
    pub id: u64,
    /// What it says.
    pub text: Arc<str>,
    /// How it is meant.
    pub kind: NoticeKind,
    /// A button beside it, as Undo is beside an undoable one.
    pub offer: Option<Offer>,
}

/// Everything the interface draws from.
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    /// The player.
    pub player: Arc<Player>,
    /// The queue.
    pub queue: Arc<Queue>,
    /// The library.
    pub library: Arc<Library>,
    /// The words of the current song. `Ready(None)` is a song without any.
    pub lyrics: Arc<Loadable<Option<Lyrics>>>,
    /// The pages asked for and not closed yet.
    pub pages: Arc<HashMap<PageRequest, Page>>,
    /// What the person has chosen.
    pub settings: Arc<Settings>,
    /// The connections to other sources.
    pub sources: Arc<Sources>,
    /// Answers to what was asked and is still wanted.
    pub facts: Arc<HashMap<Question, Answer>>,
    /// Whom the person follows, and what was heard of long recordings.
    pub follows: Arc<Follows>,
    /// Messages, the oldest first.
    pub notices: Arc<[Notice]>,
    /// The colour of the desktop as `0xRRGGBB`, if it names one: the main colour of Noctalia's
    /// palette, followed as it changes.
    pub desktop_colour: Option<u32>,
    /// The computer runs on its battery, as far as that was asked for. See
    /// [`Self::saves_power`].
    pub on_battery: bool,
    /// When the settings were kept that can be gone back to, in milliseconds since 1970, the
    /// latest first.
    pub kept_settings: Arc<[u64]>,
    /// What the person wrote down in `colours.toml`, if there is that file, followed as it changes.
    pub own_colours: Option<OwnColours>,
    /// [`Command::Renew`] is under way.
    pub renewing: bool,
}

impl Snapshot {
    /// Whether two snapshots share every part, so that nothing has to be drawn again.
    pub fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.player, &other.player)
            && Arc::ptr_eq(&self.queue, &other.queue)
            && Arc::ptr_eq(&self.library, &other.library)
            && Arc::ptr_eq(&self.lyrics, &other.lyrics)
            && Arc::ptr_eq(&self.pages, &other.pages)
            && Arc::ptr_eq(&self.settings, &other.settings)
            && Arc::ptr_eq(&self.sources, &other.sources)
            && Arc::ptr_eq(&self.facts, &other.facts)
            && Arc::ptr_eq(&self.follows, &other.follows)
            && Arc::ptr_eq(&self.notices, &other.notices)
            && self.desktop_colour == other.desktop_colour
            && self.on_battery == other.on_battery
            && self.own_colours == other.own_colours
            && Arc::ptr_eq(&self.kept_settings, &other.kept_settings)
            && self.renewing == other.renewing
    }

    /// Whether power is to be saved now: what only moves for show rests, and so does what costs
    /// more than it needs to.
    pub fn saves_power(&self) -> bool {
        self.settings.desk.save_power && self.on_battery
    }

    /// Whether a song is liked, here or on the server that it is from.
    pub fn likes(&self, id: &TrackId) -> bool {
        self.sources.server.liked.contains(id) || self.library.likes(id)
    }

    /// Whether a song is a file that is not there any more, so that it cannot play.
    pub fn is_gone(&self, id: &TrackId) -> bool {
        self.sources.files.gone.contains_key(id)
    }

    /// The time until the last song of the queue ends.
    pub fn time_left(&self, now: Instant) -> TimeLeft {
        let mut left = TimeLeft::default();
        let Some(current) = self.queue.current else {
            return left;
        };
        let takes = |track: &Track, music: Duration| {
            let speed = if track.sounds_here() {
                self.settings.speed.max(1)
            } else {
                100
            };
            music.mul_f64(100.0 / f64::from(speed))
        };
        for item in self.queue.items.iter().skip(current + 1) {
            match item.track.duration {
                Some(length) => left.time += takes(&item.track, length),
                None => left.unknown += 1,
            }
        }
        if let Some(track) = &self.player.track {
            match track.duration {
                Some(length) => {
                    let heard = self.player.clock.position(now, Some(length));
                    left.time += takes(track, length.saturating_sub(heard));
                }
                None => left.unknown += 1,
            }
        }
        left
    }

    /// The time until the music ends by itself, if that can be known: nothing repeats, no songs
    /// are added, no sleep timer runs and every length is known.
    pub fn ends_in(&self, now: Instant) -> Option<Duration> {
        let ends = self.player.repeat == Repeat::Off
            && !self.settings.autoplay
            && self.player.sleep == Sleep::Off;
        let left = self.time_left(now);
        (ends && left.unknown == 0 && self.queue.current.is_some()).then_some(left.time)
    }

    /// The answer to `question`, if it was asked.
    pub fn fact(&self, question: &Question) -> Option<&Loadable<Fact>> {
        self.facts.get(question).map(|answer| &**answer)
    }

    /// The page for `request`, if it was opened.
    pub fn page(&self, request: &PageRequest) -> Option<&Loadable<PageBody>> {
        self.pages.get(request).map(|page| &**page)
    }

    /// The page for a group.
    pub fn collection(&self, id: &CollectionId) -> Option<&Loadable<PageBody>> {
        self.page(&PageRequest::Collection(id.clone()))
    }
}
