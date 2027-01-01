//! What the engine does with each message.

mod found;
mod library;
mod server;

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant, SystemTime};

use sung_audio::Pace;
use sung_catalog::Sound;
use sung_language::tr;
use sung_model::{
    Collection, CollectionId, Command, Desk, Fact, LightUp, Link, NoticeKind, Origin, PageBody,
    PageRequest, Player as PlayerView, Problem, Question, QueueItem, Repeat, Scene, Setting,
    Settings, Shape, Sleep, Snapshot, Source, Sources, StartPage, Status, Track, TrackId, Unwanted,
};
use sung_store::{Event, Place, Report, Saved, SavedPlayer, Sight, Store};

use crate::Artwork;
use crate::cider::Cider;
use crate::cookies::Cookies;
use crate::errands::{self, Errands};
use crate::facts::Facts;
use crate::films::{self, Chosen, Films, Wishes};
use crate::follows::{self, Follows, Seen};
use crate::kept::Kept;
use crate::listens::{self, Listens};
use crate::local::{self, Local};
use crate::notices::Notices;
use crate::pages::{self, Asked, Pages};
use crate::palette::Palette;
use crate::player::{Following, Likely, Manner, Outcome, Player, worth_keeping};
use crate::queue::{PlayQueue, Removed};
use crate::radio::{self, Radio};
use crate::random::Random;
use crate::renew::{self, Renewal};
use crate::reporting::Progress;
use crate::server::{self as music_server, Server};
use crate::sleep::{Now, Timer};
use crate::undo::{Change, Undo};
use crate::videos::{self, Videos};
use crate::words::{self, Found, Words};
use found::{Leading, Wanted};

/// This many of the songs to come are made ready.
const AHEAD: usize = 3;
/// Previous goes to the start of the song after this much of it.
const RESTART_AFTER: Duration = Duration::from_secs(3);
/// This many songs in a row that cannot be played end the attempt.
const MOST_FAILURES: u32 = 3;
/// How often the position is saved while a song plays.
const SAVE_EVERY: Duration = Duration::from_secs(5);
/// Played rows that stay when songs are added by themselves.
const PLAYED_ROWS: usize = 200;
/// A recording this long goes on where it was left. The place is remembered unless it is this
/// close to its beginning or its end.
const LONG: Duration = Duration::from_mins(20);
const BEGINNING: Duration = Duration::from_mins(1);
const END: Duration = Duration::from_secs(30);
/// The most recordings to remember the place of.
const MARKS: usize = 400;

/// Everything the engine's thread is told.
#[derive(Debug)]
pub(crate) enum Message {
    /// By the interface.
    Command(Command),
    /// By the library.
    Store(Event),
    /// What a look at somebody who is followed has found.
    Followed(u64, Result<Seen, sung_catalog::Error>),
    /// By the sound engine.
    Sound(sung_audio::Event),
    /// The address of the song with this number.
    Resolved(u64, Result<Sound, Problem>),
    /// The download of the song with this number ended.
    Fetched(u64, Result<(), sung_net::Error>),
    /// The first moments of the song with this number.
    Opened(u64, Result<sung_audio::Beginning, sung_audio::Error>),
    /// How loud a song was measured to be.
    Measured(TrackId, Result<sung_audio::Loudness, sung_audio::Error>),
    /// How a song was found to begin and end.
    Looked(TrackId, Result<sung_audio::Edges, sung_audio::Error>),
    /// How the connection to Cider is doing.
    Link(Link),
    /// By Cider's player.
    Cider(sung_cider::Event),
    /// About the music server.
    Server(music_server::Event),
    /// About the server that is told what is listened to.
    Listens(listens::Event),
    /// How the window is drawn now, by the interface.
    Sight(Sight),
    /// Where it is now.
    Place(Place),
    /// The content of a page.
    Page(u64, pages::Answer),
    /// The song a link led to.
    Song(u64, Result<Arc<Track>, sung_catalog::Error>),
    /// The answer to a question about the library.
    Fact(u64, Box<Result<Fact, Problem>>),
    /// What came of an errand.
    Errand(errands::Done),
    /// What came of looking for newer libraries.
    Renewed(Result<renew::Renewed, String>),
    /// By the search for music files.
    Files(local::Event),
    /// Songs like the last one.
    Radio(u64, radio::Answer),
    /// The desktop may have other colours.
    Palette,
    /// Lyrics.
    Words(u64, Found),
    /// The lyrics in a file that somebody chose.
    OwnWords(Box<words::Chosen>),
    /// About what moves the cover of the song with this number.
    Film(u64, films::Answer),
    /// What a file is that somebody chose to move a cover.
    Chosen(Box<Chosen>),
    /// Somebody looks at the cover and sees nothing move.
    Watched,
    /// About the video of the song with this number.
    Video(u64, videos::Answer),
    /// Somebody wants to watch that.
    Watching(u64),
    /// Its pictures could not be fetched.
    Lost(u64),
    /// By the last handle.
    Quit,
    /// To be answered when everything before it is done, by the engine's loop.
    Mark(Sender<()>),
}

/// A group that will be played when its songs are here.
#[derive(Debug)]
struct Pending {
    number: u64,
    /// Withdraws the question when dropped, which is all it is for.
    _asked: Option<Asked>,
    shuffle: bool,
}

/// The rest of a group whose beginning plays already.
#[derive(Debug)]
struct Rest {
    number: u64,
    /// Withdraws the question when dropped, which is all it is for.
    _asked: Option<Asked>,
}

/// Everything that does work for the engine.
#[derive(Debug)]
pub(crate) struct Crew {
    pub(crate) player: Player,
    pub(crate) cider: Cider,
    pub(crate) server: Server,
    pub(crate) listens: Listens,
    pub(crate) cookies: Cookies,
    pub(crate) pages: Pages,
    pub(crate) follows: Follows,
    pub(crate) words: Words,
    pub(crate) radio: Radio,
    pub(crate) facts: Facts,
    pub(crate) errands: Errands,
    pub(crate) renewal: Renewal,
    pub(crate) local: Local,
    pub(crate) films: Films,
    pub(crate) videos: Videos,
    pub(crate) palette: Palette,
    pub(crate) art: Artwork,
}

