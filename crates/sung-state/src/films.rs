//! What moves the cover of the current song, and the cover of its album where the song only has a
//! picture out of a music video.
//!
//! What the person chose comes first, then a file beside the music, then what the shop of Apple
//! Music shows for the album. The shop is only asked about songs that came from the network, and
//! about a film only when somebody looks at the cover: until then nothing is fetched.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sung_covers::{Album, Film, Places, Projector, Screen, Shop, Song, Unusable};
use sung_language::tr;
use sung_model::{Art, Frame, Moving, MovingChoice, Source, Track, TrackId};
use sung_net::{Cancel, CancelOnDrop, Client, Error};
use sung_process::{Stop, StopOnDrop};
use sung_store::{SavedFind, Store};

use crate::cache::DiskCache;
use crate::core::Message;
use crate::jobs::Jobs;
use crate::kept::Kept;

/// The most disk space films take. One has some megabytes.
const LIMIT: u64 = 256 << 20;
/// The most songs with a film of the person's choice.
const CHOICES: usize = 1000;
/// The most songs whose search is remembered, and for how long: what was found for a week, and
/// that there is nothing for a day, because the shop gets new ones.
const FINDS: usize = 300;
const FOUND: Duration = Duration::from_hours(7 * 24);
const NOTHING: Duration = Duration::from_hours(24);

/// What came of some work about the current song.
#[derive(Debug)]
pub(crate) enum Answer {
    /// A file was read.
    Read(Result<Film, Unusable>),
    /// The albums that the song is on.
    Albums(Result<Vec<Album>, Error>),
    /// The film of one of them.
    Fetched(Result<Option<(u64, Film)>, Error>),
}

/// A file that somebody chose for a song, and what it is.
#[derive(Debug)]
pub(crate) struct Chosen {
    track: Arc<Track>,
    file: String,
    film: Result<Film, Unusable>,
}

/// Where the film is seen from outside the engine's thread.
#[derive(Clone, Debug)]
pub(crate) struct Seat {
    screen: Screen,
    /// Somebody looks although there is no film. Cleared when one is waited for.
    is_known: Arc<AtomicBool>,
    inbox: Sender<Message>,
}

impl Seat {
    /// See [`Engine::frame`](crate::Engine::frame).
    pub(crate) fn frame(&self) -> Option<Frame> {
        let Some(picture) = self.screen.look() else {
            if !self.is_known.swap(true, Ordering::Relaxed) {
                let _ = self.inbox.send(Message::Watched);
            }
            return None;
        };
        Some(Frame {
            number: picture.number,
            width: picture.width,
            height: picture.height,
            pixels: picture.pixels,
        })
    }
}

/// What the settings say.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Wishes {
    /// Covers may move.
    pub(crate) films: bool,
    /// Covers of albums in place of pictures out of videos.
    pub(crate) albums: bool,
}

/// How far the shop was asked about the current song.
#[derive(Debug, Default)]
enum Asked {
    /// Not at all, or it is not to be asked.
    #[default]
    Nothing,
    /// The search is under way.
    Searching,
    /// These are the albums.
    Found(Vec<Album>),
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "each says something of its own, and all of their combinations happen"
)]
#[derive(Debug)]
pub(crate) struct Films {
    shop: Arc<Shop>,
    cache: Arc<DiskCache>,
    inbox: Sender<Message>,
    is_known: Arc<AtomicBool>,
    projector: Projector,
    /// A file for a song, or `None` for "it stands still".
    choices: Kept<Option<String>>,
    finds: Kept<SavedFind>,
    wishes: Wishes,
    song: Option<Arc<Track>>,
    /// The choice or the wishes are other ones than when the song began.
    is_stale: bool,
    /// Counts songs, so that a late answer about another one is recognised.
    number: u64,
    asked: Asked,
    /// A film can be looked for once somebody looks.
    is_waiting: bool,
    /// Somebody has looked.
    is_watched: bool,
    /// The cover of its album would be better than what the song has.
    wants_cover: bool,
    /// What the file that is being read would be.
    reading: Moving,
    view: Moving,
    /// Ends the work about the current song.
    work: Option<(StopOnDrop, CancelOnDrop)>,
    /// Ends the look at a file somebody chose.
    choosing: Option<StopOnDrop>,
    /// After what ends them.
    jobs: Jobs,
}

