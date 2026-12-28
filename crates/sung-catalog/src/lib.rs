//! The online catalogue: search, pages, radio, lyrics, and where a song's sound is.
//!
//! The site is asked directly, over connections that stay open: for pages (`site`) and for where
//! a song's sound is (`player`). It has no contract with anybody but its own page, so there is a
//! way back. What it answers in a shape that is not known here is asked again of two Python
//! programs, which others keep up to date: `browse` holds `ytmusicapi`, for pages, and `stream`
//! holds `yt-dlp`, for songs that are not simply handed out. Each starts with its first question or
//! shortly before, stays for the next ones, because importing the library and greeting the server
//! costs half a second, and ends after five idle minutes.
//!
//! Asking never blocks. The answer comes to a closure on a thread of this crate, which should
//! pass it on and return. The [`Ticket`] stands for the question: dropping it withdraws it.

mod answers;
mod crew;
mod error;
mod explore;
mod extra;
mod finder;
mod finding;
mod helper;
mod lean;
mod pages;
mod player;
mod podcasts;
mod rows;
mod shelf;
mod site;
mod threads;
mod ticket;
mod wire;

use std::io;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use parking_lot::Mutex;
use serde_json::{Value, json};
use sung_model::{
    Album, Artist, CollectionId, Explore, Explored, LyricLine, Playlist, SearchFilter,
    SearchResults, Shelf, Track,
};
use sung_net::{Cancel, Client};

use crew::{Crew, Hand};
pub use error::Error;
use finder::Finder;
pub use finding::Finding;
use finding::{Helpers, Sounds};
use helper::Helper;
pub use player::SITE as SOUND_SITE;
pub use site::{PICTURES, SITE};
use site::{Site, Trouble};
use ticket::Slot;
pub use ticket::Ticket;

/// How long a page may take.
const PAGE: Duration = Duration::from_secs(40);
/// How long finding a sound address may take. It is several requests and a small program.
const RESOLVE: Duration = Duration::from_secs(60);

/// How long a helper program is worth keeping without a question. Together they hold 100 MB, and
/// starting one again costs half a second. The site is asked directly, so a question they get is
/// an exception, and what comes of it, a page and its next part, comes within a minute.
pub const IDLE: Duration = Duration::from_mins(1);

/// What the catalogue needs from its surroundings.
#[derive(Clone, Debug)]
pub struct Config {
    /// Opens the connections for sound.
    pub client: Client,
    /// The Python to run, by path or by name.
    pub python: PathBuf,
    /// A directory for the helper program, which is written there from this binary.
    pub directory: PathBuf,
    /// Where Python looks for modules first. For tests, which bring their own catalogue.
    pub modules: Option<PathBuf>,
    /// Newer libraries than the installed ones, if there are any; see [`Catalog::renewed`].
    pub renewed: Option<PathBuf>,
    /// How long a helper program without questions is kept, usually [`IDLE`].
    pub idle: Duration,
    /// Where the site is asked for pages, usually [`SITE`]. Without it only `ytmusicapi` is.
    pub site: Option<String>,
    /// Where it is asked for sound, usually [`SOUND_SITE`]. Without it only `yt-dlp` is.
    pub sound_site: Option<String>,
}

/// Where a song's sound is.
#[derive(Clone, Debug, PartialEq)]
pub struct Sound {
    /// The address. It stops working after some hours.
    pub url: String,
    /// Headers to send with it.
    pub headers: Vec<(String, String)>,
    /// How long the song is, when known.
    pub duration: Option<Duration>,
    /// How loud it is as a whole, in LUFS, when the catalogue says so.
    pub loudness: Option<f32>,
    /// How it was found and how long each step took, for people who look for lost time.
    pub how: String,
}

/// A video that was found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Video {
    /// It as a song: its id, its title, whose it is and how long.
    pub track: Track,
    /// It was made for the song, as the catalogue has it.
    pub is_official: bool,
}

/// Where the pictures of a video are, without its sound: an MP4 in pieces, with an index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pictures {
    /// The address. It stops working after some hours.
    pub url: String,
    /// Headers to send with it.
    pub headers: Vec<(String, String)>,
    /// How long the video is, when known.
    pub duration: Option<Duration>,
    /// The bytes that say how it is made.
    pub head: RangeInclusive<u64>,
    /// Those of the index.
    pub index: RangeInclusive<u64>,
    /// In pixels.
    pub width: u32,
    /// In pixels.
    pub height: u32,
    /// Pictures a second.
    pub rate: u32,
}

