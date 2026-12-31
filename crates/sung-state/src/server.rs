//! The person's music server: what is kept about it, how it is doing, and changes to what it
//! holds.
//!
//! Changes are made one after the other on a thread of their own. Two that were made at once would
//! arrive in either order, and a song that was liked and not liked again would stay liked.

use std::collections::{HashSet, VecDeque};
use std::io;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, TrySendError, channel};
use std::thread::{Builder, JoinHandle};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sung_language::tr;
use sung_model::{
    Collection, CollectionId, Link, Problem, Secret, Server as View, Source, Track, TrackId,
};
use sung_net::{Cancel, CancelOnDrop, Client};
use sung_server::{
    About, Account, Added, Change, Connection, KeptQueue, Key, Report, Reports, Trouble, address,
};
use sung_store::Secrets;

use crate::core::Message;
use crate::jobs::Jobs;

/// The name of its file among the secrets.
const NAME: &str = "server";
/// How soon a server that was not there is looked for again when a page is opened.
const AGAIN: Duration = Duration::from_secs(20);
/// How soon it is looked for by itself. Sung may have started with the computer, before there was a
/// network or before the server was up.
const FIRST: Duration = Duration::from_secs(2);
/// That doubles each time, up to this.
const SELDOM: Duration = Duration::from_mins(5);
/// The most changes that wait for a slow server.
const WAITING: usize = 64;
/// How long the end of the program waits for a change that was made just before.
const GOODBYE: Duration = Duration::from_millis(300);
/// It asks and waits.
const STACK: usize = 512 * 1024;

/// What comes back from the threads here.
#[derive(Debug)]
pub(crate) enum Event {
    /// How the connection is doing.
    Link(Link),
    /// The attempt with this number to sign in with what was typed.
    SignedIn(u64, Result<Account, Trouble>),
    /// What the server holds, to the question with this number.
    About(u64, Result<About, Trouble>),
    /// A change was made, or not.
    Done(Done),
}

/// What came of a change.
#[derive(Debug)]
pub(crate) struct Done {
    pub(crate) work: Work,
    pub(crate) answer: Result<Added, Trouble>,
    /// So many of the songs were liked before it stopped.
    pub(crate) liked: usize,
    /// The queue that was asked for, if one is kept there.
    pub(crate) queue: Option<KeptQueue>,
    /// The playlists after it, if it was about them.
    pub(crate) playlists: Option<Vec<Collection>>,
}

/// Something to do on the server.
#[derive(Debug)]
pub(crate) enum Work {
    /// Like songs or not.
    Like {
        /// Which of the changes to likes it is.
        number: u64,
        tracks: Vec<Arc<Track>>,
        liked: bool,
    },
    /// Rate one.
    Rate(Arc<Track>, u8),
    /// Make a playlist.
    Create {
        title: Arc<str>,
        tracks: Vec<Arc<Track>>,
    },
    /// Change one, which has this title.
    Change {
        id: CollectionId,
        title: Arc<str>,
        change: Change,
    },
    /// Keep the queue there.
    SendQueue(KeptQueue),
    /// Say which one is there.
    TakeQueue,
}

/// The file. It has no `Debug`, because of what lets us in.
#[derive(Clone, Serialize, Deserialize)]
struct Kept {
    source: Source,
    address: String,
    user: String,
    /// The password, or the token that Jellyfin gave for it.
    secret: String,
    /// What Jellyfin calls the person. It says that `secret` is a token.
    #[serde(default)]
    person: Option<String>,
    #[serde(default)]
    device: String,
    /// The part of the music that is shown.
    #[serde(default)]
    folder: Option<String>,
}

impl Kept {
    fn new(account: &Account, folder: Option<String>) -> Self {
        let (secret, person) = match &account.key {
            Key::Password(password) => (password, None),
            Key::Token { token, person } => (token, Some(person.to_string())),
        };
        Self {
            source: account.source,
            address: account.address.to_string(),
            user: account.user.to_string(),
            secret: secret.reveal().to_owned(),
            person,
            device: account.device.to_string(),
            folder,
        }
    }

