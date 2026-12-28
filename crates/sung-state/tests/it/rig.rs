//! An engine with an invented catalogue, and somebody who listens to it.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use parking_lot::{Mutex, MutexGuard};
use sung_audio::Tape;
use sung_model::{
    AlbumRef, ArtistRef, CollectionId, CollectionKind, Command, Origin, Setting, Snapshot, Source,
    Status, Track, TrackId,
};
use sung_state::{Engine, Parts, Paths, Places};
use sung_store::{Dirs, Store, StoreError};

use crate::server::{Requests, serve, song};

/// Longer than anything here takes, also on a busy machine.
pub(crate) const PATIENCE: Duration = Duration::from_secs(30);

pub(crate) struct Rig {
    /// `None` while it is closed.
    engine: Option<Engine>,
    pub(crate) home: PathBuf,
    pub(crate) requests: Requests,
    pub(crate) listener: Listener,
    changes: Receiver<()>,
    /// Whoever holds this stops the engine at its next snapshot, as a busy machine may.
    pub(crate) hold: Arc<Mutex<()>>,
    /// Every status there was, without repeats.
    statuses: Arc<Mutex<Vec<Status>>>,
    _directory: tempfile::TempDir,
    /// The address of the invented site.
    pub(crate) server: String,
}

impl Rig {
    /// An engine with an empty library. It does not go on by itself at the end of the queue.
    pub(crate) fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        // The one name that the engine gives it too, whatever the system calls it.
        let home = sung_files::plain_name(directory.path());
        let (server, requests) = serve();
        copy(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/modules"),
            &home.join("modules"),
        );
        fs::write(home.join("modules/address"), &server).unwrap();
        let mut rig = Self {
            engine: None,
            home,
            requests,
            listener: Listener::new(),
            changes: channel().1,
            hold: Arc::default(),
            statuses: Arc::default(),
            _directory: directory,
            server,
        };
        rig.open();
        rig.send(Command::Set(Setting::Autoplay(false)));
        // Songs are compared with their files. The tests about loudness turn it on.
        rig.send(Command::Set(Setting::EvenLoudness(false)));
        rig
    }

    pub(crate) fn paths(&self) -> Paths {
        Paths::under(&self.home)
    }

    pub(crate) fn parts(&self) -> Parts<Tape> {
        Parts {
            output: self.listener.tape.clone(),
            python: sung_process::python(),
            modules: Some(self.home.join("modules")),
            index: format!("{}/index", self.server),
            site: None,
            pictures: Some(self.server.clone()),
            sound_site: None,
            lyrics_site: Some(self.server.clone()),
            shop: Places {
                search: format!("{}/shop", self.server),
                pages: format!("{}/shop", self.server),
                films: format!("{}/shop/films", self.server),
            },
            helper_idle: Duration::from_mins(5),
            home_age: Duration::from_mins(30),
        }
    }

    /// Starts the engine, as when the app is opened.
    pub(crate) fn open(&mut self) {
        self.start(self.parts());
    }

    fn start(&mut self, parts: Parts<Tape>) {
        let (changed, changes) = channel();
        self.changes = changes;
        let hold = Arc::clone(&self.hold);
        let statuses = Arc::clone(&self.statuses);
        let engine = Engine::start_with(self.paths(), parts, move |now| {
            note(&statuses, now);
            changed.send(()).ok();
            drop(hold.lock());
        });
        // Nothing was asked for yet, so this is what the app opens with.
        let engine = engine.unwrap();
        note(&self.statuses, &engine.snapshot());
        self.engine = Some(engine);
    }

    /// Closes the app and opens it with other parts.
    pub(crate) fn open_with(&mut self, change: impl FnOnce(&mut Parts<Tape>)) {
        self.close();
        let mut parts = self.parts();
        change(&mut parts);
        self.start(parts);
    }

    /// Drops the engine, as when the app is closed.
    pub(crate) fn close(&mut self) {
        self.engine = None;
    }

    pub(crate) fn engine(&self) -> &Engine {
        self.engine.as_ref().unwrap()
    }

    pub(crate) fn send(&self, command: Command) {
        self.engine().send(command);
    }

    /// Forgets what was asked for, told and shown up to now, for tests that measure memory.
    pub(crate) fn forget_everything(&self) {
        *self.requests.lock() = Vec::new();
        *self.statuses.lock() = Vec::new();
        self.changes.try_iter().for_each(drop);
    }

    pub(crate) fn statuses(&self) -> Vec<Status> {
        self.statuses.lock().clone()
    }

    pub(crate) fn now(&self) -> Snapshot {
        self.engine().snapshot()
    }

    /// Waits for a snapshot like this. Sound goes on only meanwhile, and only once what was sent
    /// before is done: however slow the machine is, no command comes later in a song than the
    /// test means it to.
    #[track_caller]
    pub(crate) fn until(&mut self, wanted: impl Fn(&Snapshot) -> bool) -> Snapshot {
        let begin = Instant::now();
        let mut seen = Vec::new();
        loop {
            // Also of what was heard since the last look. Else a song may begin and end while the
            // engine is held up, and one snapshot is made of both.
            self.engine().catch_up();
            let now = self.now();
            seen.push(format!("{:?} {}", now.player.status, current(&now)));
            seen.dedup();
            if wanted(&now) {
                self.listener.grant(Duration::ZERO);
                return now;
            }
            assert!(
                begin.elapsed() < PATIENCE,
                "never came, after {seen:?}. {:?} {:?} {:?}",
                now.player,
                now.notices,
                self.requests
            );
            // The position changes without a new snapshot, so this also looks now and then.
            let look = Duration::from_millis(20);
            self.listener.grant(2 * look);
            let change = self.changes.recv_timeout(look);
            assert_ne!(change, Err(RecvTimeoutError::Disconnected), "it is gone");
        }
    }

    /// Lets sound go on for as long as this, once what was sent before is done.
    pub(crate) fn pass(&self, time: Duration) {
        self.engine().catch_up();
        self.listener.grant(time + PATIENCE);
        thread::sleep(time);
        self.listener.grant(Duration::ZERO);
    }

    /// Goes from one snapshot to the next without missing any, and sends a command at the first one
    /// like this: for what is only so for a moment.
    #[track_caller]
    pub(crate) fn at_once(&self, wanted: impl Fn(&Snapshot) -> bool, command: Command) {
        let mut hold = self.hold.lock();
        let begin = Instant::now();
        self.listener.grant(2 * PATIENCE);
        while !wanted(&self.now()) {
            assert!(begin.elapsed() < PATIENCE, "never came. {:?}", self.now());
            // It lets the engine go if that waits already, and it may be a moment before that.
            MutexGuard::bump(&mut hold);
            self.changes.recv_timeout(Duration::from_millis(5)).ok();
        }
        self.listener.grant(Duration::ZERO);
        self.send(command);
    }

    /// Waits until the library holds something. No sound goes on meanwhile.
    #[track_caller]
    pub(crate) fn until_kept<T>(&self, what: impl Fn(&Store) -> Result<Option<T>, StoreError>) {
        let paths = self.paths();
        let dirs = Dirs {
            old: None,
            config: paths.config,
            data: paths.data,
        };
        let (store, _) = Store::open(&dirs, |_| {}).unwrap();
        let begin = Instant::now();
        while what(&store).unwrap().is_none() {
            assert!(begin.elapsed() < PATIENCE, "never kept");
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[track_caller]
    pub(crate) fn until_playing(&mut self, id: &str) -> Snapshot {
        self.until(|now| now.player.status == Status::Playing && current(now) == id)
    }

    /// Plays songs from the first on, as when a row of a list is clicked.
    pub(crate) fn play(&self, ids: &[&str]) {
        self.play_from(ids, 0);
    }

    pub(crate) fn play_from(&self, ids: &[&str], start: usize) {
        self.play_tracks_from(ids.iter().map(|id| track(id)).collect(), start);
    }

    pub(crate) fn play_tracks(&self, tracks: Vec<Arc<Track>>) {
        self.play_tracks_from(tracks, 0);
    }

    fn play_tracks_from(&self, tracks: Vec<Arc<Track>>, start: usize) {
        self.send(Command::Play {
            tracks,
            start,
            origin: Origin::Collection,
        });
    }

    /// The songs that were downloaded, in order, whether or not that worked.
    pub(crate) fn downloads(&self) -> Vec<String> {
        let requests = self.requests.lock();
        let others = ["/api", "/shop", "/watch", "/youtubei"];
        let songs = requests
            .iter()
            .filter(|path| !others.iter().any(|other| path.starts_with(other)));
        songs.cloned().collect()
    }

    /// What the shop was asked, in order.
    pub(crate) fn shopping(&self) -> Vec<String> {
        let requests = self.requests.lock();
        let asked = requests
            .iter()
            .filter_map(|path| path.strip_prefix("/shop/"));
        asked.map(ToOwned::to_owned).collect()
    }
}

/// Keeps the status of a snapshot if it is another than the last.
fn note(statuses: &Mutex<Vec<Status>>, now: &Snapshot) {
    let mut statuses = statuses.lock();
    if statuses.last() != Some(&now.player.status) {
        statuses.push(now.player.status.clone());
    }
}

/// The id of the current song.
pub(crate) fn current(now: &Snapshot) -> &str {
    now.player.track.as_ref().map_or("", |track| &*track.id.0)
}

/// The ids of the queue.
pub(crate) fn queued(now: &Snapshot) -> Vec<&str> {
    now.queue
        .items
        .iter()
        .map(|item| &*item.track.id.0)
        .collect()
}

pub(crate) fn texts(now: &Snapshot) -> Vec<&str> {
    now.notices.iter().map(|notice| &*notice.text).collect()
}

pub(crate) fn position(now: &Snapshot) -> Duration {
    let length = now.player.track.as_ref().and_then(|track| track.duration);
    now.player.clock.position(Instant::now(), length)
}

/// A song as the invented catalogue would name it.
pub(crate) fn track(id: &str) -> Arc<Track> {
    track_of(id, "Album")
}

pub(crate) fn track_of(id: &str, album: &str) -> Arc<Track> {
    let seconds = if id.starts_with("long") { 30 } else { 3 };
    // Made before anybody asks for it: an answer that takes long is asked for again.
    song(seconds);
    let mut title = id.to_owned();
    title[..1].make_ascii_uppercase();
    Arc::new(Track {
        id: TrackId(id.into()),
        source: Source::YouTube,
        remote: id.into(),
        title: title.into(),
        artists: vec![ArtistRef {
            name: "Tester".into(),
            id: Some("UCtester".into()),
        }],
        album: Some(AlbumRef {
            title: album.into(),
            id: None,
        }),
        duration: Some(Duration::from_secs(seconds)),
        art: None,
        explicit: false,
    })
}

pub(crate) fn album(id: &str) -> CollectionId {
    CollectionId {
        kind: CollectionKind::Album,
        id: id.into(),
    }
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let target = to.join(path.file_name().unwrap());
        if path.is_dir() {
            if !path.ends_with("__pycache__") {
                copy(&path, &target);
            }
        } else {
            fs::copy(&path, &target).unwrap();
        }
    }
}

