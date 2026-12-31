//! Getting the sound of a song onto the disk.
//!
//! A song from the catalogue is resolved, which takes a fifth of a second, or seconds if the site
//! does not simply hand it out, and then downloaded, which takes half a second. The person's music
//! server only has to be asked. Either can be played while it downloads. Whole songs stay in a cache, so going back to one starts at once.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use sung_audio::{Feed, Input};
use sung_catalog::{Catalog, Finding, Sound, Want};
use sung_language::tr;
use sung_model::{Problem, Quality, ServerQuality, Source, Track, TrackId};
use sung_net::{Cancel, CancelOnDrop, Client, Download};
use sung_process::{Stop, StopOnDrop};
use sung_server::Connection;

use crate::cache::DiskCache;
use crate::core::Message;
use crate::jobs::Jobs;
use crate::stages::stage;

/// The largest song. At the best quality this is about fifteen hours.
const LARGEST: u64 = 1024 * 1024 * 1024;
/// How long the decoder is taken to stay in memory after it ran. The system may need the room.
const WARM: Duration = Duration::from_mins(1);
/// So long after the first page was asked for the window has been drawn, and what is read for songs
/// is not in its way.
const AFTER_WINDOW: Duration = Duration::from_millis(700);

/// Why a song is fetched once more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Another {
    /// Its address stopped working.
    Address,
    /// It could not be read.
    Format,
}

/// The question where a song is. Dropping it withdraws it.
#[derive(Debug)]
pub(crate) enum Asked {
    Catalog { _finding: Finding },
    Server { _cancel: CancelOnDrop },
}

/// How far one song is. Dropping it ends whatever is under way.
#[derive(Debug)]
pub(crate) enum Fetch {
    /// Nothing was asked for yet.
    Asleep,
    /// Its address is being looked up.
    Resolving {
        /// Withdraws the question when dropped, which is all it is for.
        _asked: Asked,
    },
    /// It is being downloaded and can be played.
    Arriving {
        feed: Feed,
        /// Ends the download when dropped, which is all it is for.
        _cancel: CancelOnDrop,
    },
    /// It is on this computer.
    Here(PathBuf),
    /// Another program plays it, so there is nothing to fetch.
    Afar,
    /// It did not work.
    Failed,
}

impl Fetch {
    /// What to play, if it can begin.
    pub(crate) fn input(&self) -> Option<Input> {
        match self {
            Self::Arriving { feed, .. } => Some(Input::Feed(feed.clone())),
            Self::Here(path) => Some(Input::File(path.clone())),
            Self::Asleep | Self::Resolving { .. } | Self::Afar | Self::Failed => None,
        }
    }
}

/// Fetches songs. Answers arrive in the engine's inbox under the number the caller gave.
#[derive(Debug)]
pub(crate) struct Songs {
    catalog: Arc<Catalog>,
    /// Has the songs of the music server.
    server: Connection,
    client: Client,
    cache: Arc<DiskCache>,
    quality: Quality,
    server_quality: ServerQuality,
    /// The songs whose files are held.
    held: Vec<TrackId>,
    inbox: Sender<Message>,
    /// When the decoder was run last, for [`Self::warm`].
    warmed: Option<Instant>,
    /// Ends the one that only warms up. Before `jobs`, which waits for it.
    _warming: (StopOnDrop, CancelOnDrop),
    stop: Stop,
    cancel: Cancel,
    jobs: Jobs,
}

impl Songs {
    pub(crate) fn open(
        catalog: Arc<Catalog>,
        server: Connection,
        client: Client,
        directory: PathBuf,
        limit: u64,
        inbox: Sender<Message>,
    ) -> std::io::Result<Self> {
        let (stop, cancel) = (Stop::new(), Cancel::new());
        Ok(Self {
            warmed: None,
            _warming: (stop.on_drop(), cancel.on_drop()),
            stop,
            cancel,
            catalog,
            server,
            client,
            cache: Arc::new(DiskCache::open(directory, limit)?),
            quality: Quality::Best,
            server_quality: ServerQuality::Original,
            held: Vec::new(),
            inbox,
            jobs: Jobs::default(),
        })
    }