    fn account(&self) -> Account {
        let secret = Secret::new(&self.secret);
        Account {
            source: self.source,
            address: self.address.as_str().into(),
            user: self.user.as_str().into(),
            key: match &self.person {
                None => Key::Password(secret),
                Some(person) => Key::Token {
                    token: secret,
                    person: person.as_str().into(),
                },
            },
            device: self.device.as_str().into(),
        }
    }

    fn is_at(&self, source: Source, address: &str, user: &str) -> bool {
        self.source == source && self.address == address && self.user == user
    }
}

pub(crate) struct Server {
    secrets: Secrets,
    kept: Option<Kept>,
    connection: Connection,
    inbox: Sender<Message>,
    view: View,
    /// The songs that are liked there as far as it was said, without what is still on its way.
    liked: Arc<HashSet<TrackId>>,
    /// Songs that are to be liked or not, in order and with a number for each time, until the
    /// server has done it.
    liking: VecDeque<(u64, Vec<Arc<Track>>, bool)>,
    /// The view is about what was typed last, which did not let us in, or not yet. The server from
    /// before works on until then.
    is_typed: bool,
    last_number: u64,
    /// The attempt to sign in that is under way.
    attempt: Option<(u64, CancelOnDrop)>,
    /// The question about what it holds that is under way.
    asked: Option<(u64, CancelOnDrop)>,
    /// Somebody connects.
    reaching: Option<CancelOnDrop>,
    /// When it was looked for last.
    tried: Instant,
    /// When it is looked for by itself, while it is not there, and how long after that once more.
    again: Option<Instant>,
    wait: Duration,
    worker: Option<Worker>,
    /// Tells the server what is played, once there was something to tell.
    reports: Option<Reports>,
    /// After what cancels them.
    jobs: Jobs,
}

impl std::fmt::Debug for Server {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Server")
            .field("view", &self.view)
            .finish_non_exhaustive()
    }
}

impl Server {
    pub(crate) fn new(secrets: Secrets, client: Client, inbox: Sender<Message>) -> Self {
        let links = inbox.clone();
        let connection = Connection::new(client, move |link| {
            let _ = links.send(Message::Server(Event::Link(link)));
        });
        let is_whole = |kept: &Kept| {
            matches!(kept.source, Source::Subsonic | Source::Jellyfin)
                && address(&kept.address).is_some_and(|address| *address == *kept.address)
        };
        let mut server = Self {
            kept: secrets.read(NAME).filter(is_whole),
            secrets,
            connection,
            inbox,
            view: View::default(),
            liked: Arc::default(),
            liking: VecDeque::new(),
            is_typed: false,
            last_number: 0,
            attempt: None,
            asked: None,
            reaching: None,
            tried: Instant::now(),
            again: None,
            wait: FIRST,
            worker: None,
            reports: None,
            jobs: Jobs::default(),
        };
        server.look();
        if let Some(kept) = &server.kept {
            server.connection.set(Some(kept.account()));
            server.reach();
        }
        server
    }

    /// Shows what is kept, as long as nothing else is known.
    fn look(&mut self) {
        self.is_typed = false;
        self.view = self.kept.as_ref().map_or_else(View::default, |kept| View {
            link: Link::Connecting,
            source: kept.source,
            address: kept.address.as_str().into(),
            user: kept.user.as_str().into(),
            folder: kept.folder.as_deref().map(Into::into),
            rates: kept.source == Source::Subsonic,
            ..View::default()
        });
        self.liked = Arc::default();
    }

    pub(crate) fn view(&self) -> &View {
        &self.view
    }

    pub(crate) fn connection(&self) -> Connection {
        self.connection.clone()
    }

    /// Which kind of server there is, and the part of it to show.
    pub(crate) fn shown(&self) -> Option<(Source, Option<Arc<str>>)> {
        let kept = self.kept.as_ref()?;
        Some((kept.source, kept.folder.as_deref().map(Into::into)))
    }