/// The engine's state. Lives on its thread.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each says something of its own, and all of their combinations happen"
)]
#[derive(Debug)]
pub(crate) struct Core {
    /// First, so that dropping this withdraws its question before `pages` waits for the answer.
    pending: Option<Pending>,
    /// The same goes for these three.
    rest: Option<Rest>,
    link: Option<Leading>,
    /// What somebody asked for by its words or its address.
    wanted: Option<Wanted>,
    player: Player,
    cider: Cider,
    server: Server,
    listens: Listens,
    cookies: Cookies,
    /// What others are told about the song that plays.
    progress: Progress,
    queue: PlayQueue,
    pages: Pages,
    follows: Follows,
    words: Words,
    radio: Radio,
    facts: Facts,
    errands: Errands,
    renewal: Renewal,
    local: Local,
    films: Films,
    videos: Videos,
    palette: Palette,
    art: Artwork,
    /// The queue has ended and goes on when the radio's songs arrive.
    ended: bool,
    /// The current song was chosen itself, not just reached.
    by_hand: bool,
    failures: u32,
    notices: Notices,
    undo: Undo,
    /// What was left out or let back in and is not in what the library says yet.
    avoiding: Vec<(Unwanted, bool)>,
    volume: f32,
    muted: bool,
    timer: Timer,
    /// Nothing is remembered of what is played and searched for.
    private: bool,
    /// Where long recordings were left.
    marks: Kept<Duration>,
    /// What was saved last, and when.
    saved: SavedPlayer,
    saved_at: Instant,
    /// The last words that were kept as a search.
    searched: Option<Arc<str>>,
    view: Snapshot,
    shown: Snapshot,
    /// Last, so that it is there for everything above.
    store: Arc<Store>,
}

impl Core {
    pub(crate) fn new(store: Arc<Store>, saved: Saved, crew: Crew) -> Self {
        let Crew {
            player,
            cider,
            server,
            listens,
            cookies,
            mut pages,
            mut follows,
            words,
            radio,
            facts,
            errands,
            renewal,
            local,
            films,
            videos,
            palette,
            art,
        } = crew;
        pages.begin(Arc::clone(&saved.library), saved.songs);
        pages.show_server(server.shown());
        if let Some(home) = saved.home {
            // In the first snapshot already, if that is what opens.
            pages.remember_home(home, saved.settings.start == StartPage::Home);
        }
        let marks = Kept::new(saved.marks, MARKS);
        follows.renew(marks.rows());
        let mut queue = PlayQueue::new(Random::new());
        let before = saved.player;
        queue.load(saved.queue, before.unshuffled.clone(), before.repeat);
        let mut notices = Notices::default();
        for trouble in saved.trouble {
            notices.say(NoticeKind::Problem, trouble);
        }
        let view = Snapshot {
            sources: Arc::new(Sources {
                files: saved.files,
                ..Sources::default()
            }),
            library: saved.library,
            settings: Arc::new(saved.settings),
            // As it is on the disk, so it is not written there again.
            queue: Arc::new(queue.view()),
            ..Snapshot::default()
        };
        let mut core = Self {
            pending: None,
            rest: None,
            link: None,
            wanted: None,
            player,
            cider,
            server,
            listens,
            cookies,
            progress: Progress::default(),
            queue,
            pages,
            follows,
            words,
            radio,
            facts,
            errands,
            renewal,
            local,
            films,
            videos,
            palette,
            art,
            ended: false,
            by_hand: true,
            failures: 0,
            notices,
            undo: Undo::default(),
            avoiding: Vec::new(),
            volume: before.volume.clamp(0.0, 1.0),
            muted: before.muted,
            timer: Timer::default(),
            private: false,
            marks,
            saved_at: Instant::now(),
            searched: None,
            shown: view.clone(),
            view,
            store,
            saved: before,
        };
        let settings = Arc::clone(&core.view.settings);
        core.obey(&settings);
        core.store.keep_settings(settings);
        core.start_cider();
        core.look_at_colours();
        core.set_volume();
        let at = core.saved.position;
        if let Some(row) = core.current_row() {
            core.player.cue(Following { at, ..row });
        }
        core.refresh();
        core
    }

    pub(crate) fn view(&self) -> &Snapshot {
        &self.view
    }

    pub(crate) fn handle(&mut self, message: Message) {
        match message {
            Message::Command(command) => self.command(command),
            Message::Store(event) => self.stored(event),
            Message::Sight(sight) => self.store.save_sight(sight),
            Message::Place(place) => self.store.save_place(place),
            Message::Followed(number, answer) => {
                if self.follows.arrived(number, answer) {
                    self.keep_follows();
                }
            }
            Message::Sound(event) => self.player.sound(event),
            Message::Resolved(number, answer) => self.player.resolved(number, answer),
            Message::Fetched(number, answer) => {
                self.player.fetched(number, answer);
                self.facts_changed(|question| {
                    matches!(question, Question::Storage | Question::Details(_))
                });
            }
            Message::Opened(number, answer) => self.player.opened(number, answer),
            Message::Measured(id, answer) => {
                self.player.measured(&id, answer);
                self.facts_changed(
                    |question| matches!(question, Question::Details(of) if *of == id),
                );
            }
            Message::Looked(id, answer) => self.player.looked(&id, &answer),
            Message::Link(link) => {
                if self.cider.told(link) {
                    self.pages.source_came(Source::AppleMusic, &self.store);
                }
            }
            Message::Cider(sung_cider::Event::Restore(owes)) => self.owes(owes),
            Message::Cider(event) => self.player.afar(&event),
            Message::Server(event) => self.of_server(event),
            Message::Listens(event) => self.listens.told(event, &self.store),
            Message::Page(number, answer) => self.page(number, answer),
            Message::Song(number, answer) => self.linked(number, answer),
            Message::Fact(number, answer) => self.fact(number, *answer),
            Message::Errand(done) => self.errand(done),
            Message::Renewed(done) => self.renewed(done),
            Message::Files(event) => self.files(event),
            Message::Radio(number, answer) => self.radio_arrived(number, answer),
            Message::Words(number, found) => {
                let online = self.view.settings.online_lyrics;
                self.words.found(number, found, online);
            }
            Message::OwnWords(chosen) => {
                let online = self.view.settings.online_lyrics;
                let done = self.words.chosen(*chosen, online, &self.store);
                self.refuse(done);
            }
            Message::Film(number, answer) => {
                let song = self.films.arrived(number, answer, &self.store);
                self.renew(song);
            }
            Message::Chosen(chosen) => {
                let done = self.films.chosen(*chosen, &self.store);
                self.refuse(done);
            }
            Message::Palette => self.look_at_colours(),
            Message::Watched => self.films.watched(&self.store),
            Message::Video(number, answer) => self.videos.arrived(number, answer),
            Message::Watching(number) => self.videos.watching(number),
            Message::Lost(number) => self.videos.lost(number),
            Message::Quit | Message::Mark(_) => {}
        }
        while let Some(outcome) = self.player.outcome() {
            self.outcome(outcome);
        }
    }