impl Films {
    pub(crate) fn open(
        client: Client,
        places: Places,
        directory: PathBuf,
        choices: Vec<(TrackId, Option<String>)>,
        finds: Vec<(TrackId, SavedFind)>,
        inbox: Sender<Message>,
    ) -> std::io::Result<Self> {
        Ok(Self {
            shop: Arc::new(Shop::new(client, places)),
            cache: Arc::new(DiskCache::open(directory, LIMIT)?),
            inbox,
            is_known: Arc::default(),
            projector: Projector::new(),
            choices: Kept::new(choices, CHOICES),
            finds: Kept::new(finds, FINDS),
            wishes: Wishes::default(),
            song: None,
            is_stale: false,
            number: 0,
            asked: Asked::default(),
            is_waiting: false,
            is_watched: false,
            wants_cover: false,
            reading: Moving::None,
            view: Moving::None,
            work: None,
            choosing: None,
            jobs: Jobs::default(),
        })
    }

    pub(crate) fn seat(&self) -> Seat {
        Seat {
            screen: self.projector.screen(),
            is_known: Arc::clone(&self.is_known),
            inbox: self.inbox.clone(),
        }
    }

    pub(crate) fn view(&self) -> Moving {
        self.view
    }

    pub(crate) fn cache(&self) -> &Arc<DiskCache> {
        &self.cache
    }

    /// Goes by the settings from now on.
    pub(crate) fn wish(&mut self, wishes: Wishes) {
        self.is_stale |= self.wishes != wishes;
        self.wishes = wishes;
    }

    /// Turns to the current song, which `sounds` or has not begun. Returns it with the cover of its
    /// album if that is known and better.
    pub(crate) fn follow(
        &mut self,
        track: Option<&Arc<Track>>,
        sounds: bool,
        store: &Store,
    ) -> Option<Arc<Track>> {
        let is_same = self.song.as_ref().map(|song| &song.id) == track.map(|track| &track.id);
        if !is_same || self.is_stale {
            self.begin(track);
        }
        if !self.wants_cover || !sounds {
            return None;
        }
        self.wants_cover = false;
        let id = self.song.as_ref()?.id.clone();
        if let Some(find) = self.known(&id) {
            let art = find.art;
            return self.with(art);
        }
        // Whoever looks at the cover may have asked already. The answer has both.
        if matches!(self.asked, Asked::Nothing) {
            self.search(store);
        }
        None
    }

    fn begin(&mut self, track: Option<&Arc<Track>>) {
        self.is_stale = false;
        self.number += 1;
        self.work = None;
        self.asked = Asked::Nothing;
        self.is_waiting = false;
        self.is_watched = false;
        self.projector.show(None);
        self.view = Moving::None;
        self.song = track.cloned();
        let Some(track) = track else {
            return;
        };
        let is_from_afar = matches!(track.source, Source::YouTube | Source::AppleMusic);
        let art = track.art.as_ref();
        self.wants_cover = self.wishes.albums && is_from_afar && art.is_some_and(is_scene);
        if !self.wishes.films {
            return;
        }
        match self.choices.get(&track.id).cloned() {
            Some(None) => self.view = Moving::Declined,
            Some(Some(file)) => {
                self.read(Moving::Chosen, move |stop| {
                    Film::read(Path::new(&file), stop)
                });
            }
            None if track.source == Source::Local => {
                let music = PathBuf::from(&*track.remote);
                self.read(Moving::Beside, move |stop| {
                    sung_covers::beside(&music, stop).ok_or(Unusable::Gone)
                });
            }
            None if is_from_afar => self.ask_for_one(&track.id.clone()),
            None => {}
        }
    }

    /// Takes the film of the album from the disk, or waits for somebody to look.
    fn ask_for_one(&mut self, id: &TrackId) {
        let known = self.known(id).filter(|find| find.looked);
        match known.map(|find| find.film) {
            Some(None) => {}
            Some(Some(album)) if self.cache.peek(&name(album)).is_some() => {
                let cache = Arc::clone(&self.cache);
                self.read(Moving::Online, move |stop| kept(&cache, album, stop));
            }
            _ => {
                self.view = Moving::Looking;
                self.is_waiting = true;
                self.is_known.store(false, Ordering::Relaxed);
            }
        }
    }

