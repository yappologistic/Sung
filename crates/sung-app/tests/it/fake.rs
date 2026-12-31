//! An engine that plays nothing: it shows a snapshot and writes down what it is asked.

use std::cell::{Cell, Ref, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use parking_lot::RwLock;
use sung_app::{Engine, Sight};
use sung_model::{
    Art, Bands, CollectionKind, Command, Frame, Origin, Queue, QueueItem, Showing, Snapshot, Track,
    Video,
};
use sung_testkit::{collection, covers};
use sung_ui::Fetch;

/// The address of a picture and how large it was wanted.
type Fetched = (String, u32);

/// A handle on the engine. Clones are the same engine, so a test keeps one and the window the
/// other.
#[derive(Clone)]
pub(crate) struct Fake(Rc<Inside>);

struct Inside {
    now: RefCell<Snapshot>,
    asked: RefCell<Vec<Command>>,
    drawing: Arc<AtomicUsize>,
    /// No cover comes while somebody writes to this.
    closed: Arc<RwLock<()>>,
    /// How often the sound was asked for, and what there is to hear if not a made up song.
    heard: Cell<usize>,
    sound: Cell<Option<Bands>>,
    /// How often the picture of a moving cover was asked for, and the one there is if not one of
    /// a made up film.
    filmed: Cell<u64>,
    film: RefCell<Option<Frame>>,
    /// What the video was asked for, what it shows if not a made up one, and whether that has yet to
    /// come.
    watched: RefCell<Vec<(Duration, f32)>>,
    screen: RefCell<Option<Showing>>,
    dark: Cell<bool>,
    /// The pictures that were fetched, and how large, as the threads that fetch them tell.
    fetched: RefCell<Vec<Fetched>>,
    fetch: (Sender<Fetched>, Receiver<Fetched>),
    /// How the last window was drawn, and what was kept of this one.
    sight: Cell<Option<Sight>>,
    kept: RefCell<Vec<Sight>>,
    /// Whether the computer runs on its battery.
    south: Cell<bool>,
    /// Whether a Discord application was given at the start.
    discord: Cell<bool>,
}

impl Fake {
    pub(crate) fn new(snapshot: Snapshot) -> Self {
        Self(Rc::new(Inside {
            now: RefCell::new(snapshot),
            asked: RefCell::default(),
            drawing: Arc::default(),
            closed: Arc::default(),
            heard: Cell::new(0),
            sound: Cell::default(),
            filmed: Cell::new(0),
            film: RefCell::default(),
            watched: RefCell::default(),
            screen: RefCell::default(),
            dark: Cell::new(false),
            fetched: RefCell::default(),
            fetch: channel(),
            sight: Cell::default(),
            kept: RefCell::default(),
            south: Cell::new(false),
            discord: Cell::new(false),
        }))
    }

    /// Changes what the window will see on its next frame.
    pub(crate) fn change(&self, with: impl FnOnce(&mut Snapshot)) {
        with(&mut self.0.now.borrow_mut());
    }

    /// What the window sees now.
    pub(crate) fn now(&self) -> Ref<'_, Snapshot> {
        self.0.now.borrow()
    }

    /// What was asked since the last [`forget`](Self::forget).
    pub(crate) fn asked(&self) -> Ref<'_, Vec<Command>> {
        self.0.asked.borrow()
    }

    /// How many covers are being drawn on other threads.
    pub(crate) fn drawing(&self) -> usize {
        self.0.drawing.load(Ordering::Relaxed)
    }

    /// What holds back every cover that is asked for, for as long as it is locked for writing.
    pub(crate) fn closed(&self) -> Arc<RwLock<()>> {
        Arc::clone(&self.0.closed)
    }

    /// The sound from here on.
    pub(crate) fn sounds(&self, sound: Bands) {
        self.0.sound.set(Some(sound));
    }

    /// How often the sound was asked for so far.
    pub(crate) fn heard(&self) -> usize {
        self.0.heard.get()
    }

    /// The only picture the moving cover has from here on.
    pub(crate) fn shows(&self, frame: Frame) {
        self.0.film.replace(Some(frame));
    }

    /// All that the video shows from here on, or that there is nothing yet.
    pub(crate) fn screens(&self, showing: Option<Showing>) {
        self.0.dark.set(showing.is_none());
        self.0.screen.replace(showing);
    }

    /// The moments of the song it was asked for since the last time, and how fast that went.
    pub(crate) fn watched(&self) -> Vec<(Duration, f32)> {
        self.0.watched.take()
    }

    /// How often it was asked for so far.
    pub(crate) fn filmed(&self) -> u64 {
        self.0.filmed.get()
    }

    /// The pictures that were fetched so far, and how large.
    pub(crate) fn fetched(&self) -> Vec<(String, u32)> {
        let mut fetched = self.0.fetched.borrow_mut();
        fetched.extend(self.0.fetch.1.try_iter());
        fetched.clone()
    }

    /// The last window was drawn like this.
    pub(crate) fn saw(&self, sight: Option<Sight>) {
        self.0.sight.set(sight);
    }

    /// What was kept for the next window.
    pub(crate) fn kept_sights(&self) -> Vec<Sight> {
        self.0.kept.borrow().clone()
    }

    /// Below the equator, or above it.
    pub(crate) fn go_south(&self, south: bool) {
        self.0.south.set(south);
    }

    /// The same as a start with a Discord application, which Settings notices.
    pub(crate) fn shows_discord(&self, on: bool) {
        self.0.discord.set(on);
    }

    /// Pulls the plug, or puts it back.
    pub(crate) fn unplug(&self, unplugged: bool) {
        self.change(|now| now.on_battery = unplugged);
    }

    pub(crate) fn forget(&self) {
        self.0.asked.borrow_mut().clear();
    }
}