    /// The songs that were kept.
    pub(crate) fn cache(&self) -> &Arc<DiskCache> {
        &self.cache
    }

    /// Sees to it that the files of these songs stay: the current one and those made ready.
    /// Returns whether others may have gone for that.
    pub(crate) fn hold<'a>(&mut self, songs: impl Iterator<Item = &'a TrackId> + Clone) -> bool {
        if songs.clone().eq(&self.held) {
            return false;
        }
        self.held = songs.cloned().collect();
        let names = self.held.iter().flat_map(names);
        self.cache.hold(&names.collect::<Vec<_>>())
    }

    /// Makes ready to look up a song, because somebody looks at some.
    pub(crate) fn expect(&mut self) {
        self.catalog.expect_songs();
        self.warm(AFTER_WINDOW);
    }

    /// Whether songs may be fetched before anybody asked for them.
    pub(crate) fn is_generous(&self) -> bool {
        self.quality == Quality::Best
    }

    /// Whether a song is on this computer.
    pub(crate) fn has(&self, track: &Track) -> bool {
        match track.source {
            Source::Local => Path::new(&*track.remote).is_file(),
            Source::AppleMusic => false,
            Source::Subsonic | Source::Jellyfin | Source::YouTube => {
                kept(&self.cache, &track.id).is_some()
            }
        }
    }

    /// Has the system read the decoder into memory, unless one ran a moment ago. That is 170 MB if
    /// none of it is there, and none of it is ours.
    fn warm(&mut self, wait: Duration) {
        let is_warm = |at: Instant| at.elapsed() < WARM;
        if !self.warmed.is_some_and(is_warm) {
            self.warmed = Some(Instant::now());
            let (stop, cancel) = (self.stop.clone(), self.cancel.clone());
            // Without a thread for it the first song starts a little later.
            let _ = self.jobs.start(move || {
                if !cancel.wait(wait) {
                    sung_audio::warm(&stop);
                    stage(|| "decoder is in memory".to_owned());
                }
            });
        }
    }

    /// Chooses the quality of what is fetched from now on.
    pub(crate) fn set_quality(&mut self, quality: Quality, server: ServerQuality) {
        self.quality = quality;
        self.server_quality = server;
    }

    /// Looks for a song: here if it is here, else [`Message::Resolved`] follows. `another` is what
    /// has to be different from the time before, and `loudness` whether [`Sound::loudness`] is
    /// wanted.
    pub(crate) fn begin(
        &mut self,
        number: u64,
        track: &Track,
        another: Option<Another>,
        loudness: bool,
    ) -> Result<Fetch, Problem> {
        match track.source {
            Source::Local if Path::new(&*track.remote).is_file() => {
                return Ok(Fetch::Here(Path::new(&*track.remote).to_owned()));
            }
            Source::Local => {
                return Err(Problem::Other(tr!("the file is not there any more").into()));
            }
            Source::AppleMusic => return Ok(Fetch::Afar),
            Source::Subsonic | Source::Jellyfin | Source::YouTube => {}
        }
        let wanted = self.name(track);
        // A better one will do as well.
        for name in names(&track.id) {
            if let Some(path) = self.cache.get(&name) {
                return Ok(Fetch::Here(path));
            }
            if name == wanted {
                break;
            }
        }
        // It has the time that finding the song takes.
        self.warm(Duration::ZERO);
        if track.source != Source::YouTube {
            return self.ask_server(number, track);
        }
        let want = Want {
            saver: self.quality == Quality::Saver,
            second: another == Some(Another::Format),
            anew: another == Some(Another::Address),
            loudness,
        };
        let inbox = self.inbox.clone();
        let finding = self.catalog.resolve(&track.remote, want, move |answer| {
            let _ = inbox.send(Message::Resolved(number, answer.map_err(Problem::from)));
        });
        Ok(Fetch::Resolving {
            _asked: Asked::Catalog { _finding: finding },
        })
    }

    /// Asks the music server where a song is, which takes no time once it is connected.
    fn ask_server(&mut self, number: u64, track: &Track) -> Result<Fetch, Problem> {
        let cancel = Cancel::new();
        let guard = cancel.on_drop();
        let (server, inbox) = (self.server.clone(), self.inbox.clone());
        let (track, quality) = (track.clone(), self.server_quality);
        let started = self.jobs.start(move || {
            let answer = server.sound(&track, quality, &cancel).map(|place| Sound {
                url: place.url,
                headers: place.headers,
                duration: track.duration,
                loudness: None,
                how: "the music server has it".to_owned(),
            });
            let _ = inbox.send(Message::Resolved(number, answer.map_err(Problem::from)));
        });
        started.map_err(|error| Problem::Other(error.to_string().into()))?;
        Ok(Fetch::Resolving {
            _asked: Asked::Server { _cancel: guard },
        })
    }

    /// What a song that is fetched now is kept as.
    fn name(&self, track: &Track) -> String {
        if track.source == Source::YouTube {
            name(&track.id, self.quality)
        } else {
            server_name(&track.id, self.server_quality)
        }
    }

    /// Downloads a song that was resolved. [`Message::Fetched`] follows.
    pub(crate) fn download(
        &mut self,
        number: u64,
        track: &Track,
        sound: Sound,
    ) -> std::io::Result<Fetch> {
        let part = self.cache.part();
        // It exists before anybody can ask for it.
        File::create(&part)?;
        let feed = Feed::new(part.clone());
        let cancel = Cancel::new();
        let guard = cancel.on_drop();
        let (client, cache) = (self.client.clone(), Arc::clone(&self.cache));
        let (inbox, growing) = (self.inbox.clone(), feed.clone());
        let name = self.name(track);
        self.jobs.start(move || {
            let what = Download {
                url: &sound.url,
                headers: &sound.headers,
                max_bytes: LARGEST,
            };
            let mut is_first = true;
            let done = client.download(&what, &part, &cancel, |now| {
                if std::mem::take(&mut is_first) {
                    stage(|| format!("song {number}: the first {} bytes arrived", now.have));
                }
                growing.grow(now.have);
            });
            let answer = match done {
                Ok(_) => {
                    // If it cannot be kept it is played from where it is.
                    growing.finish(|| cache.keep(&name, &part).unwrap_or(part));
                    Ok(())
                }
                Err(error) => {
                    fs::remove_file(&part).ok();
                    Err(error)
                }
            };
            let failed = answer.is_err();
            // In this order the engine knows the reason before the player stops.
            let _ = inbox.send(Message::Fetched(number, answer));
            if failed {
                growing.fail();
            }
        })?;
        Ok(Fetch::Arriving {
            feed,
            _cancel: guard,
        })
    }

    /// Removes a song that turned out to be unreadable.
    pub(crate) fn forget(&self, track: &Track) {
        for name in names(&track.id) {
            self.cache.forget(&name);
        }
    }
}

/// The file a song was kept in, the better one if there are two.
pub(crate) fn kept(cache: &DiskCache, id: &TrackId) -> Option<PathBuf> {
    names(id).iter().find_map(|name| cache.peek(name))
}

/// What a song may be kept as, the best first.
fn names(id: &TrackId) -> Vec<String> {
    if matches!(Source::of(&id.0), Source::Subsonic | Source::Jellyfin) {
        let qualities = [
            ServerQuality::Original,
            ServerQuality::High,
            ServerQuality::Medium,
            ServerQuality::Low,
        ];
        return qualities.map(|quality| server_name(id, quality)).into();
    }
    vec![name(id, Quality::Best), name(id, Quality::Saver)]
}

fn server_name(id: &TrackId, quality: ServerQuality) -> String {
    match quality {
        ServerQuality::Original => id.0.to_string(),
        ServerQuality::High => format!("{} mp3-320", id.0),
        ServerQuality::Medium => format!("{} mp3-192", id.0),
        ServerQuality::Low => format!("{} mp3-128", id.0),
    }
}

fn name(id: &TrackId, quality: Quality) -> String {
    match quality {
        Quality::Best => id.0.to_string(),
        Quality::Saver => format!("{} saver", id.0),
    }
}