/// An answer, or a part of one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part<T> {
    /// What is there. A later part of the same answer has all of this as well.
    pub what: T,
    /// What to ask for to go on in a list. `None` at the end.
    pub next: Option<Arc<str>>,
    /// Whether this is the whole answer. After it nothing else comes.
    pub is_last: bool,
}

impl<T> Part<T> {
    /// An answer in one piece that does not go on.
    pub(crate) fn whole(what: T) -> Self {
        Self {
            what,
            next: None,
            is_last: true,
        }
    }
}

/// How to look for a song's sound.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a wish of its own, and any of them may come with any other"
)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Want {
    /// Around 64 kbit/s instead of the best there is.
    pub saver: bool,
    /// Prefer the other format than usual, because the usual one did not work.
    pub second: bool,
    /// Begin anew with the site, because it did not keep to the address it gave before.
    pub anew: bool,
    /// [`Sound::loudness`] is wanted, also if it has to be asked for on its own. Nothing waits for
    /// it: it is left out when it is not there with the address.
    pub loudness: bool,
}

/// The catalogue. Dropping it withdraws every question and ends the helper programs.
#[derive(Debug)]
pub struct Catalog {
    site: Option<Direct>,
    /// Before the helpers: it waits for its threads, which may still ask them.
    sounds: Sounds,
    helpers: Arc<Helpers>,
    cookies: Mutex<Option<(PathBuf, SystemTime)>>,
}

/// The way to the site without the helper.
#[derive(Debug)]
struct Direct {
    site: Arc<Site>,
    finder: Arc<Finder>,
    /// Asks. Dropped after everything it waits for was withdrawn.
    crew: Crew,
}

impl Drop for Direct {
    fn drop(&mut self) {
        self.site.close();
        self.finder.close();
    }
}

impl Direct {
    fn new(address: String) -> io::Result<Self> {
        let crew = Crew::new()?;
        let site = Arc::new(Site::new(address));
        Ok(Self {
            finder: Arc::new(Finder::new(Arc::clone(&site), crew.hand())),
            site,
            crew,
        })
    }

    fn hand(&self) -> Hand {
        self.crew.hand()
    }
}

/// Makes an answer of what the helper says.
type Read<T> = fn(Value) -> Result<T, Error>;

impl Catalog {
    /// Prepares the helper. No program is started yet.
    pub fn new(config: Config) -> io::Result<Self> {
        let site = config.site.clone().map(Direct::new).transpose()?;
        let sound = config.sound_site.clone();
        let sound = sound.map(|address| player::Site::new(config.client.clone(), address));
        let config = Arc::new(helper::install(config)?);
        let helpers = Arc::new(Helpers {
            browse: Arc::new(Helper::new("browse", Arc::clone(&config))?),
            stream: Helper::new("stream", config)?,
        });
        Ok(Self {
            site,
            sounds: Sounds::new(sound, Arc::clone(&helpers)),
            helpers,
            cookies: Mutex::default(),
        })
    }