    /// Saves and stops. Reads the last of `messages` for what was heard until now.
    pub(crate) fn end(mut self, messages: &Receiver<Message>) {
        self.save(false, true);
        let at = self.player.position();
        if let Some(track) = self.player.track().cloned() {
            self.mark(&track, at);
        }
        for report in self.progress.look(None, Instant::now(), SystemTime::now()) {
            self.tell(report);
        }
        let mut heard = self.player.end();
        for message in messages.try_iter() {
            let (key, listened, finished) = match message {
                Message::Sound(sung_audio::Event::Over {
                    key,
                    listened,
                    finished,
                })
                | Message::Cider(sung_cider::Event::Over {
                    key,
                    listened,
                    finished,
                }) => (key, listened, finished),
                Message::Cider(sung_cider::Event::Restore(owes)) => {
                    // Nobody is there to be told.
                    let _ = self.cider.owes(owes);
                    continue;
                }
                _ => continue,
            };
            if let Some(song) = heard.remove(&key)
                && let Some(play) = worth_keeping(song, listened, finished)
            {
                self.store.played(play);
            }
        }
    }

    fn command(&mut self, command: Command) {
        match command {
            Command::Play {
                tracks,
                start,
                origin,
            } if !tracks.is_empty() => {
                let group = self.pages.group_of(&tracks);
                let tracks = group
                    .as_ref()
                    .map_or(tracks, |(_, all)| all.to_vec());
                let group = group.map(|(group, _)| group);
                self.replace_queue(|queue| queue.replace(tracks, start, origin));
                self.play_current(true);
                if let Some(group) = group {
                    let next = self.pages.rest_of(&group.id);
                    self.play_rest(&group.id, next);
                    self.opened(group);
                }
            }
            Command::PlayFrom {
                tracks,
                start,
                origin,
                collection,
            } if !tracks.is_empty() => {
                let group = collection
                    .as_ref()
                    .and_then(|id| self.pages.group_of_collection(id, &tracks));
                let tracks = group
                    .as_ref()
                    .map_or(tracks, |(_, all)| all.to_vec());
                let group = group.map(|(group, _)| group);
                self.replace_queue(|queue| queue.replace(tracks, start, origin));
                self.play_current(true);
                if let Some(group) = group {
                    let next = self.pages.rest_of(&group.id);
                    self.play_rest(&group.id, next);
                    self.opened(group);
                }
            }
            Command::PlayCollection { id, shuffle } => self.play_collection(&id, shuffle),
            Command::PlayRadio(track) => {
                self.replace_queue(|queue| queue.replace(vec![track], 0, Origin::Manual));
                self.radio.ask_by_name(&self.queue.view());
                self.play_current(true);
            }
            Command::PlayNext(tracks) if !tracks.is_empty() => {
                self.keep_search();
                self.change_queue(Some(tr!("Playing next")), |queue| {
                    queue.insert_next(tracks);
                    true
                });
            }
            Command::Enqueue(tracks) if !tracks.is_empty() => {
                self.keep_search();
                self.change_queue(Some(tr!("Added to the queue")), |queue| {
                    queue.append(tracks, Origin::Manual);
                    true
                });
            }
            Command::PutAfter { row, tracks } if !tracks.is_empty() => {
                self.keep_search();
                self.change_queue(Some(tr!("Added to the queue")), |queue| {
                    queue.insert_after(Some(row), tracks);
                    true
                });
            }
            Command::PlayItem(key) => {
                if self.queue.jump(key) {
                    self.play_current(true);
                }
            }
            Command::PlayNow(track) => self.play_now(track),
            Command::RemoveItem(key) => self.remove(&HashSet::from([key])),
            Command::RemoveItems(keys) => self.remove(&keys.into_iter().collect()),
            Command::MoveItem { key, to } => {
                self.change_queue(None, |queue| queue.move_to(&HashSet::from([key]), to));
            }
            Command::MoveItems { keys, to } => {
                let keys = keys.into_iter().collect();
                self.change_queue(None, |queue| queue.move_to(&keys, to));
            }
            Command::Spread => {
                self.change_queue(Some(tr!("Artists spread out")), PlayQueue::spread);
            }
            Command::ClearUpcoming => {
                self.change_queue(Some(tr!("Queue cleared")), PlayQueue::clear_upcoming);
            }
            Command::Shuffle(on) => {
                self.queue.set_shuffled(on);
                for notice in self.undo.forget_queue() {
                    self.notices.dismiss(notice);
                }
            }
            Command::Repeat(repeat) => self.queue.set_repeat(repeat),
            Command::Undo => self.take_back(),
            Command::Open(request) => {
                if matches!(request, PageRequest::Collection(_)) {
                    self.keep_search();
                }
                if matches!(request, PageRequest::Search { .. }) {
                    self.expect_pictures();
                }
                self.pages.open(request, &self.store);
                self.player.songs().expect();
                self.player.fetch_ahead();
                if self.cider.is_worth_a_look()
                    && let Some(remote) = self.player.remote()
                {
                    remote.reach();
                }
                if self.server.is_worth_a_look() {
                    self.server.reach();
                }
                if self.listens.is_worth_a_look() {
                    self.listens.reach();
                }
            }
            Command::ExpectSearch => {
                self.pages.expect_search();
                self.expect_pictures();
            }
            Command::Retry(request) => self.pages.retry(request, &self.store),
            Command::Close(request) => self.pages.close(&request),
            Command::Edit(edit) => self.edit(edit),
            Command::Set(setting) => self.set(setting),
            Command::Dismiss(id) => self.notices.dismiss(id),
            Command::Toggle
            | Command::Resume
            | Command::Pause
            | Command::Next
            | Command::Previous
            | Command::Seek(_)
            | Command::Volume(_)
            | Command::Mute(_) => self.transport(&command),
            Command::Original(on) => self.player.audio().original(on),
            Command::Sleep(after) => {
                let (now, wall) = (Instant::now(), SystemTime::now());
                self.timer.set(after, now, wall, sung_store::until);
            }
            Command::OnBattery(on) => self.view.on_battery = on,
            Command::SettingsOf(at) => self.settings_of(at),
            Command::UsualSettings => self.usual_settings(),
            Command::Follow(group, on) => self.follow(group, on),
            Command::Trim(id, trim) => {
                self.player.set_trim(&id, trim);
                self.facts_changed(
                    |question| matches!(question, Question::Details(of) if *of == id),
                );
            }
            Command::Private(private) => {
                self.private = private;
                // What was typed until now is not kept later either.
                self.searched = self.pages.searched();
                self.player.set_private(private);
            }
            Command::ConnectCider { address, token } => {
                match self.cider.choose(address.as_deref(), token.as_ref()) {
                    Ok(()) => {
                        // The old one is let go before there is another connection.
                        self.player.set_remote(None);
                        self.start_cider();
                        self.set_volume();
                        self.pages.source_went(Source::AppleMusic, &self.store);
                    }
                    Err(problem) => self.cider.refuse(problem),
                }
            }
            Command::DisconnectCider => {
                self.player.set_remote(None);
                match self.cider.forget() {
                    Ok(()) => self.pages.source_went(Source::AppleMusic, &self.store),
                    Err(problem) => self.cider.refuse(problem),
                }
            }
            Command::More(request) => self.pages.more(&request),
            // Nothing to play or to add.
            Command::Play { .. }
            | Command::PlayNext(_)
            | Command::Enqueue(_)
            | Command::PutAfter { .. } => {}
            command => self.keep(command),
        }
    }

