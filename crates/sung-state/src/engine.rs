//! The handle the interface holds, and the thread behind it.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use sung_audio::{Audio, Output, Speakers, Spectrum};
use sung_catalog::{Catalog, Config};
use sung_covers::Places;
use sung_lyrics::Lrclib;
use sung_model::{Bands, Command, Frame, Showing, Snapshot};
use sung_net::{Cancel, Client};
use sung_process::Stop;
use sung_store::{Dirs, Place, Secrets, Sight, Store, StoreError};

use crate::art;
use crate::blending::Blends;
use crate::cider::Cider;
use crate::colours::Written;
use crate::cookies::Cookies;
use crate::core::{Core, Crew, Message};
use crate::errands::Errands;
use crate::facts::{Facts, Sources};
use crate::fetch::Songs;
use crate::films::{Films, Seat};
use crate::follows::Follows;
use crate::levels::Levels;
use crate::listens::Listens;
use crate::local::Local;
use crate::pages::{self, Pages};
use crate::palette::Palette;
use crate::player::Player;
use crate::radio::Radio;
use crate::renew::{self, Libraries, Renewal};
use crate::server::Server;
use crate::stages::stage;
use crate::videos::{self, Videos};
use crate::words::Words;
use crate::{Artwork, Paths};

/// What servers see of us. Requests for songs carry what yt-dlp asks for instead.
const USER_AGENT: &str = if cfg!(windows) {
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64)"
} else if cfg!(target_os = "macos") {
    // What every browser says there, whatever the processor.
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)"
} else {
    "Mozilla/5.0 (X11; Linux x86_64)"
};