impl Engine for Fake {
    fn send(&self, command: Command) {
        self.0.asked.borrow_mut().push(command);
    }

    fn snapshot(&self) -> Snapshot {
        self.0.now.borrow().clone()
    }

    fn fonts(&self) -> Option<Arc<[Arc<str>]>> {
        let made_up = (1..=40).map(|number| format!("Made Up {number}").into());
        let long = "A Font With A Name That Somebody Made As Long As They Could Condensed".into();
        Some(std::iter::once(long).chain(made_up).collect())
    }

    fn has_discord(&self) -> bool {
        self.0.discord.get()
    }

    fn bands(&self) -> Bands {
        let heard = self.0.heard.get() + 1;
        self.0.heard.set(heard);
        // The window asks 60 times a second.
        let at = u32::try_from(heard).unwrap_or_default();
        let made_up = || sung_testkit::bands(Duration::from_secs(1) * at / 60);
        self.0.sound.get().unwrap_or_else(made_up)
    }

    fn frame(&self) -> Option<Frame> {
        let filmed = self.0.filmed.get() + 1;
        self.0.filmed.set(filmed);
        let there = self.0.now.borrow().player.moving.is_there();
        // Asked 60 times a second, it shows 30 pictures.
        let made_up = || sung_testkit::frame(filmed / 2);
        there.then(|| self.0.film.borrow().clone().unwrap_or_else(made_up))
    }

    fn watch(&self, at: Duration, rate: f32) -> Option<Showing> {
        self.0.watched.borrow_mut().push((at, rate));
        let there = self.0.now.borrow().player.video == Video::There && !self.0.dark.get();
        let made_up = || sung_testkit::showing(at);
        there.then(|| self.0.screen.borrow().clone().unwrap_or_else(made_up))
    }

    fn is_north(&self) -> bool {
        !self.0.south.get()
    }

    fn sight(&self) -> Option<Sight> {
        self.0.sight.get()
    }

    fn keep_sight(&self, sight: Sight) {
        self.0.kept.borrow_mut().push(sight);
    }

    fn pictures(&self) -> Fetch {
        let (drawing, fetched) = (Arc::clone(&self.0.drawing), self.0.fetch.0.clone());
        let closed = Arc::clone(&self.0.closed);
        Arc::new(move |address, pixels, most| {
            drawing.fetch_add(1, Ordering::Relaxed);
            // A test may be over before its last picture is there.
            let _ = fetched.send((address.to_owned(), pixels));
            drop(closed.read());
            // A server has nothing larger than this.
            let side = u16::try_from(pixels).unwrap_or(u16::MAX).min(800);
            let art = Art(address.into());
            // A file of the person's own is named after the design in it.
            let name = art.own_file().and_then(|file| file.file_name()?.to_str());
            let art = name.map_or_else(|| art.clone(), |name| Art(name.into()));
            let bytes = covers::bytes(&art, side);
            drawing.fetch_sub(1, Ordering::Relaxed);
            let bytes = bytes.ok_or("no such picture")?;
            if bytes.len() > most {
                return Err("too large".into());
            }
            Ok(bytes)
        })
    }
}

/// A library that took years: as much of everything else as there are songs in
/// `State::Large`.
pub(crate) fn grow(now: &mut Snapshot) {
    let many = |kind, count| (0..count).map(|n| collection(kind, n)).collect();
    let library = Arc::make_mut(&mut now.library);
    library.albums = many(CollectionKind::Album, 2_000);
    library.artists = many(CollectionKind::Artist, 1_000);
    library.playlists = many(CollectionKind::Playlist, 400);
    let item = |(key, track): (u64, &Arc<Track>)| QueueItem {
        key,
        track: Arc::clone(track),
        origin: Origin::Collection,
    };
    let items = (1..)
        .zip(library.liked.iter().take(5_000))
        .map(item)
        .collect();
    let current = Some(0);
    now.queue = Arc::new(Queue { items, current });
}