/// The samples of a "tone".
pub(crate) const TONE: usize = 3 * 48_000;

/// A thread that takes sound from the engine as a device would, only faster if told so, and only
/// as much as it was granted: between two waits of a test no time passes in a song.
pub(crate) struct Listener {
    pub(crate) tape: Tape,
    /// The left channel of everything heard while something was asked to sound.
    heard: Arc<Mutex<Vec<f32>>>,
    speed: Arc<AtomicU32>,
    /// The most samples to remember.
    most: Arc<AtomicUsize>,
    /// Up to this sample a tone is listened to no further than half until the next one is there.
    gapless: Arc<AtomicUsize>,
    /// How many more pieces it may take. `None` is as many as it can.
    granted: Arc<Mutex<Option<u32>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

/// How long a piece of sound is.
const PIECE: Duration = Duration::from_millis(10);

impl Listener {
    pub(crate) fn new() -> Self {
        let tape = Tape::default();
        let heard = Arc::new(Mutex::new(Vec::new()));
        let speed = Arc::new(AtomicU32::new(4));
        // Two minutes are more than any test looks at.
        let most = Arc::new(AtomicUsize::new(120 * 48_000));
        let gapless = Arc::default();
        let stop = Arc::new(AtomicBool::new(false));
        let granted = Arc::new(Mutex::new(Some(0)));
        let thread = {
            let granted = Arc::clone(&granted);
            let gapless: Arc<AtomicUsize> = Arc::clone(&gapless);
            let (tape, heard) = (tape.clone(), Arc::clone(&heard));
            let (speed, stop) = (Arc::clone(&speed), Arc::clone(&stop));
            let most = Arc::clone(&most);
            thread::spawn(move || {
                let mut next = Instant::now();
                let mut stands_still = false;
                // Samples since the first that was not silent.
                let mut part = 0;
                while !stop.load(Ordering::Relaxed) {
                    if *granted.lock() == Some(0) {
                        thread::park_timeout(Duration::from_millis(1));
                        next = Instant::now();
                        continue;
                    }
                    // Several times faster than a person it may overtake the decoder. One that
                    // stands still for a while is part of a test, and then time goes on.
                    let begin = Instant::now();
                    while !tape.reaches(480) && !stands_still {
                        thread::sleep(Duration::from_millis(1));
                        next = Instant::now();
                        stands_still = begin.elapsed() > Duration::from_secs(3);
                    }
                    stands_still &= !tape.reaches(480);
                    // Where songs are to follow each other, the fetching of the next one is not
                    // what is tested. It begins when this one does.
                    while part % TONE >= TONE / 2
                        && part < gapless.load(Ordering::Relaxed)
                        && !tape.is_followed()
                        && !stop.load(Ordering::Relaxed)
                    {
                        thread::sleep(Duration::from_millis(1));
                        next = Instant::now();
                    }
                    // It is held until the piece is taken, so whoever takes the rest away knows
                    // that nothing more comes.
                    let mut granted = granted.lock();
                    match &mut *granted {
                        Some(0) => continue,
                        Some(left) => *left -= 1,
                        None => {}
                    }
                    let sound = tape.pull(480);
                    if part > 0 || sound.iter().any(|sample| *sample != 0.0) {
                        part += sound.len() / 2;
                    }
                    let mut heard = heard.lock();
                    if heard.len() < most.load(Ordering::Relaxed) {
                        heard.extend(sound.iter().step_by(2));
                    }
                    drop((heard, granted));
                    next += PIECE / speed.load(Ordering::Relaxed);
                    thread::park_timeout(next.saturating_duration_since(Instant::now()));
                }
            })
        };
        Self {
            tape,
            heard,
            speed,
            most,
            gapless,
            granted,
            stop,
            thread: Some(thread),
        }
    }