    /// Somebody looks at the cover and sees nothing move.
    pub(crate) fn watched(&mut self, store: &Store) {
        self.is_watched = true;
        if !self.is_waiting {
            return;
        }
        match &self.asked {
            Asked::Nothing => self.search(store),
            Asked::Searching => {}
            Asked::Found(_) => self.fetch(),
        }
    }

    /// What was found before and is not too old.
    fn known(&self, id: &TrackId) -> Option<SavedFind> {
        let find = self.finds.get(id)?;
        let has_any = find.art.is_some() || find.film.is_some();
        let most = if has_any { FOUND } else { NOTHING };
        // One from the future is as good as one from the past: the clock was wrong.
        let age = now().abs_diff(find.at);
        (age < most.as_secs()).then(|| find.clone())
    }

    fn remember(&mut self, store: &Store, change: impl FnOnce(&mut SavedFind)) {
        let Some(song) = &self.song else {
            return;
        };
        let mut find = self.known(&song.id).unwrap_or(SavedFind {
            at: now(),
            art: None,
            looked: false,
            film: None,
        });
        change(&mut find);
        find.at = now();
        self.finds.put(&song.id, Some(find));
        store.save_finds(&self.finds.rows());
    }

    /// Runs some work about the current song on a thread of its own.
    fn work(&mut self, work: impl FnOnce(&Stop, &Cancel) -> Answer + Send + 'static) {
        let (stop, cancel) = (Stop::new(), Cancel::new());
        self.work = Some((stop.on_drop(), cancel.on_drop()));
        let (inbox, number) = (self.inbox.clone(), self.number);
        let started = self.jobs.start(move || {
            let _ = inbox.send(Message::Film(number, work(&stop, &cancel)));
        });
        if started.is_err() {
            // The cover stands still, which is all there is to say about it.
            self.view = Moving::None;
        }
    }

    fn read(
        &mut self,
        what: Moving,
        read: impl FnOnce(&Stop) -> Result<Film, Unusable> + Send + 'static,
    ) {
        self.view = Moving::Looking;
        self.reading = what;
        self.work(move |stop, _| Answer::Read(read(stop)));
    }

    /// Asks which albums the song is on.
    fn search(&mut self, store: &Store) {
        let Some(song) = self.song.as_deref().and_then(Song::of) else {
            return self.nothing(store);
        };
        self.asked = Asked::Searching;
        let shop = Arc::clone(&self.shop);
        self.work(move |_, cancel| Answer::Albums(shop.albums(&song, cancel)));
    }

    /// Fetches the film of the first album that has one.
    fn fetch(&mut self) {
        let Asked::Found(albums) = &self.asked else {
            return;
        };
        self.is_waiting = false;
        let albums = albums.clone();
        let (shop, cache) = (Arc::clone(&self.shop), Arc::clone(&self.cache));
        self.work(move |stop, cancel| Answer::Fetched(film(&shop, &cache, &albums, stop, cancel)));
    }

    /// The shop has no film for this song.
    fn nothing(&mut self, store: &Store) {
        self.is_waiting = false;
        if self.view == Moving::Looking {
            self.view = Moving::None;
        }
        self.remember(store, |find| (find.looked, find.film) = (true, None));
    }

    /// Takes an answer. Returns the song with the cover of its album if that is better.
    pub(crate) fn arrived(
        &mut self,
        number: u64,
        answer: Answer,
        store: &Store,
    ) -> Option<Arc<Track>> {
        if number != self.number {
            return None;
        }
        self.work = None;
        match answer {
            Answer::Read(Ok(film)) => self.show(self.reading, film),
            Answer::Read(Err(_)) => {
                self.view = match self.reading {
                    Moving::Chosen => Moving::Broken,
                    _ => Moving::None,
                };
            }
            Answer::Albums(Ok(albums)) => {
                let art = albums.iter().find_map(|album| album.art.clone());
                let found = art.clone();
                self.remember(store, move |find| find.art = found);
                if albums.is_empty() {
                    self.nothing(store);
                }
                self.asked = Asked::Found(albums);
                if self.is_waiting && self.is_watched {
                    self.fetch();
                }
                let wants = self.wishes.albums;
                return self.with(art.filter(|_| wants));
            }
            Answer::Fetched(Ok(Some((album, film)))) => {
                self.remember(store, |find| {
                    (find.looked, find.film) = (true, Some(album));
                });
                self.show(Moving::Online, film);
            }
            Answer::Fetched(Ok(None)) => self.nothing(store),
            // No connection, or the shop wants to be left alone: next time.
            Answer::Albums(Err(_)) | Answer::Fetched(Err(_)) => {
                self.is_waiting = false;
                if self.view == Moving::Looking {
                    self.view = Moving::None;
                }
            }
        }
        None
    }