    /// The buttons of the player.
    fn transport(&mut self, command: &Command) {
        match *command {
            Command::Toggle if self.queue.current().is_none() => self.play_anything(),
            Command::Toggle => {
                self.by_hand = true;
                self.failures = 0;
                self.player.toggle();
            }
            Command::Resume if !self.player.is_going() => self.transport(&Command::Toggle),
            Command::Pause => self.player.pause(),
            Command::Next => {
                if self.queue.skip() {
                    self.play_current(false);
                } else if self.view.settings.autoplay && !self.queue.view().items.is_empty() {
                    // Asking again is what the button is for when the last answer was a failure.
                    if !self.radio.is_coming() {
                        self.radio.cancel();
                    }
                    self.player.stop_sound();
                    self.finish_queue();
                }
            }
            Command::Previous => {
                if self.player.position() > RESTART_AFTER || !self.queue.back() {
                    self.player.seek(Duration::ZERO);
                } else {
                    self.play_current(false);
                }
            }
            Command::Seek(to) => self.player.seek(to),
            Command::Volume(volume) if volume.is_finite() => {
                self.volume = volume.clamp(0.0, self.view.settings.sound.most());
                self.muted = false;
                self.set_volume();
            }
            Command::Mute(muted) => {
                self.muted = muted;
                self.set_volume();
            }
            _ => {}
        }
    }

    fn set_volume(&self) {
        let volume = if self.muted { 0.0 } else { self.volume };
        self.player.set_volume(volume);
    }

    /// Uses the Cider that is kept, if there is one.
    fn start_cider(&mut self) {
        match self.cider.start() {
            Ok(remote) => self.player.set_remote(remote),
            Err(error) => self.cider.refuse(Problem::Other(error.to_string().into())),
        }
    }

    /// Reads what others and the person wrote down about colours.
    fn look_at_colours(&mut self) {
        if let Some(trouble) = self.palette.look() {
            self.notices.say(NoticeKind::Problem, trouble);
        }
    }

    fn owes(&mut self, owes: bool) {
        if let Err(error) = self.cider.owes(owes) {
            self.notices.say(NoticeKind::Problem, error.to_string());
        }
    }

    fn set(&mut self, setting: Setting) {
        if let Setting::Sound(Shape::Forget(name)) = &setting {
            let mut own = self.view.settings.sound.own.iter();
            if let Some(gone) = own.find(|own| own.name == *name).cloned() {
                let notice = self.notices.say(NoticeKind::Undoable, tr!("Curve deleted"));
                self.undo.push(Change::Tone(gone), Some(notice));
            }
        }
        let mut settings = (*self.view.settings).clone();
        settings.apply(setting);
        self.take_settings(settings);
    }

    /// Goes by these from now on, and saves them if they are others than before.
    fn take_settings(&mut self, settings: Settings) {
        if settings == *self.view.settings {
            return;
        }
        let before = std::mem::replace(&mut self.view.settings, Arc::new(settings.clone()));
        self.obey(&settings);
        if before.online_lyrics != settings.online_lyrics {
            self.words.restart(settings.online_lyrics, &self.store);
        }
        if !settings.autoplay && !self.radio.is_by_name() {
            self.radio.cancel();
        }
        self.store.set(settings);
    }

    /// Goes back to settings of earlier. Those of now are kept first, to come back to.
    fn settings_of(&mut self, at: u64) {
        match self.store.settings_of(at) {
            Ok(settings) => {
                let before = Arc::clone(&self.view.settings);
                self.store.keep_settings(Arc::clone(&before));
                self.take_settings(Settings {
                    // Nobody sees the first steps twice.
                    welcomed: true,
                    // With less room, songs would be deleted.
                    kept_songs: before.kept_songs,
                    desk: Desk {
                        // The way out of this network is that of now.
                        proxy: before.desk.proxy.clone(),
                        ..settings.desk
                    },
                    ..settings
                });
                let text = tr!("The settings are as they were then").to_owned();
                self.notices.say(NoticeKind::Done, text);
            }
            Err(error) => {
                self.notices.say(NoticeKind::Problem, error.to_string());
            }
        }
    }