    /// Lets it listen for this long from now on, at its speed. Afterwards no time passes.
    fn grant(&self, time: Duration) {
        if let Some(left) = &mut *self.granted.lock() {
            let heard = time * self.speed.load(Ordering::Relaxed);
            *left = u32::try_from(heard.as_millis().div_ceil(PIECE.as_millis())).unwrap();
        }
    }

    /// Lets it listen all the time, for tests that press buttons whatever plays.
    pub(crate) fn let_run(&self) {
        *self.granted.lock() = None;
    }

    /// How many times faster than a person this listens.
    pub(crate) fn set_speed(&self, times: u32) {
        self.speed.store(times, Ordering::Relaxed);
    }

    /// Waits in the middle of each of the first `joins` tones until the next one could follow.
    pub(crate) fn expect_joins(&self, joins: usize) {
        self.gapless
            .store(joins.saturating_mul(TONE), Ordering::Relaxed);
    }

    /// Listens without remembering, for tests that measure memory.
    pub(crate) fn forget_everything(&self) {
        self.most.store(0, Ordering::Relaxed);
        *self.heard.lock() = Vec::new();
    }

    pub(crate) fn clear(&self) {
        self.heard.lock().clear();
    }

    /// Everything so far, silence included.
    pub(crate) fn heard(&self) -> Arc<Mutex<Vec<f32>>> {
        Arc::clone(&self.heard)
    }

    /// The sound from its first to its last sample that is not silent.
    pub(crate) fn sound(&self) -> Vec<f32> {
        let heard = self.heard.lock();
        let loud = |sample: &f32| *sample != 0.0;
        let (Some(from), Some(to)) = (heard.iter().position(loud), heard.iter().rposition(loud))
        else {
            return Vec::new();
        };
        heard[from..=to].to_vec()
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            thread.join().ok();
        }
    }
}

/// Takes files away or moves them. Windows lets nobody do that as long as a decoder reads one.
pub(crate) fn once_let_go(mut act: impl FnMut() -> std::io::Result<()>) {
    let begin = Instant::now();
    while let Err(error) = act() {
        assert!(cfg!(windows) && begin.elapsed() < PATIENCE, "{error}");
        thread::sleep(Duration::from_millis(20));
    }
}