    /// Asks the site by `way`, which may give parts, and if that does not understand it the helper
    /// by `question`, whose answer is read by `read`.
    fn ask<T: 'static>(
        &self,
        question: Value,
        read: Read<T>,
        way: impl FnOnce(&Site, &Cancel, &mut dyn FnMut(T)) -> Result<(), Trouble> + Send + 'static,
        mut each: impl FnMut(Result<T, Error>) + Send + 'static,
    ) -> Ticket {
        let Some(direct) = &self.site else {
            let ticket = self.helpers.browse.ask(question, PAGE, move |answer| {
                each(answer.and_then(read));
            });
            return ticket.into();
        };
        let slot = Arc::new(Slot::default());
        let (site, helper) = (Arc::clone(&direct.site), Arc::clone(&self.helpers.browse));
        let of = Arc::clone(&slot);
        direct.hand().start(move || {
            let cancel = &of.cancel;
            let done = way(&site, cancel, &mut |part| {
                if !cancel.is_cancelled() {
                    each(Ok(part));
                }
            });
            let Err(trouble) = done else {
                return;
            };
            if cancel.is_cancelled() {
                return;
            }
            match trouble.settled() {
                Some(error) => each(Err(error)),
                None => of.hand_over(|| {
                    helper.ask(question, PAGE, move |answer| {
                        each(no_better(answer).and_then(read));
                    })
                }),
            }
        });
        slot.into()
    }

    /// The shelves on Home.
    pub fn home(&self, done: impl FnOnce(Result<Vec<Shelf>, Error>) + Send + 'static) -> Ticket {
        self.ask(
            json!({"op": "home"}),
            |answer| read(answer).map(|shelves: Vec<wire::Shelf>| wire::all(shelves)),
            |site, cancel, give| pages::home(site, cancel).map(give),
            only(done),
        )
    }

    /// What some words find, some 20 of each kind. `after` is `None` or what the part before said
    /// in [`Part::next`].
    ///
    /// A search for everything may be asked for again with every letter. Its answer comes in
    /// parts, each of which is the page with what is there by then. While
    /// [`SearchResults::more`] is [`More::Coming`](sung_model::More::Coming) some kinds of result
    /// are not there yet.
    pub fn search(
        &self,
        query: &str,
        filter: SearchFilter,
        after: Option<&str>,
        mut each: impl FnMut(Result<Part<SearchResults>, Error>) + Send + 'static,
    ) -> Ticket {
        let name = match filter {
            SearchFilter::All => "all",
            SearchFilter::Songs => "songs",
            SearchFilter::Albums => "albums",
            SearchFilter::Artists => "artists",
            SearchFilter::Playlists => "playlists",
            SearchFilter::Videos => "videos",
            SearchFilter::Podcasts => return self.podcasts(query, each),
        };
        let words = query.to_owned();
        let question = move |after: usize| json!({"op": "search", "query": words, "filter": name, "after": after});
        let read = |answer: Value| read(answer).map(|found: wire::Search| found.into());
        let place = Place::of(after);
        let direct = self.site.as_ref();
        let Some(direct) = direct.filter(|_| !matches!(place, Place::Helper(_))) else {
            let question = question(place.rows());
            let answered = move |answer: Result<Value, Error>| each(answer.and_then(read));
            return self.helpers.browse.ask(question, PAGE, answered).into();
        };
        let slot = Arc::new(Slot::default());
        let (of, helper) = (Arc::clone(&slot), Arc::clone(&self.helpers.browse));
        let instead = move |rows: usize, mut each: finder::Each| {
            of.hand_over(|| {
                helper.ask(question(rows), PAGE, move |answer| {
                    each(no_better(answer).and_then(read));
                })
            });
        };
        let (each, instead) = (Box::new(each), Box::new(instead));
        let finder = &direct.finder;
        match (filter, &place) {
            (SearchFilter::All, _) => finder.everything(query, &slot.cancel, each, instead),
            (filter, place) => {
                finder.kind(query, filter, place.token(), &slot.cancel, each, instead);
            }
        }
        slot.into()
    }

    /// Shows as playlists and episodes as songs. The answer comes in two parts, the shows first.
    fn podcasts(
        &self,
        query: &str,
        each: impl FnMut(Result<Part<SearchResults>, Error>) + Send + 'static,
    ) -> Ticket {
        let words = query.to_owned();
        self.ask(
            named("podcasts", query),
            |answer| read(answer).map(|found: wire::Search| found.into()),
            move |site, cancel, give| podcasts::search(site, &words, cancel, give),
            each,
        )
    }

    /// An album.
    pub fn album(
        &self,
        id: &str,
        done: impl FnOnce(Result<Album, Error>) + Send + 'static,
    ) -> Ticket {
        let name = id.to_owned();
        self.ask(
            named("album", id),
            |answer| read(answer).map(wire::Album::into),
            move |site, cancel, give| pages::album(site, &name, cancel).map(give),
            only(done),
        )
    }

    /// A playlist of the catalogue: its first hundred songs, or with `after` from
    /// [`Part::next`] all the others. A podcast gives some twenty episodes each time.
    pub fn playlist(
        &self,
        id: &str,
        after: Option<&str>,
        done: impl FnOnce(Result<Part<Playlist>, Error>) + Send + 'static,
    ) -> Ticket {
        let place = Place::of(after);
        let is_show = id.starts_with(CollectionId::SHOW);
        let op = if is_show { "show" } else { "playlist" };
        let question = json!({"op": op, "name": id, "after": place.rows()});
        let name = id.to_owned();
        self.ask(
            question,
            |answer| read(answer).map(wire::Playlist::into),
            move |site, cancel, give| {
                if matches!(place, Place::Helper(_)) {
                    return Err(Trouble::Shape);
                }
                let page = if is_show {
                    podcasts::show
                } else {
                    pages::playlist
                };
                page(site, &name, place.token(), cancel).map(give)
            },
            only(done),
        )
    }

    /// An artist's page. It may come in two parts, of which the first has fewer songs.
    pub fn artist(
        &self,
        id: &str,
        each: impl FnMut(Result<Part<Artist>, Error>) + Send + 'static,
    ) -> Ticket {
        let name = id.to_owned();
        self.ask(
            named("artist", id),
            |answer| read(answer).map(|artist: wire::Artist| Part::whole(artist.into())),
            move |site, cancel, give| pages::artist(site, &name, cancel, give),
            each,
        )
    }

    /// A page of what there is for everybody. The charts come in two parts, of which the first has
    /// no songs.
    pub fn explore(
        &self,
        what: Explore,
        each: impl FnMut(Result<Part<Explored>, Error>) + Send + 'static,
    ) -> Ticket {
        let (op, name) = match &what {
            Explore::Front => ("front", ""),
            Explore::Charts(country) => ("charts", &**country),
            Explore::Albums => ("new_albums", ""),
            Explore::Videos => ("new_videos", ""),
            Explore::Mood(id) => ("mood", &**id),
        };
        self.ask(
            named(op, name),
            |answer| read(answer).map(|page: wire::Explored| Part::whole(page.into())),
            move |site, cancel, give| explore::page(site, &what, cancel, give),
            each,
        )
    }

    /// A song by its id.
    pub fn song(
        &self,
        video: &str,
        done: impl FnOnce(Result<Arc<Track>, Error>) + Send + 'static,
    ) -> Ticket {
        let name = video.to_owned();
        self.ask(
            named("song", video),
            |answer| read(answer).map(|track: wire::Track| Arc::new(track.into())),
            move |site, cancel, give| pages::song(site, &name, cancel).map(give),
            only(done),
        )
    }

    /// Songs like this one, without it.
    pub fn radio(
        &self,
        video: &str,
        done: impl FnOnce(Result<Vec<Arc<Track>>, Error>) + Send + 'static,
    ) -> Ticket {
        let name = video.to_owned();
        self.ask(
            named("radio", video),
            |answer| read(answer).map(|tracks: wire::Rows<wire::Track>| wire::songs(tracks.0)),
            move |site, cancel, give| pages::radio(site, &name, cancel).map(give),
            only(done),
        )
    }

    /// Videos that some words find, some 20. The site alone is asked, because the helper does not
    /// say which is the one that was made for a song.
    pub fn videos(
        &self,
        words: &str,
        done: impl FnOnce(Result<Vec<Video>, Error>) + Send + 'static,
    ) -> Ticket {
        let slot = Arc::new(Slot::default());
        let Some(direct) = &self.site else {
            done(Err(Error::Unavailable));
            return slot.into();
        };
        let (site, of, words) = (
            Arc::clone(&direct.site),
            Arc::clone(&slot),
            words.to_owned(),
        );
        direct.hand().start(move || {
            let found = pages::videos(&site, &words, &of.cancel);
            if !of.cancel.is_cancelled() {
                let old = || Error::Old("Sung".to_owned());
                done(found.map_err(|trouble| trouble.settled().unwrap_or_else(old)));
            }
        });
        slot.into()
    }

    /// Where the pictures of a video are, at most `tall` lines of them. `None` when it has none
    /// that can simply be fetched. Only the site is asked: a song is worth starting another program
    /// for, and what one looks at beside it is not.
    pub fn pictures(
        &self,
        video: &str,
        tall: u32,
        done: impl FnOnce(Result<Option<Pictures>, Error>) + Send + 'static,
    ) -> Finding {
        self.sounds.pictures(video, tall, done)
    }

    /// The words of a song, with times when the catalogue has them. `None` when it has no words.
    pub fn lyrics(
        &self,
        video: &str,
        done: impl FnOnce(Result<Option<Vec<LyricLine>>, Error>) + Send + 'static,
    ) -> Ticket {
        let name = video.to_owned();
        self.ask(
            named("lyrics", video),
            |answer| read(answer).map(|lines: Option<Vec<wire::Line>>| lines.map(wire::all)),
            move |site, cancel, give| pages::lyrics(site, &name, cancel).map(give),
            only(done),
        )
    }

    /// Makes ready for [`Self::resolve`], which is worth it when somebody looks at songs: if the
    /// site refused the last one, `yt-dlp` then answers about a second sooner. Costs nothing
    /// while it is ready.
    pub fn expect_songs(&self) {
        self.sounds.expect();
    }

    /// Makes ready for a search, because the field for its words is on screen: opening a connection
    /// takes longer than the answer to the first letter.
    pub fn expect_search(&self) {
        if let Some(direct) = &self.site {
            direct.finder.expect(0);
        }
    }

    /// Uses the cookies in a file of Netscape's format for songs that are not found without, or
    /// none any more. The time says whether it is still the same file. It is only read.
    pub fn use_cookies(&self, file: Option<(PathBuf, SystemTime)>) {
        // The question is a text, and a name that is none cannot be said in it.
        *self.cookies.lock() = file.filter(|(file, _)| file.to_str().is_some());
    }

    /// Uses the libraries in this directory from the next question on, if they are newer than the
    /// installed ones.
    pub fn renewed(&self, libraries: &Path) {
        self.helpers.browse.renewed(libraries.to_owned());
        self.helpers.stream.renewed(libraries.to_owned());
    }

    /// Where the sound of a song is.
    pub fn resolve(
        &self,
        video: &str,
        want: Want,
        done: impl FnOnce(Result<Sound, Error>) + Send + 'static,
    ) -> Finding {
        let cookies = self.cookies.lock().as_ref().map(|(file, at)| {
            let at = at.duration_since(SystemTime::UNIX_EPOCH);
            json!([file, at.unwrap_or_default().as_nanos().to_string()])
        });
        self.sounds.find(video, want, json!(cookies), done)
    }
}