    /// Runs `work` beside everything else. Dropping what comes back ends it.
    fn start(&mut self, work: impl FnOnce(&Connection, &Cancel) + Send + 'static) -> CancelOnDrop {
        let cancel = Cancel::new();
        let guard = cancel.on_drop();
        let connection = self.connection();
        let started = self.jobs.start(move || work(&connection, &cancel));
        if let Err(error) = started {
            self.refuse(Problem::Other(error.to_string().into()));
        }
        guard
    }

    /// Connects. How that goes is told as [`Event::Link`].
    pub(crate) fn reach(&mut self) {
        self.tried = Instant::now();
        self.again = None;
        self.reaching = Some(self.start(|connection, cancel| {
            // It has told already.
            let _ = connection.reach(cancel);
        }));
    }

    /// Signs in with what was typed. [`Event::SignedIn`] follows, unless it is what is kept, which
    /// is only tried again.
    pub(crate) fn choose(
        &mut self,
        source: Source,
        typed: &str,
        user: &str,
        password: Option<&Secret>,
    ) {
        self.attempt = None;
        let user = user.trim();
        let place = address(typed);
        let before = self.kept.as_ref().filter(|kept| {
            let is_same = |place: &Arc<str>| kept.is_at(source, place, user);
            place.as_ref().is_some_and(is_same)
        });
        let password = password.filter(|password| !password.reveal().is_empty());
        if password.is_none() && before.is_some() {
            self.look();
            return self.reach();
        }
        self.is_typed = true;
        self.view = View {
            link: Link::Connecting,
            source,
            address: place.clone().unwrap_or_else(|| typed.trim().into()),
            user: user.into(),
            ..View::default()
        };
        let missing = match (&place, password) {
            (None, _) => tr!("that is not an address"),
            (Some(_), _) if user.is_empty() => tr!("the name is missing"),
            (Some(_), None) => tr!("the password is missing"),
            (Some(address), Some(password)) => {
                let device = self.kept.as_ref().map(|kept| kept.device.as_str());
                let account = Account {
                    source,
                    address: Arc::clone(address),
                    user: user.into(),
                    key: Key::Password(password.clone()),
                    device: device.unwrap_or_default().into(),
                };
                self.last_number += 1;
                let (number, inbox) = (self.last_number, self.inbox.clone());
                let guard = self.start(move |connection, cancel| {
                    let answer = connection.sign_in(account, cancel);
                    let _ = inbox.send(Message::Server(Event::SignedIn(number, answer)));
                });
                self.attempt = Some((number, guard));
                return;
            }
        };
        self.refuse(Problem::Other(missing.into()));
    }

    /// Takes what came of an attempt to sign in. Returns whether there is another server now.
    pub(crate) fn signed_in(&mut self, number: u64, answer: Result<Account, Trouble>) -> bool {
        if self.attempt.take_if(|(at, _)| *at == number).is_none() {
            return false;
        }
        let account = match answer {
            Ok(account) => account,
            Err(trouble) => {
                self.view.link = trouble.into();
                return false;
            }
        };
        let before = self
            .kept
            .as_ref()
            .filter(|kept| kept.is_at(account.source, &account.address, &account.user));
        let kept = Kept::new(&account, before.and_then(|kept| kept.folder.clone()));
        if let Err(error) = self.secrets.write(NAME, &kept) {
            self.refuse(Problem::Other(
                tr!("it cannot be saved: {error}", error).into(),
            ));
            return false;
        }
        self.kept = Some(kept);
        self.asked = None;
        self.connection.set(Some(account));
        self.look();
        self.reach();
        true
    }

    /// Forgets it.
    pub(crate) fn forget(&mut self) {
        if let Err(error) = self.secrets.forget(NAME) {
            return self.refuse(Problem::Other(
                tr!("it cannot be saved: {error}", error).into(),
            ));
        }
        (self.attempt, self.asked, self.reaching) = (None, None, None);
        self.kept = None;
        self.look();
        self.connection.set(None);
    }

    fn refuse(&mut self, problem: Problem) {
        self.view.link = Link::Failed(problem);
    }