    fn show(&mut self, what: Moving, film: Film) {
        self.view = what;
        self.projector.show(Some(film));
    }

    /// The current song with another cover, unless what it has is one already.
    fn with(&self, art: Option<Art>) -> Option<Arc<Track>> {
        let song = self.song.as_ref()?;
        song.art.as_ref().filter(|art| is_scene(art))?;
        Some(Arc::new(Track {
            art: Some(art?),
            ..(**song).clone()
        }))
    }

    /// Does what the person wants for the cover of a song. A file is looked at first.
    pub(crate) fn choose(
        &mut self,
        track: Arc<Track>,
        choice: MovingChoice,
        store: &Store,
    ) -> Result<(), String> {
        match choice {
            MovingChoice::Found => {
                let is_new = self.choices.put(&track.id, None);
                self.chose(&track.id, is_new, store);
            }
            MovingChoice::Still => {
                let is_new = self.choices.put(&track.id, Some(None));
                self.chose(&track.id, is_new, store);
            }
            MovingChoice::File(file) => {
                let file = std::path::absolute(file).ok();
                let file = file.and_then(|file| file.into_os_string().into_string().ok());
                let Some(file) = file else {
                    return Err(tr!("That file has a name that cannot be kept").into());
                };
                let stop = Stop::new();
                self.choosing = Some(stop.on_drop());
                let inbox = self.inbox.clone();
                let started = self.jobs.start(move || {
                    let film = Film::read(Path::new(&file), &stop);
                    if !stop.is_stopped() {
                        let chosen = Chosen { track, file, film };
                        let _ = inbox.send(Message::Chosen(Box::new(chosen)));
                    }
                });
                started.map_err(|error| error.to_string())?;
            }
        }
        Ok(())
    }

    /// A file that was chosen is one that moves, or not: then the reason, and all stays as it was.
    pub(crate) fn chosen(&mut self, chosen: Chosen, store: &Store) -> Result<(), String> {
        self.choosing = None;
        let Chosen { track, file, film } = chosen;
        film.map_err(|error| tr!("The cover stays as it is: {error}", error))?;
        let is_new = self.choices.put(&track.id, Some(Some(file)));
        self.chose(&track.id, is_new, store);
        Ok(())
    }

    fn chose(&mut self, id: &TrackId, is_new: bool, store: &Store) {
        if is_new {
            store.save_films(&self.choices.rows());
        }
        self.is_stale |= self.song.as_ref().is_some_and(|song| song.id == *id);
    }
}

/// Whether a picture is one out of a music video.
pub(crate) fn is_scene(art: &Art) -> bool {
    let hosts = ["https://i.ytimg.com/", "https://img.youtube.com/"];
    hosts.iter().any(|host| art.0.starts_with(host))
}

/// What the film of an album is kept as.
fn name(album: u64) -> String {
    format!("film of album {album}")
}

/// A film from the disk. One that turns out to be bad is removed.
fn kept(cache: &DiskCache, album: u64, stop: &Stop) -> Result<Film, Unusable> {
    let name = name(album);
    let path = cache.get(&name).ok_or(Unusable::Gone)?;
    let film = Film::read(&path, stop);
    if film.is_err() && !stop.is_stopped() {
        cache.forget(&name);
    }
    film
}

/// The first film that one of some albums has.
fn film(
    shop: &Shop,
    cache: &DiskCache,
    albums: &[Album],
    stop: &Stop,
    cancel: &Cancel,
) -> Result<Option<(u64, Film)>, Error> {
    for album in albums {
        if let Ok(film) = kept(cache, album.id, stop) {
            return Ok(Some((album.id, film)));
        }
        let Some(url) = shop.film(album, cancel)? else {
            continue;
        };
        let part = cache.part();
        let done = shop.download(&url, &part, cancel);
        if done.is_err() || cache.keep(&name(album.id), &part).is_err() {
            std::fs::remove_file(&part).ok();
        }
        done?;
        if let Ok(film) = kept(cache, album.id, stop) {
            return Ok(Some((album.id, film)));
        }
    }
    Ok(None)
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.unwrap_or_default().as_secs()
}