/// Why the engine did not start.
#[derive(Debug, thiserror::Error)]
pub enum StartError {
    /// The library or the settings cannot be opened.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// A directory cannot be made or a thread not started.
    #[error("{0}")]
    System(#[from] std::io::Error),
}

/// What the engine works with. [`Parts::installed`] is the real thing; tests bring their own.
#[derive(Clone, Debug)]
pub struct Parts<O> {
    /// Where the sound goes.
    pub output: O,
    /// The Python that runs the catalogue's helper.
    pub python: PathBuf,
    /// Where that Python looks for modules first.
    pub modules: Option<PathBuf>,
    /// Where newer editions of the libraries it needs are looked up, usually Python's index.
    pub index: String,
    /// Where the online catalogue is asked directly. Without it only its helper answers.
    pub site: Option<String>,
    /// Where most of its pictures are. A search greets it before there is any to ask for.
    pub pictures: Option<String>,
    /// Where the catalogue asks for sound itself before it runs a program for that, if anywhere.
    pub sound_site: Option<String>,
    /// Another address for lrclib.net.
    pub lyrics_site: Option<String>,
    /// Where the shop is that has the covers of albums.
    pub shop: Places,
    /// How long the catalogue's helper is kept without a question.
    pub helper_idle: Duration,
    /// How old Home may get before it is fetched again.
    pub home_age: Duration,
}

impl Parts<Speakers> {
    /// The computer's speakers, and the Python there is, which needs `ytmusicapi` and `yt-dlp`.
    pub fn installed() -> Self {
        Self {
            output: Speakers,
            python: sung_process::python(),
            modules: None,
            index: renew::INDEX.to_owned(),
            site: Some(sung_catalog::SITE.to_owned()),
            pictures: Some(sung_catalog::PICTURES.to_owned()),
            sound_site: Some(sung_catalog::SOUND_SITE.to_owned()),
            lyrics_site: None,
            shop: Places::default(),
            helper_idle: sung_catalog::IDLE,
            home_age: pages::HOME_AGE,
        }
    }
}

impl<O> Parts<O> {
    /// The same with the sound going somewhere else.
    pub fn with_output<P>(self, output: P) -> Parts<P> {
        Parts {
            output,
            python: self.python,
            modules: self.modules,
            index: self.index,
            site: self.site,
            pictures: self.pictures,
            sound_site: self.sound_site,
            lyrics_site: self.lyrics_site,
            shop: self.shop,
            helper_idle: self.helper_idle,
            home_age: self.home_age,
        }
    }
}

/// The engine. Clones are handles to the same one; dropping the last stops the music, saves,
/// gives up on whatever server or helper program has not answered, and joins the engine's
/// threads. That takes a moment and never a second.
#[derive(Clone, Debug)]
pub struct Engine(Arc<Inner>);

#[derive(Debug)]
struct Inner {
    inbox: Sender<Message>,
    view: Arc<Mutex<Snapshot>>,
    art: Artwork,
    spectrum: Spectrum,
    films: Seat,
    videos: videos::Seat,
    /// How the last window was drawn.
    sight: Option<Sight>,
    /// Where it was.
    place: Option<Place>,
    /// Ends requests for pictures, which run on the interface's threads.
    pictures: Cancel,
    /// Ends the programs that make some.
    makers: Stop,
    /// Empty once the engine has ended.
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Engine {
    /// Opens the library and starts. The first snapshot already holds the settings, the library
    /// and the queue, so this reads the disk once.
    ///
    /// `changed` runs on the engine's thread with every new snapshot, once it is in place. It
    /// should only pass it on or wake somebody. It must not hold an `Engine`, or neither is ever
    /// dropped.
    pub fn start(
        paths: Paths,
        changed: impl Fn(&Snapshot) + Send + Sync + 'static,
    ) -> Result<Self, StartError> {
        Self::start_with(paths, Parts::installed(), changed)
    }

    /// Starts with other parts than the installed ones.
    pub fn start_with(
        paths: Paths,
        parts: Parts<impl Output + 'static>,
        changed: impl Fn(&Snapshot) + Send + Sync + 'static,
    ) -> Result<Self, StartError> {
        let (inbox, messages) = channel();
        let client = Client::new(USER_AGENT);
        let cancel = Cancel::new();
        let stop = Stop::new();
        let palette = paths.palette();
        let written = Written::new(&paths.config);
        let dirs = Dirs {
            old: paths.old_library(),
            config: paths.config,
            data: paths.data,
        };
        let secrets = Secrets::under(&dirs.data);
        let server = Server::new(secrets.clone(), client.clone(), inbox.clone());
        let art = Artwork::open(
            Client::keeping(USER_AGENT, art::PICTURES, art::IDLE),
            parts.pictures,
            server.connection(),
            paths.cache.join("art"),
            cancel.clone(),
            stop.clone(),
        )?;
        let covers = dirs.covers();
        let from_store = inbox.clone();
        let (store, mut saved) = Store::open(&dirs, move |event| {
            // The engine thread drops the store, so it is there as long as the store is.
            let _ = from_store.send(Message::Store(event));
        })?;
        let fetched = dirs.data.join("modules");
        let libraries = Libraries {
            python: parts.python,
            modules: parts.modules,
            renewed: renew::latest(&fetched),
        };
        let catalog = Arc::new(Catalog::new(Config {
            client: client.clone(),
            sound_site: parts.sound_site,
            python: libraries.python.clone(),
            directory: paths.cache.join("helper"),
            modules: libraries.modules.clone(),
            renewed: libraries.renewed.clone(),
            idle: parts.helper_idle,
            site: parts.site,
        })?);
        let from_audio = inbox.clone();
        let audio = Audio::start(parts.output, move |event| {
            let _ = from_audio.send(Message::Sound(event));
        })?;
        let spectrum = audio.spectrum();
        let songs = Songs::open(
            Arc::clone(&catalog),
            server.connection(),
            client.clone(),
            paths.cache.join("songs"),
            u64::from(saved.settings.kept_songs) << 20,
            inbox.clone(),
        )?;
        let store = Arc::new(store);
        let trims = std::mem::take(&mut saved.trims);
        let levels = Levels::new(Arc::clone(&store), inbox.clone(), trims);
        let blends = Blends::new(Arc::clone(&store), inbox.clone());
        let films = Films::open(
            client.clone(),
            parts.shop,
            paths.cache.join("films"),
            std::mem::take(&mut saved.films),
            std::mem::take(&mut saved.finds),
            inbox.clone(),
        )?;
        let seat = films.seat();
        let videos = Videos::new(Arc::clone(&catalog), client.clone(), inbox.clone());
        let video_seat = videos.seat();
        let cider = Cider::new(secrets.clone(), client.clone(), inbox.clone());
        let listens = std::mem::take(&mut saved.listens);
        let cookies = Cookies::new(secrets.clone(), Arc::clone(&catalog));
        let listens = Listens::new(secrets, client.clone(), listens, inbox.clone());
        let lrclib = match parts.lyrics_site {
            Some(site) => Lrclib::at(client.clone(), &site),
            None => Lrclib::new(client.clone()),
        };
        let lrclib = Arc::new(lrclib);
        let pages = Pages::new(
            Arc::clone(&catalog),
            cider.connection(),
            server.connection(),
            Arc::clone(&store),
            inbox.clone(),
            parts.home_age,
        );
        let sources = Sources {
            store: Arc::clone(&store),
            songs: Arc::clone(songs.cache()),
            pictures: Arc::clone(art.cache()),
            films: Arc::clone(films.cache()),
            server: server.connection(),
            lrclib: Arc::clone(&lrclib),
            libraries: libraries.clone(),
        };
        let renewal = Renewal::new(
            fetched,
            parts.index,
            libraries,
            Arc::clone(&catalog),
            client,
            inbox.clone(),
        );
        let words = Words::new(
            Arc::clone(&catalog),
            lrclib,
            server.connection(),
            inbox.clone(),
        );
        let crew = Crew {
            player: Player::new(audio, songs, levels, blends, inbox.clone()),
            cider,
            server,
            listens,
            cookies,
            pages,
            follows: Follows::new(
                std::mem::take(&mut saved.follows),
                Arc::clone(&catalog),
                inbox.clone(),
            ),
            words,
            radio: Radio::new(catalog, inbox.clone()),
            facts: Facts::new(sources, inbox.clone()),
            errands: Errands::new(covers, inbox.clone()),
            renewal,
            local: Local::new(
                Arc::clone(&store),
                inbox.clone(),
                &saved.files,
                saved.settings.watch_folders,
            ),
            films,
            videos,
            palette: Palette::new(palette, written, inbox.clone()),
            art: art.clone(),
        };
        let (sight, place) = (saved.sight, saved.place);
        let core = Core::new(store, saved, crew);
        stage(|| "engine ready".to_owned());
        let view = Arc::new(Mutex::new(core.view().clone()));
        let shown = Arc::clone(&view);
        let thread = std::thread::Builder::new()
            .name("engine".into())
            .spawn(move || run(core, &messages, &shown, &changed))?;
        Ok(Self(Arc::new(Inner {
            inbox,
            view,
            art,
            spectrum,
            films: seat,
            videos: video_seat,
            sight,
            place,
            pictures: cancel,
            makers: stop,
            thread: Mutex::new(Some(thread)),
        })))
    }

    /// Asks for something. Never blocks; the answer is a later snapshot.
    pub fn send(&self, command: Command) {
        // The thread only ends when this handle is dropped, or by a panic that was reported.
        let _ = self.0.inbox.send(Message::Command(command));
    }

    /// Waits until everything that was sent so far is done and in [`Self::snapshot`], apart from
    /// what takes time itself, such as a request to a server. Not for the interface's thread. It
    /// must not be called from `changed`.
    pub fn catch_up(&self) {
        let (done, wait) = channel();
        let _ = self.0.inbox.send(Message::Mark(done));
        // An error is an engine that has ended, and that does nothing more.
        let _ = wait.recv();
    }

    /// Does what dropping the last handle does, while others are still around: for a program that
    /// is about to end without dropping anything. Returns once everything is on the disk. What is
    /// sent afterwards is ignored, and the last state stays there to be read.
    pub fn end(&self) {
        self.0.end();
    }

    /// The state of everything, as of the latest change.
    pub fn snapshot(&self) -> Snapshot {
        self.0.view.lock().clone()
    }

    /// How strong each part of the sound is now. Asking is what has it measured: when nobody asks
    /// for half a second, that ends. Zeros while nothing sounds here, as with
    /// the songs that Cider plays, and at first. Never blocks.
    pub fn bands(&self) -> Bands {
        self.0.spectrum.bands()
    }

    /// The picture that the cover of the current song shows now, if it moves; see
    /// [`Player::moving`](sung_model::Player::moving). As with [`Self::bands`], asking is what
    /// makes it move, half a second long, and from where it was. While that is
    /// [`Moving::Looking`](sung_model::Moving::Looking), asking is also what has a film fetched
    /// from the network. Never blocks.
    pub fn frame(&self) -> Option<Frame> {
        self.0.films.frame()
    }

    /// What the video of the current song shows when that is `at` this moment and goes on with `rate`
    /// seconds a second; see [`Player::video`](sung_model::Player::video). Asking is what has it
    /// looked for and fetched, and it goes on for half a second after the last time. `None` while
    /// there is no picture yet. Never blocks.
    pub fn watch(&self, at: Duration, rate: f32) -> Option<Showing> {
        self.0.videos.watch(at, rate)
    }

    /// How the last window was drawn, as this engine began. `None` if there was none.
    pub fn sight(&self) -> Option<Sight> {
        self.0.sight
    }

    /// Keeps how the window is drawn now, for the next start.
    pub fn keep_sight(&self, sight: Sight) {
        // As in `send`.
        let _ = self.0.inbox.send(Message::Sight(sight));
    }

    /// Where the last window was, as this engine began. `None` if nobody said so.
    pub fn place(&self) -> Option<Place> {
        self.0.place
    }

    /// Keeps where the window is now, for the next start.
    pub fn keep_place(&self, place: Place) {
        // As in `send`.
        let _ = self.0.inbox.send(Message::Place(place));
    }

    /// Finds pictures.
    pub fn art(&self) -> Artwork {
        self.0.art.clone()
    }
}

impl Inner {
    fn end(&self) {
        self.pictures.cancel();
        self.makers.stop();
        // Whoever comes second waits here until the first is done.
        let mut thread = self.thread.lock();
        if let Some(thread) = thread.take() {
            let _ = self.inbox.send(Message::Quit);
            let _ = thread.join();
        }
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.end();
    }
}

/// Works through messages until told to quit. A burst of them makes one snapshot.
fn run(
    mut core: Core,
    messages: &Receiver<Message>,
    shown: &Mutex<Snapshot>,
    changed: &(impl Fn(&Snapshot) + Send + Sync),
) {
    let mut marks = Vec::new();
    loop {
        let first = match core.wake_at() {
            Some(at) => match messages.recv_timeout(at.saturating_duration_since(Instant::now())) {
                Ok(message) => Some(message),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            },
            None => match messages.recv() {
                Ok(message) => Some(message),
                Err(_) => break,
            },
        };
        for message in first.into_iter().chain(messages.try_iter()) {
            match message {
                Message::Quit => return core.end(messages),
                Message::Mark(done) => marks.push(done),
                message => core.handle(message),
            }
        }
        if core.refresh() {
            // The old one is dropped after the lock is released: it may be the last owner of
            // long lists.
            let old = std::mem::replace(&mut *shown.lock(), core.view().clone());
            drop(old);
            changed(core.view());
        }
        for done in marks.drain(..) {
            let _ = done.send(());
        }
    }
    core.end(messages);
}