    /// The connection says how it is doing. Returns whether it works since.
    pub(crate) fn told(&mut self, link: Link) -> bool {
        // An answer from before it was forgotten, or before another was chosen.
        let is_late = self.kept.is_none() != (link == Link::Off);
        let works = link == Link::Ready && !is_late;
        match &link {
            _ if is_late => {}
            Link::Absent => {
                self.again = Some(Instant::now() + self.wait);
                self.wait = (self.wait * 2).min(SELDOM);
            }
            Link::Connecting => {}
            // It works, or time alone changes nothing about it.
            _ => (self.again, self.wait) = (None, FIRST),
        }
        if !is_late && !self.is_typed {
            self.view.link = link;
        }
        if works {
            self.ask_about();
        }
        works
    }

    /// Asks what the server holds. [`Event::About`] follows.
    fn ask_about(&mut self) {
        self.last_number += 1;
        let (number, inbox) = (self.last_number, self.inbox.clone());
        let guard = self.start(move |connection, cancel| {
            let answer = connection.about(cancel);
            let _ = inbox.send(Message::Server(Event::About(number, answer)));
        });
        self.asked = Some((number, guard));
    }

    /// Takes the answer. Returns whether another part of the music is shown since, because the one
    /// that was chosen is not there any more.
    pub(crate) fn about(&mut self, number: u64, answer: Result<About, Trouble>) -> bool {
        if self.asked.take_if(|(at, _)| *at == number).is_none() || self.is_typed {
            return false;
        }
        match answer {
            Ok(about) => {
                let is_there = |id: &Arc<str>| about.folders.iter().any(|part| part.id == *id);
                let is_lost = self.view.folder.as_ref().is_some_and(|id| !is_there(id));
                self.view.name = about.name;
                self.view.folders = about.folders;
                self.view.playlists = about.playlists;
                self.liked = Arc::new(about.liked);
                self.show_liked();
                self.view.rates = about.rates;
                is_lost && self.choose_folder(None)
            }
            // A lost connection was told by itself.
            Err(Trouble::Cancelled | Trouble::Absent | Trouble::Refused) => false,
            Err(trouble) => {
                self.view.link = trouble.into();
                false
            }
        }
    }

    /// Shows one part of the music, or all of it. Returns whether that is something else than
    /// before.
    pub(crate) fn choose_folder(&mut self, folder: Option<Arc<str>>) -> bool {
        let Some(kept) = &mut self.kept else {
            return false;
        };
        if kept.folder.as_deref() == folder.as_deref() {
            return false;
        }
        kept.folder = folder.as_deref().map(ToOwned::to_owned);
        // If it cannot be kept it holds until the program ends.
        let _ = self.secrets.write(NAME, kept);
        if !self.is_typed {
            self.view.folder = folder;
        }
        true
    }

    /// When to look for a server that is not there.
    pub(crate) fn wake_at(&self) -> Option<Instant> {
        self.again
    }

    /// Looks for it if it is time.
    pub(crate) fn tend(&mut self) {
        if self.again.is_some_and(|at| at <= Instant::now()) {
            self.reach();
        }
    }

    /// Whether to look for a server that was not there because the window is used.
    pub(crate) fn is_worth_a_look(&self) -> bool {
        self.view.link == Link::Absent && self.tried.elapsed() >= AGAIN
    }

    /// The title of a playlist there.
    pub(crate) fn title(&self, id: &CollectionId) -> Option<Arc<str>> {
        let mut playlists = self.view.playlists.iter();
        let playlist = playlists.find(|playlist| playlist.id == *id);
        playlist.map(|playlist| Arc::clone(&playlist.title))
    }

    // Changes.

    /// Likes songs or not. That is shown before the server has done it.
    pub(crate) fn like(&mut self, tracks: Vec<Arc<Track>>, liked: bool) {
        self.last_number += 1;
        let number = self.last_number;
        self.liking.push_back((number, tracks.clone(), liked));
        self.show_liked();
        self.work(Work::Like {
            number,
            tracks,
            liked,
        });
    }