    /// Sets every option back. The settings of now are kept before that.
    fn usual_settings(&mut self) {
        let before = Arc::clone(&self.view.settings);
        let usual = before.usual();
        if usual == *before {
            return;
        }
        self.store.keep_settings(Arc::clone(&before));
        self.take_settings(usual);
        let text = tr!("All settings are back to the usual");
        let notice = self.notices.say(NoticeKind::Undoable, text);
        self.undo.push(Change::Settings(before), Some(notice));
    }

    /// Tells the player what was chosen.
    fn obey(&mut self, settings: &Settings) {
        // What the engine says from here on, and the desktop too.
        sung_language::choose(settings.language);
        let songs = self.player.songs();
        songs.set_quality(settings.quality, settings.server_quality);
        let kept = u64::from(settings.kept_songs) << 20;
        let songs = Arc::clone(self.player.songs().cache());
        if songs.limit() != kept {
            self.errands.limit(songs, kept);
        }
        let aim = settings.even_loudness.then_some(settings.sound.loudness);
        self.player.set_aim(aim);
        if self.volume > settings.sound.most() {
            self.volume = settings.sound.most();
            self.set_volume();
        }
        self.local.set_watching(settings.watch_folders);
        self.words.set_latin(settings.finds.looks.latin);
        let by_word = settings.finds.looks.light_up != LightUp::Lines;
        self.words.set_by_word(by_word, settings.online_lyrics);
        self.films.wish(Wishes {
            films: settings.moving_covers,
            albums: settings.album_covers,
        });
        self.videos.want(settings.stage.scene == Scene::Film);
        self.player.audio().device(settings.output.clone());
        self.player.set_manner(Manner {
            pace: Pace {
                speed: f32::from(settings.speed) / 100.0,
                keep_pitch: settings.keep_pitch,
            },
            overlap: Duration::from_secs(settings.crossfade.into()),
            by_ear: settings.sound.by_ear,
        });
    }

    /// Remembers the words of a search that led to something. Those of a search that was only
    /// typed past are not worth keeping.
    fn keep_search(&mut self) {
        let words = self.pages.searched().filter(|_| !self.private);
        if words.is_some() && words != self.searched {
            self.searched.clone_from(&words);
            if let Some(words) = words {
                self.store.searched(words);
            }
        }
    }

    /// Remembers a group that is played, for "Jump back in".
    fn opened(&self, group: Collection) {
        if !self.private {
            self.store.opened(group);
        }
    }

    // The queue.

    /// A row with those of its album around it, from its start.
    fn row(&self, item: QueueItem) -> Following {
        let album = self.queue.album_around(item.key);
        let at = Duration::ZERO;
        Following { item, album, at }
    }

    /// The same from where it was left if it is a long recording. The row that is current begins
    /// anew: it repeats, or was asked for once more.
    fn resumed(&self, item: QueueItem) -> Following {
        Following {
            at: self.resumes_at(&item),
            ..self.row(item)
        }
    }

    fn resumes_at(&self, item: &QueueItem) -> Duration {
        let wanted = self.view.settings.resume_long && self.player.row() != Some(item.key);
        let mark = self.marks.get(&item.track.id).copied();
        mark.filter(|_| wanted).unwrap_or_default()
    }

    /// Where somebody may go from here, the likeliest first.
    fn likely(&mut self) -> Vec<Likely> {
        let coming = self.queue.coming(AHEAD);
        let coming = coming.into_iter().map(|item| (item, true));
        // It was heard, so it is here if it can be.
        let before = self.queue.before().map(|item| (item, false));
        let rows = coming.chain(before).map(|(item, fetches)| Likely {
            at: self.resumes_at(&item),
            item,
            fetches,
        });
        rows.collect()
    }

    /// Remembers where a long recording was left, or that it need not be.
    fn mark(&mut self, track: &Track, at: Duration) {
        let Some(length) = track.duration.filter(|length| *length >= LONG) else {
            return;
        };
        if self.private || !self.view.settings.resume_long {
            return;
        }
        let worth = at >= BEGINNING && at + END <= length;
        let is_new = self.marks.put(&track.id, worth.then_some(at));
        if is_new {
            self.store.save_marks(&self.marks.rows());
        }
        let ended = at + END > length;
        if ended && self.follows.heard(&track.id) {
            self.keep_follows();
        } else if is_new {
            self.follows.renew(self.marks.rows());
        }
    }

    /// Follows somebody, or does so no more.
    fn follow(&mut self, group: Collection, on: bool) {
        if self.follows.follow(group, on) {
            let text = tr!(
                "You follow {count} already, which is as many as there can be",
                count = follows::MOST
            );
            self.notices.say(NoticeKind::Problem, text);
            return;
        }
        self.keep_follows();
    }

    fn keep_follows(&mut self) {
        self.follows.renew(self.marks.rows());
        self.follows.save(&self.store);
    }

    fn current_row(&self) -> Option<Following> {
        self.queue.current().cloned().map(|row| self.row(row))
    }

    /// Plays the current row from its start, or from where it was left.
    fn play_current(&mut self, by_hand: bool) {
        let row = self.queue.current().cloned();
        let at = row.map_or(Duration::ZERO, |row| self.resumed(row).at);
        self.begin(by_hand, at);
    }

    /// Plays the current row from there.
    fn begin(&mut self, by_hand: bool, at: Duration) {
        // It was for the song before.
        if self.timer.sleep() == Sleep::Song {
            self.timer.end();
        }
        self.by_hand = by_hand;
        self.ended = false;
        self.pending = None;
        if by_hand {
            self.failures = 0;
        }
        if let Some(row) = self.current_row() {
            self.player.play(Following { at, ..row });
        }
    }

    /// Changes the queue in a way that can be taken back. `change` returns whether it did.
    fn change_queue(&mut self, text: Option<&str>, change: impl FnOnce(&mut PlayQueue) -> bool) {
        let (before, at) = (self.queue.save(), self.player.position());
        if change(&mut self.queue) {
            let notice = text.map(|text| self.notices.say(NoticeKind::Undoable, text));
            self.undo.push(Change::Queue { before, at }, notice);
            self.settle();
        }
    }