fn named(op: &str, name: &str) -> Value {
    json!({"op": op, "name": name})
}

fn read<T: serde::de::DeserializeOwned>(answer: Value) -> Result<T, Error> {
    serde_json::from_value(answer).map_err(|error| Error::Other(error.to_string()))
}

/// For an answer that comes in one piece.
fn only<T>(done: impl FnOnce(Result<T, Error>)) -> impl FnMut(Result<T, Error>) {
    let mut done = Some(done);
    move |answer| {
        if let Some(done) = done.take() {
            done(answer);
        }
    }
}

/// What the helper says after the site was not understood here. If there is no helper on this
/// computer, it is a newer Sung that would help.
fn no_better(answer: Result<Value, Error>) -> Result<Value, Error> {
    answer.map_err(|error| match error {
        Error::Missing(_) => Error::Old("Sung".to_owned()),
        other => other,
    })
}

/// Where a list goes on, as [`Part::next`] says it.
#[derive(Debug)]
enum Place {
    Beginning,
    /// After so many rows, for the helper, which counts them.
    Helper(usize),
    /// The same, and what the site said to say.
    Site(usize, String),
}

impl Place {
    fn of(next: Option<&str>) -> Self {
        let Some(next) = next else {
            return Self::Beginning;
        };
        match next.split_once(':') {
            Some((rows, token)) => Self::Site(rows.parse().unwrap_or(0), token.to_owned()),
            None => Self::Helper(next.parse().unwrap_or(0)),
        }
    }

    fn rows(&self) -> usize {
        match self {
            Self::Beginning => 0,
            Self::Helper(rows) | Self::Site(rows, _) => *rows,
        }
    }

    fn token(&self) -> Option<(usize, &str)> {
        match self {
            Self::Site(rows, token) => Some((*rows, token)),
            Self::Beginning | Self::Helper(_) => None,
        }
    }
}