    /// The server has done the first `done` of the songs with this number, and will not do the
    /// others. One that found no room is over before those that wait.
    pub(crate) fn has_liked(&mut self, number: u64, done: usize) {
        let place = self.liking.iter().position(|(at, ..)| *at == number);
        let Some((_, mut tracks, liked)) = place.and_then(|at| self.liking.remove(at)) else {
            return;
        };
        tracks.truncate(done);
        if !tracks.is_empty() {
            mark(Arc::make_mut(&mut self.liked), &tracks, liked);
        }
        self.show_liked();
    }

    fn show_liked(&mut self) {
        self.view.liked = Arc::clone(&self.liked);
        for (_, tracks, liked) in &self.liking {
            mark(Arc::make_mut(&mut self.view.liked), tracks, *liked);
        }
    }

    /// Takes the playlists as they are after a change.
    pub(crate) fn show_playlists(&mut self, playlists: Vec<Collection>) {
        if !self.is_typed && *playlists != *self.view.playlists {
            self.view.playlists = playlists.into();
        }
    }

    /// Does it after everything that was asked for before. [`Event::Done`] follows.
    pub(crate) fn work(&mut self, work: Work) {
        if self.worker.is_none() {
            match Worker::start(self.connection(), self.inbox.clone()) {
                Ok(worker) => self.worker = Some(worker),
                Err(_) => return self.not_done(work, Trouble::Broken),
            }
        }
        let tasks = self
            .worker
            .as_ref()
            .and_then(|worker| worker.tasks.as_ref());
        let sent = tasks.map(|tasks| tasks.try_send(work));
        if let Some(Err(TrySendError::Full(work) | TrySendError::Disconnected(work))) = sent {
            self.not_done(work, Trouble::TooLarge);
        }
    }

    /// Tells the server what is played.
    pub(crate) fn tell(&mut self, report: Report) {
        if self.reports.is_none() {
            // Without a thread for it the server does not hear of this song.
            self.reports = Reports::new(self.connection()).ok();
        }
        if let Some(reports) = &self.reports {
            reports.tell(report);
        }
    }

    fn not_done(&self, work: Work, trouble: Trouble) {
        let done = Done::new(work, Err(trouble));
        let _ = self.inbox.send(Message::Server(Event::Done(done)));
    }
}

fn mark(all: &mut HashSet<TrackId>, tracks: &[Arc<Track>], liked: bool) {
    for track in tracks {
        if liked {
            all.insert(track.id.clone());
        } else {
            all.remove(&track.id);
        }
    }
}