    /// Puts other songs in the queue. That is only said if songs are lost that somebody queued
    /// one by one; it can be taken back in any case.
    fn replace_queue(&mut self, change: impl FnOnce(&mut PlayQueue)) {
        self.keep_search();
        self.radio.cancel();
        self.rest = None;
        let queue = self.queue.view();
        let (before, at) = (self.queue.save(), self.player.position());
        change(&mut self.queue);
        if let Some(current) = queue.current {
            let mut upcoming = queue.items.iter().skip(current + 1);
            let notice = upcoming.any(|item| item.origin == Origin::Manual).then(|| {
                self.notices
                    .say(NoticeKind::Undoable, tr!("Queue replaced"))
            });
            self.undo.push(Change::Queue { before, at }, notice);
        }
    }

    fn remove(&mut self, keys: &HashSet<u64>) {
        let mut removed = Removed::Nothing;
        let text = match keys.len() {
            0 | 1 => tr!("Removed from the queue").to_owned(),
            songs => tr!("Removed {count} songs from the queue", count = songs),
        };
        self.change_queue(Some(&text), |queue| {
            // The song before does not begin again because the last one was taken out.
            removed = queue.remove(keys);
            removed != Removed::Nothing
        });
        if removed == Removed::Last {
            self.rest();
        }
    }

    /// Makes the player follow the queue after the current row changed under it.
    fn settle(&mut self) {
        match self.current_row() {
            // Nor does anybody wait any more for what was to come after it.
            None => {
                self.radio.cancel();
                self.rest = None;
                self.player.stop();
            }
            Some(row) if self.player.row() == Some(row.item.key) => {}
            Some(_) if self.player.is_wanted() => self.play_current(false),
            Some(row) => self.player.cue(self.resumed(row.item)),
        }
    }

    /// Opens the connections for the covers of a search, if they are closed by now.
    fn expect_pictures(&mut self) {
        if self.art.is_cold() {
            self.errands.greet(&self.art);
        }
    }

    fn take_back(&mut self) {
        let Some((change, notice)) = self.undo.pop() else {
            return;
        };
        if let Some(notice) = notice {
            self.notices.dismiss(notice);
        }
        match change {
            Change::Queue { before, at } => {
                self.radio.cancel();
                self.rest = None;
                self.pending = None;
                self.ended = false;
                if self.queue.restore(before) {
                    return self.settle();
                }
                match self.current_row() {
                    None => self.player.stop(),
                    Some(row) if self.player.is_wanted() => {
                        self.by_hand = true;
                        self.player.play(Following { at, ..row });
                    }
                    Some(row) => self.player.cue(Following { at, ..row }),
                }
            }
            change => self.take_back_edit(change),
        }
    }

    fn play_collection(&mut self, id: &CollectionId, shuffle: bool) {
        if let Some(page) = self.pages.group(id, &self.store) {
            self.pending = None;
            match &*page {
                sung_model::Loadable::Ready(body) => {
                    self.play_group(body, self.pages.rest_of(id), shuffle);
                }
                sung_model::Loadable::Failed(problem) => self.not_played(problem),
                sung_model::Loadable::Loading => {}
            }
            return;
        }
        let request = PageRequest::Collection(id.clone());
        let (number, asked) = self.pages.ask(&request, None);
        self.pending = Some(Pending {
            number,
            _asked: asked,
            shuffle,
        });
    }

    /// Asks for the rest of a group that plays, if there is one. It is not left to the page of the
    /// group, which may be closed before that arrives.
    fn play_rest(&mut self, id: &CollectionId, next: Option<Arc<str>>) {
        if next.is_some() {
            let request = PageRequest::Collection(id.clone());
            let (number, asked) = self.pages.ask(&request, next);
            self.rest = Some(Rest {
                number,
                _asked: asked,
            });
        }
    }

    /// Plays a group. `next` is where it goes on if this is only its beginning.
    fn play_group(&mut self, body: &PageBody, next: Option<Arc<str>>, shuffle: bool) {
        let Some((summary, songs)) = pages::songs(body).filter(|(_, songs)| !songs.is_empty())
        else {
            self.notices
                .say(NoticeKind::Problem, tr!("There are no songs in it"));
            return;
        };
        self.opened(summary.clone());
        let (id, songs) = (summary.id.clone(), songs.to_vec());
        self.replace_queue(|queue| {
            if shuffle {
                queue.replace_shuffled(songs, Origin::Collection);
            } else {
                queue.replace(songs, 0, Origin::Collection);
            }
        });
        self.play_current(false);
        self.failures = 0;
        self.play_rest(&id, next);
    }

    fn not_played(&mut self, problem: &Problem) {
        let text = tr!("Could not play it: {why}", why = reason(problem));
        self.notices.say(NoticeKind::Problem, text);
    }

    fn page(&mut self, number: u64, answer: pages::Answer) {
        let answer = answer.map(|found| self.pages.filled(found));
        if let Ok(found) = &answer {
            self.keep_tags(pages::tags(&found.body));
            if let Some(home) = self.pages.kept_home(&found.body).filter(|_| !self.private) {
                self.store.save_home(&home);
            }
            if let Some(explored) = self
                .pages
                .kept_explored(number, found)
                .filter(|_| !self.private)
            {
                self.store.save_explored(explored);
            }
        }
        if self.rest.take_if(|rest| rest.number == number).is_some() {
            match answer {
                Ok(found) => self.queue.append_rest(pages::rows(&found.body).to_vec()),
                Err(problem) => self.no_more(&problem),
            }
            return;
        }
        let Some(answer) = self.found(number, answer) else {
            return;
        };
        let is_part = answer.as_ref().is_ok_and(|found| !found.is_last);
        if is_part && matches!(&self.pending, Some(pending) if pending.number == number) {
            // What is played is all of it.
            return;
        }
        let Some(pending) = self.pending.take_if(|pending| pending.number == number) else {
            if let Some(problem) = self.pages.arrived(number, answer) {
                self.no_more(&problem);
            }
            return;
        };
        match answer {
            Ok(found) => self.play_group(&found.body, found.next, pending.shuffle),
            Err(problem) => self.not_played(&problem),
        }
    }

    fn no_more(&mut self, problem: &Problem) {
        let text = tr!("Could not load more: {why}", why = reason(problem));
        self.notices.say(NoticeKind::Problem, text);
    }

    // What the player says.

    fn outcome(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Heard(play) => self.store.played(play),
            Outcome::NoOutput(text) => {
                self.notices.say(NoticeKind::Problem, text);
            }
            Outcome::Left(track, at) => self.mark(&track, at),
            Outcome::Unplugged => {
                if self.view.settings.pause_on_disconnect && self.player.is_going() {
                    self.player.pause();
                    let text = tr!("Output disconnected. The music is paused.");
                    self.notices.say(NoticeKind::Done, text);
                }
            }
            Outcome::Taken => {
                self.notices
                    .say(NoticeKind::Done, tr!("Cider plays something else now"));
            }
            Outcome::Ended => self.song_ended(),
            Outcome::Failed(problem) => self.failed(&problem),
        }
    }

    fn song_ended(&mut self) {
        let sleeps = self.timer.sleep() == Sleep::Song;
        // A pause that was asked for in the last moment of the song still counts.
        let stays = sleeps || !self.player.is_wanted();
        if !self.queue.advance() {
            if stays {
                self.rest();
            } else {
                self.finish_queue();
            }
        } else if stays {
            if let Some(item) = self.queue.current().cloned() {
                self.player.cue(self.resumed(item));
            }
        } else {
            self.play_current(false);
        }
        if sleeps {
            self.slept();
        }
    }

    /// The timer has stopped the music.
    fn slept(&mut self) {
        self.timer.end();
        self.notices.say(NoticeKind::Done, tr!("Sleep timer ended"));
    }

    /// Nothing is left to play. Goes on with the radio, or rests at the start of the last song.
    fn finish_queue(&mut self) {
        if self.timer.sleep() == Sleep::Queue {
            self.rest();
            return self.slept();
        }
        self.ask_radio();
        if self.radio.is_coming() {
            self.ended = true;
            self.player.wait();
        } else {
            self.rest();
        }
    }

    fn rest(&mut self) {
        self.ended = false;
        if let Some(row) = self.current_row() {
            self.player.cue(row);
        }
    }

    /// Asks for songs to go on with, if that is wanted and nothing follows.
    fn ask_radio(&mut self) {
        let wanted = self.view.settings.autoplay
            && self.queue.repeat() == Repeat::Off
            && matches!(self.timer.sleep(), Sleep::Off | Sleep::At(_));
        if wanted && !self.radio.is_coming() && self.queue.peek().is_none() {
            self.radio.ask(&self.queue.view());
        }
    }

    fn radio_arrived(&mut self, number: u64, answer: radio::Answer) {
        let Some((answer, by_name)) = self.radio.arrived(number, answer) else {
            return;
        };
        let songs = match answer {
            Ok(songs) => songs,
            Err(error) => {
                if by_name || self.ended {
                    let text = tr!("No similar songs: {why}", why = reason(&error.into()));
                    self.notices.say(NoticeKind::Problem, text);
                }
                Vec::new()
            }
        };
        if by_name || self.queue.peek().is_none() {
            let unwanted = &self.view.library.unwanted;
            let mut known: HashSet<_> = self
                .queue
                .view()
                .items
                .iter()
                .map(|item| item.track.id.clone())
                .collect();
            let new: Vec<_> = songs
                .into_iter()
                .filter(|track| known.insert(track.id.clone()) && !unwanted.leaves_out(track))
                .collect();
            if !new.is_empty() {
                self.queue.append(new, Origin::Autoplay);
                self.queue.forget_played(PLAYED_ROWS);
            }
        }
        if self.ended {
            self.ended = false;
            // It may have been paused while it waited.
            let went_on = self.queue.skip();
            if went_on && self.player.is_wanted() {
                self.play_current(false);
            } else {
                self.rest();
            }
        }
    }

    fn failed(&mut self, problem: &Problem) {
        if self.timer.sleep() == Sleep::Song {
            // It is as good as over.
            return self.slept();
        }
        self.failures += 1;
        // Without a program that everything needs, the next song fails in the same way.
        let hopeless = matches!(problem, Problem::Missing(_));
        if self.by_hand || hopeless || self.failures >= MOST_FAILURES {
            return;
        }
        let title = self
            .player
            .track()
            .map_or_else(String::new, |track| track.title.to_string());
        if self.queue.skip() {
            let text = tr!("Skipped “{title}”: {why}", title, why = reason(problem));
            self.notices.say(NoticeKind::Problem, text);
            self.play_current(false);
        }
    }

    // Keeping up.

    /// When something has to happen without a message.
    pub(crate) fn wake_at(&self) -> Option<Instant> {
        let playing = self.player.clock().rate > 0.0;
        let save = playing.then(|| self.saved_at + SAVE_EVERY);
        let sleep = self.timer.wake_at(self.now());
        let wakes = [
            self.player.prepare_at(),
            save,
            sleep,
            self.local.wake_at(),
            self.server.wake_at(),
            self.listens.wake_at(),
            self.follows.wake_at(),
        ];
        wakes.into_iter().flatten().min()
    }

    /// What the sleep timer goes by.
    fn now(&self) -> Now {
        Now {
            time: Instant::now(),
            wall: SystemTime::now(),
            song_ends: self.player.ends_at(),
            is_last: !self.player.is_followed(),
            is_going: self.player.is_going(),
            fades: self.view.settings.sleep_fade,
        }
    }

    /// Stops the music if it is time, and lets it get quieter before that.
    fn tend_timer(&mut self) {
        let now = self.now();
        self.timer.follow_the_wall(now);
        if self.timer.is_due(now.time) {
            if now.is_going {
                self.player.pause();
                self.slept();
            } else {
                self.timer.end();
            }
        }
        if self.timer.sleep() == Sleep::Song && self.player.row().is_none() {
            self.timer.end();
        }
        if let Some((to, over)) = self.timer.tend(self.now()) {
            self.player.audio().dim(to, over);
        }
    }

    /// Does what is due and brings the snapshot up to date. Returns whether it changed since the
    /// last time.
    pub(crate) fn refresh(&mut self) -> bool {
        if *self.player.status() == Status::Playing {
            self.failures = 0;
            self.ask_radio();
        }
        // After this song it is quiet, so what follows it is not made ready.
        let ends = self.timer.sleep() == Sleep::Song;
        let following = self.queue.peek().filter(|_| !ends);
        let following = following.map(|row| self.resumed(row));
        let likely = if ends { Vec::new() } else { self.likely() };
        if self.player.follow_with(following, likely) {
            self.facts_changed(|question| matches!(question, Question::Storage));
        }
        self.tend_timer();
        self.local.tend();
        self.server.tend();
        self.listens.tend();
        self.follows.tend();
        while let Some(outcome) = self.player.outcome() {
            self.outcome(outcome);
        }
        self.player.prepare();
        self.player.suit(&self.view.settings);
        let telling = self.player.telling();
        let reports = self
            .progress
            .look(telling, Instant::now(), SystemTime::now());
        for report in reports {
            self.tell(report);
        }
        self.words.follow(
            self.player.track(),
            self.view.settings.online_lyrics,
            &self.store,
        );
        let sounds = self.player.clock().rate > 0.0;
        let song = self.films.follow(self.player.track(), sounds, &self.store);
        self.renew(song);
        self.videos.follow(self.player.track());
        let player = PlayerView {
            track: self.player.track().cloned(),
            status: self.player.status().clone(),
            clock: self.player.clock(),
            volume: self.volume,
            muted: self.muted,
            shuffle: self.queue.is_shuffled(),
            repeat: self.queue.repeat(),
            devices: Arc::clone(self.player.devices()),
            outlet: Arc::clone(self.player.outlet()),
            mono: self.player.is_mono(),
            sleep: self.timer.sleep(),
            trim: self.player.trim(),
            private: self.private,
            moving: self.films.view(),
            video: self.videos.view(),
        };
        if *self.view.player != player {
            self.view.player = Arc::new(player);
        }
        self.view.lyrics = Arc::clone(self.words.view());
        self.view.pages = self.pages.view();
        self.view.facts = self.facts.view();
        self.view.desktop_colour = self.palette.colour();
        self.view.own_colours = self.palette.written();
        self.view.renewing = self.renewal.is_under_way();
        let scan = self.local.scan();
        let sources = &self.view.sources;
        if sources.cider != *self.cider.view()
            || sources.server != *self.server.view()
            || sources.listens != *self.listens.view()
            || sources.cookies != self.cookies.since()
            || sources.files.scan != scan
        {
            let mut sources = (**sources).clone();
            sources.server = self.server.view().clone();
            sources.cider = self.cider.view().clone();
            sources.listens = self.listens.view().clone();
            sources.cookies = self.cookies.since();
            sources.files.scan = scan;
            self.view.sources = Arc::new(sources);
        }
        if !Arc::ptr_eq(&self.view.follows, self.follows.view()) {
            self.view.follows = Arc::clone(self.follows.view());
        }
        let notices = self.notices.view();
        if self.view.notices != notices {
            self.view.notices = notices;
        }
        let queue = self.queue.view();
        let reordered = *self.view.queue != queue;
        if reordered {
            self.view.queue = Arc::new(queue);
        }
        // One song alone is in the same place whether or not it is shuffled.
        let shuffled = self.saved.unshuffled.is_some() != self.queue.is_shuffled();
        self.save(reordered || shuffled, false);
        let changed = !self.view.is_same(&self.shown);
        if changed {
            self.shown = self.view.clone();
        }
        changed
    }

    /// The player as it is now.
    fn saved_player(&self) -> SavedPlayer {
        SavedPlayer {
            position: self.player.position(),
            volume: self.volume,
            muted: self.muted,
            repeat: self.queue.repeat(),
            unshuffled: self.queue.unshuffled().cloned(),
        }
    }

    /// Saves the queue if its `rows` changed, and the player if that did. The position alone
    /// counts every few seconds while a song plays, unless this is the `last` time.
    fn save(&mut self, rows: bool, last: bool) {
        let position = self.player.position();
        let before = &self.saved;
        let waits = self.player.clock().rate > 0.0 && self.saved_at.elapsed() < SAVE_EVERY;
        let moved = before.position != position && (last || !waits);
        let turned = before.volume.to_bits() != self.volume.to_bits()
            || before.muted != self.muted
            || before.repeat != self.queue.repeat();
        if !rows && !moved && !turned {
            return;
        }
        self.saved = SavedPlayer {
            position,
            ..self.saved_player()
        };
        self.saved_at = Instant::now();
        if rows {
            self.store.save_queue(self.queue.view(), self.saved.clone());
        } else {
            self.store.save_player(self.saved.clone());
        }
    }
}