/// The thread that makes changes. Dropping it waits a moment for those that are not made yet.
struct Worker {
    /// `None` once there will be no more.
    tasks: Option<SyncSender<Work>>,
    /// Nothing is ever sent here. It is closed when the thread is over.
    over: Receiver<()>,
    cancel: Cancel,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    fn start(connection: Connection, inbox: Sender<Message>) -> io::Result<Self> {
        let (tasks, waiting) = std::sync::mpsc::sync_channel::<Work>(WAITING);
        let (alive, over) = channel();
        let cancel = Cancel::new();
        let ends = cancel.clone();
        let thread = Builder::new()
            .name("server".into())
            .stack_size(STACK)
            .spawn(move || {
                let _alive = alive;
                for work in waiting {
                    let done = work.done(&connection, &ends);
                    let _ = inbox.send(Message::Server(Event::Done(done)));
                }
            })?;
        Ok(Self {
            tasks: Some(tasks),
            over,
            cancel,
            thread: Some(thread),
        })
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.tasks = None;
        if self.over.recv_timeout(GOODBYE) == Err(RecvTimeoutError::Timeout) {
            // What waits still is asked for and ends at once.
            self.cancel.cancel();
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Done {
    fn new(work: Work, answer: Result<Added, Trouble>) -> Self {
        Self {
            work,
            answer,
            liked: 0,
            queue: None,
            playlists: None,
        }
    }
}

impl Work {
    fn done(self, server: &Connection, cancel: &Cancel) -> Done {
        let (mut liked, mut queue) = (0, None);
        let answer = match &self {
            Self::Like {
                tracks, liked: how, ..
            } => tracks
                .iter()
                .try_for_each(|track| {
                    server.like(track, *how, cancel)?;
                    liked += 1;
                    Ok(())
                })
                .map(|()| Added::default()),
            Self::Rate(track, rating) => server
                .rate(track, *rating, cancel)
                .map(|()| Added::default()),
            Self::Create { title, tracks } => server.create(title, tracks, cancel),
            Self::Change { id, change, .. } => server.change(id, change, cancel),
            Self::SendQueue(queue) => server.send_queue(queue, cancel),
            Self::TakeQueue => server.take_queue(cancel).map(|kept| {
                queue = kept;
                Added::default()
            }),
        };
        let is_list = matches!(self, Self::Create { .. } | Self::Change { .. });
        Done {
            liked,
            queue,
            playlists: is_list.then(|| server.playlists(cancel).ok()).flatten(),
            ..Done::new(self, answer)
        }
    }
}

#[cfg(test)]
mod tests {
    use sung_store::Secrets;

    use super::*;
    use crate::random::Random;

    fn song(number: usize) -> Arc<Track> {
        Arc::new(Track {
            id: TrackId(format!("sub_{number}").into()),
            source: Source::Subsonic,
            remote: number.to_string().into(),
            title: "".into(),
            artists: Vec::new(),
            album: None,
            duration: None,
            art: None,
            explicit: false,
        })
    }

    /// Somebody likes faster than a slow server answers, some of it finds no room, and some songs
    /// of a whole list are liked and others are not. What is shown in the end is what the server
    /// has, and on the way there it is that with what is still to come.
    #[test]
    fn what_is_shown_as_liked_is_what_the_server_has_in_the_end() {
        let songs: Vec<_> = (0..12).map(song).collect();
        for seed in 0..60 {
            let mut random = Random::seeded(seed);
            let home = tempfile::tempdir().unwrap();
            let (inbox, told) = channel();
            let secrets = Secrets::under(home.path());
            let mut server = Server::new(secrets, Client::new("test"), inbox.clone());
            // Nobody works at what is asked but this test.
            let (tasks, waiting) = std::sync::mpsc::sync_channel(4);
            server.worker = Some(Worker {
                tasks: Some(tasks),
                over: channel().1,
                cancel: Cancel::new(),
                thread: None,
            });
            let mut there = HashSet::new();
            let mut refused = 0;
            let answer = |random: &mut Random, there: &mut HashSet<TrackId>| {
                let Ok(work) = waiting.try_recv() else {
                    return false;
                };
                let Work::Like { tracks, liked, .. } = &work else {
                    panic!("{work:?}");
                };
                let done = random.below(tracks.len() + 1);
                mark(there, &tracks[..done], *liked);
                let done = Done {
                    liked: done,
                    ..Done::new(work, Ok(Added::default()))
                };
                inbox.send(Message::Server(Event::Done(done))).unwrap();
                true
            };
            let mut hear = |server: &mut Server, most: usize| {
                for message in told.try_iter().take(most) {
                    let Message::Server(Event::Done(done)) = message else {
                        continue;
                    };
                    let Work::Like { number, .. } = done.work else {
                        panic!("{done:?}");
                    };
                    refused += usize::from(done.answer.is_err());
                    server.has_liked(number, done.liked);
                }
            };
            for _ in 0..80 {
                match random.below(6) {
                    0 => _ = answer(&mut random, &mut there),
                    1 => hear(&mut server, 1),
                    _ => {
                        let first = random.below(songs.len());
                        let last = first + 1 + random.below(songs.len() - first);
                        let liked = random.below(2) == 0;
                        server.like(songs[first..last].to_vec(), liked);
                        // Whatever is under way, the last wish is what is seen.
                        let seen = &server.view.liked;
                        let mut chosen = songs[first..last].iter();
                        assert!(chosen.all(|song| seen.contains(&song.id) == liked));
                    }
                }
            }
            while answer(&mut random, &mut there) {}
            hear(&mut server, usize::MAX);
            assert!(server.liking.is_empty());
            assert_eq!(*server.view.liked, there, "seed {seed}");
            assert!(refused > 5);
        }
    }
}