/// A problem as the end of a sentence.
fn reason(problem: &Problem) -> String {
    match problem {
        Problem::Offline => tr!("no connection").to_owned(),
        Problem::SignIn => tr!("it needs a login").to_owned(),
        Problem::Unavailable => tr!("it is not available").to_owned(),
        // A module of Python is imported by another name than it is installed by.
        Problem::Missing(name) => tr!(
            "{program} is not installed",
            program = name.replace('_', "-")
        ),
        Problem::Old(name) => {
            tr!(
                "{program} does not understand YouTube any more",
                program = name
            )
        }
        Problem::Other(text) => text.to_string(),
    }
}

/// Says what an import brought.
fn copied(report: &Report) -> String {
    let text = tr!(
        "Copied {liked} liked songs, {playlists} playlists and {plays} plays",
        liked = report.liked,
        playlists = report.playlists,
        plays = report.plays
    );
    if report.skipped == 0 {
        return text;
    }
    let left = tr!("{count} rows were left out", count = report.skipped);
    format!("{text}. {left}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Python imports `yt_dlp`, and what there is to install is called yt-dlp.
    #[test]
    fn a_missing_program_has_the_name_it_is_installed_by() {
        for (name, said) in [("yt_dlp", "yt-dlp"), ("ffmpeg", "ffmpeg")] {
            let told = reason(&Problem::Missing(name.into()));
            assert_eq!(told, format!("{said} is not installed"));
        }
    }
}
