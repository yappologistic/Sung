//! One song playing, those somebody may go to from it, and the clock. Knows nothing of the queue: it
//! is told which row to play, which one follows and which others are likely, and says when a song is
//! over.
//!
//! A song is made ready in three steps: its address, its file, and its first moments decoded
//! ([`Beginning`]). One that has them all sounds as soon as it is asked for. Only one song at a time
//! is fetched ahead, and only once the current one is here, so somebody who goes through a list
//! faster than that causes no requests for songs that are never heard.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant, SystemTime};

use sung_audio::{
    Audio, Beginning, Error as AudioError, Event, Input, Opening, Pace, Route, Shape, Song,
};
use sung_catalog::Sound;
use sung_cider::{Event as Afar, Remote};
use sung_language::tr;
use sung_model::{
    Clock, Device, Loudness, Origin, Outlet, Problem, QueueItem, Settings, Source, Status, Track,
    TrackId,
};
use sung_store::{Edges, Play};

use crate::blending::{self, Blends, Join, LONGEST};
use crate::core::Message;
use crate::fetch::{Another, Fetch, Songs};
use crate::levels::{Level, Levels, same_album};
use crate::queue::Renewed;
use crate::reporting::Telling;
use crate::shaping;
use crate::stages::stage;

/// The next song is decoded when only this much time is left until it begins. A decoder is a
/// process of 40 MB, so it does not wait there for the whole song.
const DECODE_AHEAD: Duration = Duration::from_secs(20);
/// Places closer than this are the same place. The sound engine counts frames of 21 µs.
const ONE_FRAME: Duration = Duration::from_micros(50);
/// What counts as having heard a song at all.
const HEARD: Duration = Duration::from_secs(5);

/// What the queue has to act on.
#[derive(Debug)]
pub(crate) enum Outcome {
    /// The song reached its end.
    Ended,
    /// It cannot be played.
    Failed(Problem),
    /// A song was heard, for the history.
    Heard(Play),
    /// A song was paused or left at this place.
    Left(Arc<Track>, Duration),
    /// The output in use went away, or the headphones were pulled out of it.
    Unplugged,
    /// Somebody plays something else in Cider, which had our song.
    Taken,
    /// There is nothing to play through.
    NoOutput(String),
}

/// A row of the queue to be played.
#[derive(Clone, Debug)]
pub(crate) struct Following {
    pub(crate) item: QueueItem,
    /// The rows of its album around it.
    pub(crate) album: Arc<[QueueItem]>,
    /// Where it begins.
    pub(crate) at: Duration,
}

/// A row somebody may go to from the current one.
#[derive(Clone, Debug)]
pub(crate) struct Likely {
    pub(crate) item: QueueItem,
    /// Where it begins.
    pub(crate) at: Duration,
    /// Whether it is worth fetching. If not it is only made ready when it is here.
    pub(crate) fetches: bool,
}

/// How songs are played and joined.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Manner {
    pub(crate) pace: Pace,
    /// For how long two songs overlap that are not of one album. Zero is never.
    pub(crate) overlap: Duration,
    /// They are joined as they end and begin instead.
    pub(crate) by_ear: bool,
}

/// The first moments of a song.
#[derive(Debug, Default)]
enum Start {
    /// Not decoded yet.
    #[default]
    Unknown,
    Held(Beginning),
    /// They could not be decoded. Whether that is a fault is seen when it plays.
    Unheld,
}

/// One playing of a song.
#[derive(Debug)]
struct Take {
    /// Its name towards the sound engine and the fetcher. Never used twice.
    key: u64,
    /// The queue row.
    row: u64,
    track: Arc<Track>,
    origin: Origin,
    /// Where it begins.
    start: Duration,
    fetch: Fetch,
    level: Level,
    /// The rows of its album around it.
    album: Arc<[QueueItem]>,
    /// What it sounds with until its decoder is there.
    beginning: Start,
    /// The sound engine has it.
    loaded: bool,
    /// All of it is on this computer.
    whole: bool,
    /// When sound first came out.
    since: Option<Instant>,
    /// It sounds already, over the end of the song before.
    early: Option<Clock>,
    /// Where the person went, until sound comes from there. Until then the sound engine speaks of
    /// the place before.
    seeking: Option<Duration>,
    /// Why the download stopped, if it did.
    lost: Option<sung_net::Error>,
    /// It is the second try.
    again: bool,
}

impl Take {
    /// A song that nothing was done for yet.
    fn new(key: u64, Following { item, album, at }: Following, level: Level) -> Self {
        Self {
            key,
            row: item.key,
            track: item.track,
            origin: item.origin,
            start: at,
            fetch: Fetch::Asleep,
            level,
            album,
            beginning: Start::Unknown,
            loaded: false,
            whole: false,
            since: None,
            early: None,
            seeking: None,
            lost: None,
            again: false,
        }
    }

    /// Whether another program makes the sound.
    fn is_afar(&self) -> bool {
        matches!(self.fetch, Fetch::Afar)
    }

    /// Whether it plays this row from this place.
    fn is(&self, item: &QueueItem, at: Duration) -> bool {
        self.row == item.key && self.start == at
    }

    /// Whether nothing more arrives for it.
    fn is_settled(&self) -> bool {
        self.whole || matches!(self.fetch, Fetch::Afar | Fetch::Failed)
    }

    /// The file whose first moments are still to be decoded.
    fn unopened(&self) -> Option<PathBuf> {
        if self.loaded || !matches!(self.beginning, Start::Unknown) {
            return None;
        }
        match &self.fetch {
            Fetch::Here(path) => Some(path.clone()),
            Fetch::Arriving { feed, .. } => feed.whole(),
            _ => None,
        }
    }

    /// Its row, to be played once more.
    fn item(&self) -> QueueItem {
        QueueItem {
            key: self.row,
            track: Arc::clone(&self.track),
            origin: self.origin,
        }
    }
}

impl Manner {
    fn song(self, take: &Take, input: Input, gain: f32, join: Join) -> Song {
        Song {
            key: take.key,
            input,
            start: take.start,
            gain,
            pace: self.pace,
            overlap: join.overlap,
            blend: join.blend,
            // Whatever follows, and whether that may overlap, is not known yet.
            tail: if self.by_ear { LONGEST } else { self.overlap },
            beginning: match &take.beginning {
                Start::Held(beginning) => Some(beginning.clone()),
                Start::Unknown | Start::Unheld => None,
            },
        }
    }
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "each is something of its own that is so or not"
)]
#[derive(Debug)]
pub(crate) struct Player {
    /// First, so that dropping the player ends the downloads before `songs` waits for them.
    now: Option<Take>,
    /// The one that follows by itself, which is joined to the current one.
    next: Option<Take>,
    /// Those of `likely` that something was done for. No more than there are of those, once
    /// [`Self::follow_with`] has seen them.
    stock: Vec<Take>,
    /// The one whose first moments are being decoded, one at a time.
    opening: Option<(u64, Opening)>,
    audio: Audio,
    /// Plays what only Cider can, if there is one.
    remote: Option<Remote>,
    /// It has a song of ours, or was not told yet that there is none.
    remote_busy: bool,
    songs: Songs,
    levels: Levels,
    blends: Blends,
    /// What follows, as the queue says.
    following: Option<Following>,
    /// Where somebody may go instead, the likeliest first.
    likely: Vec<Likely>,
    manner: Manner,
    /// Songs that begin now are not remembered.
    private: bool,
    /// Whether sound is wanted.
    wanted: bool,
    status: Status,
    clock: Clock,
    devices: Arc<[Device]>,
    /// Where sound goes when nothing is chosen, and which outputs are at somebody's ears.
    route: Route,
    /// The one in use.
    outlet: Arc<Outlet>,
    /// What is done to the sound.
    shape: Shape,
    /// The current song has the same on both sides, as far as that was looked for.
    mono: bool,
    last_key: u64,
    /// Songs the sound engine has not said to be over: at most a few, because it says so for each.
    heard: HashMap<u64, (Arc<Track>, SystemTime)>,
    /// Emptied by the engine after each message.
    outcomes: VecDeque<Outcome>,
    inbox: Sender<Message>,
}

impl Player {
    pub(crate) fn new(
        audio: Audio,
        songs: Songs,
        levels: Levels,
        blends: Blends,
        inbox: Sender<Message>,
    ) -> Self {
        audio.list_devices();
        Self {
            audio,
            remote: None,
            remote_busy: false,
            songs,
            levels,
            blends,
            now: None,
            next: None,
            stock: Vec::new(),
            opening: None,
            following: None,
            likely: Vec::new(),
            manner: Manner::default(),
            private: false,
            wanted: false,
            status: Status::Idle,
            clock: stopped(Duration::ZERO),
            devices: Arc::default(),
            route: Route::default(),
            outlet: Arc::new(shaping::outlet(None, &[], &Route::default())),
            shape: Shape::default(),
            mono: false,
            last_key: 0,
            heard: HashMap::new(),
            outcomes: VecDeque::new(),
            inbox,
        }
    }

    fn takes_mut(&mut self) -> impl Iterator<Item = &mut Take> {
        let first = self.now.iter_mut().chain(&mut self.next);
        first.chain(&mut self.stock)
    }

    pub(crate) fn audio(&self) -> &Audio {
        &self.audio
    }

    /// Sets how loud everything is, 0 to 1.
    pub(crate) fn set_volume(&self, volume: f32) {
        self.audio.volume(volume);
        if let Some(remote) = &self.remote {
            remote.volume(volume);
        }
    }

    pub(crate) fn remote(&self) -> Option<&Remote> {
        self.remote.as_ref()
    }

    /// Plays Cider's songs through this from now on, or not at all. One that plays is paused.
    pub(crate) fn set_remote(&mut self, remote: Option<Remote>) {
        if self.is_afar() {
            self.pause();
            self.stop_sound();
        }
        self.unprepare();
        self.next = None;
        self.stock.clear();
        self.remote_busy = false;
        // Dropping the old one waits until its Cider is paused.
        self.remote = remote;
    }

    /// Whether another program makes the sound of the current song.
    fn is_afar(&self) -> bool {
        self.now.as_ref().is_some_and(Take::is_afar)
    }

    /// Ends the sound, whoever makes it.
    fn silence(&mut self) {
        self.audio.stop();
        self.let_go();
    }

    /// Ends what Cider does for us.
    fn let_go(&mut self) {
        if std::mem::take(&mut self.remote_busy)
            && let Some(remote) = &self.remote
        {
            remote.release();
        }
    }

    /// What the person adds to the level of songs, in dB.
    pub(crate) fn trims(&self) -> Vec<(TrackId, f32)> {
        self.levels.trims()
    }

    pub(crate) fn songs(&mut self) -> &mut Songs {
        &mut self.songs
    }

    pub(crate) fn status(&self) -> &Status {
        &self.status
    }

    pub(crate) fn clock(&self) -> Clock {
        self.clock
    }

    pub(crate) fn devices(&self) -> &Arc<[Device]> {
        &self.devices
    }

    pub(crate) fn outlet(&self) -> &Arc<Outlet> {
        &self.outlet
    }

    /// Whether the current song is known to have nothing in its middle alone.
    pub(crate) fn is_mono(&self) -> bool {
        self.mono && !self.is_afar()
    }

    /// Finds out which output is in use and makes the sound as it was chosen for that one.
    pub(crate) fn suit(&mut self, settings: &Settings) {
        let outlet = shaping::outlet(settings.output.as_deref(), &self.devices, &self.route);
        if *self.outlet != outlet {
            self.outlet = Arc::new(outlet);
        }
        let shape = shaping::shape(settings, settings.sound.fitted(&self.outlet.key));
        if self.shape != shape {
            self.shape = shape;
            self.mono &= shape.singer > 0.0;
            self.audio.shape(shape);
        }
    }

    /// The current song, with its length if that was found out since.
    pub(crate) fn track(&self) -> Option<&Arc<Track>> {
        self.now.as_ref().map(|take| &take.track)
    }

    /// Describes songs as they are now.
    pub(crate) fn renew(&mut self, new: &Renewed) {
        for take in self.takes_mut() {
            if let Some(track) = new.get(&take.track.id) {
                take.track = Arc::clone(track);
            }
        }
    }

    /// The current song by the name of this playing of it, whether it sounds now, and where it is.
    /// `None` until it has sounded.
    pub(crate) fn telling(&self) -> Option<Telling<'_>> {
        let take = self.now.as_ref().filter(|take| take.since.is_some())?;
        if !self.heard.contains_key(&take.key) {
            // It began in private, and stays so when that is over.
            return None;
        }
        Some(Telling {
            key: take.key,
            track: &take.track,
            clock: self.clock,
        })
    }

    /// The queue row that is current here.
    pub(crate) fn row(&self) -> Option<u64> {
        self.now.as_ref().map(|take| take.row)
    }

    /// Whether sound is wanted, whether or not it can be heard yet.
    pub(crate) fn is_wanted(&self) -> bool {
        self.wanted
    }

    pub(crate) fn position(&self) -> Duration {
        let length = self.track().and_then(|track| track.duration);
        self.clock.position(Instant::now(), length)
    }

    /// Ends the sound and everything under way. What was still playing is told to be over in the
    /// inbox before this returns; the songs that may concern are returned.
    pub(crate) fn end(self) -> HashMap<u64, (Arc<Track>, SystemTime)> {
        self.heard
    }

    /// Ends the sound of the current song, which stays on show.
    pub(crate) fn stop_sound(&mut self) {
        self.clock = stopped(self.position());
        self.silence();
        if let Some(take) = &mut self.now {
            take.loaded = false;
            take.fetch = Fetch::Asleep;
        }
    }

    /// The song is over and what follows is not known yet.
    pub(crate) fn wait(&mut self) {
        self.clock = stopped(self.position());
        self.status = Status::Loading;
    }

    /// When the current song ends, if it goes on playing as it does.
    pub(crate) fn ends_at(&self) -> Option<Instant> {
        let length = self.track()?.duration?;
        (self.clock.rate > 0.0)
            .then(|| self.clock.taken + self.takes(length.saturating_sub(self.clock.at)))
    }

    /// How long it takes to hear so much of a song.
    fn takes(&self, music: Duration) -> Duration {
        if self.is_afar() {
            return music;
        }
        music.div_f32(self.manner.pace.speed)
    }

    pub(crate) fn outcome(&mut self) -> Option<Outcome> {
        self.outcomes.pop_front()
    }

    // What the queue asks for.

    /// Plays a row.
    pub(crate) fn play(&mut self, row: Following) {
        self.wanted = true;
        let has_failed = |take: &Take| matches!(take.fetch, Fetch::Failed);
        let ready = self
            .next
            .take_if(|next| next.is(&row.item, row.at) && !has_failed(next));
        match ready.or_else(|| self.unstock(&row)) {
            Some(take) => self.enter(take),
            None => self.start(row),
        }
    }

    /// Shows a row without playing or fetching it.
    pub(crate) fn cue(&mut self, row: Following) {
        let at = row.at;
        self.stop();
        self.last_key += 1;
        self.now = Some(Take::new(self.last_key, row, Level::default()));
        self.status = Status::Paused;
        self.clock = stopped(at);
    }

    /// Fetches the song that was cued, so that it plays at once when somebody wants it. It is only
    /// decoded then.
    pub(crate) fn fetch_ahead(&mut self) {
        if self.wanted || !self.songs.is_generous() {
            return;
        }
        let Some(take) = &mut self.now else {
            return;
        };
        let is_here = self.songs.has(&take.track);
        if !matches!(take.fetch, Fetch::Asleep) || !is_here && take.track.source != Source::YouTube
        {
            return;
        }
        let mut level = self.levels.open(&take.track.id);
        self.levels.place(&mut level, &take.album, None);
        let asks = self.levels.asks(&level);
        // Why one cannot be had is said when it is wanted.
        if let Ok(fetch) = self.songs.begin(take.key, &take.track, None, asks) {
            stage(|| format!("song {}: looked for ahead of time", take.key));
            take.level = level;
            take.whole = matches!(fetch, Fetch::Here(_));
            take.fetch = fetch;
        }
    }

    /// Forgets the current song.
    pub(crate) fn stop(&mut self) {
        self.leave();
        self.silence();
        self.wanted = false;
        self.now = None;
        self.next = None;
        self.stock.clear();
        self.status = Status::Idle;
        self.clock = stopped(Duration::ZERO);
    }

    /// Says where the current song is left.
    fn leave(&mut self) {
        let at = self.position();
        if let Some(take) = &self.now {
            let track = Arc::clone(&take.track);
            self.outcomes.push_back(Outcome::Left(track, at));
        }
    }

    /// Says which row follows by itself and where somebody may go instead, the likeliest first, so
    /// that they can be made ready. Returns whether files of others may have gone for that.
    pub(crate) fn follow_with(
        &mut self,
        following: Option<Following>,
        mut likely: Vec<Likely>,
    ) -> bool {
        let follows = |take: &Take| {
            let row = following.as_ref();
            row.is_some_and(|row| take.is(&row.item, row.at))
        };
        if self.next.as_ref().is_some_and(|next| !follows(next)) {
            self.unprepare();
            self.set_aside();
        }
        if self.next.is_none()
            && let Some(row) = &following
        {
            self.next = self.unstock(row);
        }
        likely.retain(|likely| {
            let row = following.as_ref();
            row.is_none_or(|row| row.item.key != likely.item.key)
        });
        self.following = following;
        self.likely = likely;
        self.stock
            .retain(|take| self.likely.iter().any(|row| take.is(&row.item, row.at)));
        if let Some(key) = self.opening.as_ref().map(|(key, _)| *key)
            && self.find(key).is_none()
        {
            self.opening = None;
        }
        let now = self.now.iter().map(|now| &now.track.id);
        let following = self.following.iter().map(|row| &row.item.track.id);
        let likely = self.likely.iter().map(|row| &row.item.track.id);
        self.songs.hold(now.chain(following).chain(likely))
    }

    /// Puts the next song among those somebody may go to. The sound engine does not have it any
    /// more.
    fn set_aside(&mut self) {
        // One that sounded already is over now.
        if let Some(mut next) = self.next.take().filter(|next| next.early.is_none()) {
            next.loaded = false;
            self.stock.push(next);
        }
    }

    /// Takes what was made ready for a row and puts it where it is heard now. One that failed is
    /// tried anew.
    fn unstock(&mut self, row: &Following) -> Option<Take> {
        let at = self
            .stock
            .iter()
            .position(|take| take.is(&row.item, row.at))?;
        let mut take = self.stock.swap_remove(at);
        if matches!(take.fetch, Fetch::Failed) {
            return None;
        }
        take.album = Arc::clone(&row.album);
        self.place(&mut take);
        Some(take)
    }

    /// Finds out what a song is played after, which decides how loud it is.
    fn place(&self, take: &mut Take) {
        // The song before it on the album, if that is what plays.
        let before = self.now.as_ref().filter(|now| {
            let place = |key| take.album.iter().position(|item| item.key == key);
            place(now.row).is_some_and(|at| place(take.row) == Some(at + 1))
        });
        let before = before.map(|now| &now.level);
        self.levels.place(&mut take.level, &take.album, before);
    }

    /// Whether a song follows by itself.
    pub(crate) fn is_followed(&self) -> bool {
        self.following.is_some()
    }

    /// Takes the next song back from the sound engine. It is given again when it is time.
    fn unprepare(&mut self) {
        if let Some(next) = &mut self.next
            && std::mem::take(&mut next.loaded)
        {
            self.audio.prepare(None);
        }
    }

    /// Plays and joins songs like this from now on. Another speed is heard at once.
    pub(crate) fn set_manner(&mut self, manner: Manner) {
        let before = std::mem::replace(&mut self.manner, manner);
        if before == manner {
            return;
        }
        let is_heard = |now: &Take| now.loaded && !now.is_afar();
        if before.pace != manner.pace && self.now.as_ref().is_some_and(is_heard) {
            self.audio.pace(manner.pace, self.position());
        }
        self.unprepare();
        if self.blends.set_wanted(manner.by_ear) {
            self.measure_all();
        }
        if before.pace != manner.pace {
            self.opening = None;
            for take in self.takes_mut() {
                take.beginning = Start::Unknown;
            }
        }
    }

    /// Remembers nothing of what plays from now on, the current song included, or does again
    /// from the next song on.
    pub(crate) fn set_private(&mut self, private: bool) {
        self.private = private;
        if private {
            self.heard.clear();
        }
    }

    /// Whether it plays or will as soon as it can.
    pub(crate) fn is_going(&self) -> bool {
        self.wanted && !matches!(self.status, Status::Failed(_))
    }

    pub(crate) fn toggle(&mut self) {
        if self.is_going() {
            self.pause();
            return;
        }
        let at = self.position();
        let Some(take) = &self.now else {
            return;
        };
        self.wanted = true;
        stage(|| "play was asked for".to_owned());
        if take.loaded && take.is_afar() {
            if let Some(remote) = &self.remote {
                remote.play();
            }
            self.status = if take.since.is_some() {
                Status::Playing
            } else {
                Status::Loading
            };
        } else if take.loaded {
            self.audio.play();
            self.status = Status::Playing;
        } else if matches!(take.fetch, Fetch::Asleep | Fetch::Failed) {
            let (item, album) = (take.item(), Arc::clone(&take.album));
            self.start(Following { item, album, at });
        } else {
            self.status = Status::Loading;
            self.load();
        }
    }

    pub(crate) fn pause(&mut self) {
        if self.now.is_none() || !self.wanted {
            return;
        }
        self.clock = stopped(self.position());
        self.leave();
        self.wanted = false;
        self.audio.pause();
        if self.remote_busy
            && let Some(remote) = &self.remote
        {
            remote.pause();
        }
        if !matches!(self.status, Status::Failed(_)) {
            self.status = Status::Paused;
        }
    }

    pub(crate) fn seek(&mut self, to: Duration) {
        let Some(take) = &mut self.now else {
            return;
        };
        let to = take.track.duration.map_or(to, |length| to.min(length));
        if take.loaded && take.is_afar() {
            if let Some(remote) = &self.remote {
                remote.seek(to);
            }
        } else if take.loaded {
            take.seeking = Some(to);
            self.audio.seek(to);
        } else {
            take.start = to;
        }
        self.clock = stopped(to);
    }

    // Songs.

    /// Fetches a song and makes it current.
    fn start(&mut self, row: Following) {
        let (take, problem) = self.take(row, None);
        self.enter_or_fail(take, problem);
    }

    fn enter_or_fail(&mut self, take: Take, problem: Option<Problem>) {
        self.enter(take);
        if let Some(problem) = problem {
            self.fail(problem);
        }
    }

    /// Begins to fetch a song. `retry` holds the level it was played with until it broke off, and
    /// what has to be different.
    fn take(
        &mut self,
        row: Following,
        retry: Option<(Level, Option<Another>)>,
    ) -> (Take, Option<Problem>) {
        self.last_key += 1;
        let key = self.last_key;
        let mut take = Take::new(key, row, Level::default());
        take.again = retry.is_some();
        let another = if let Some((level, another)) = retry {
            take.level = level;
            another
        } else {
            take.level = self.levels.open(&take.track.id);
            self.place(&mut take);
            None
        };
        let asks = self.levels.asks(&take.level);
        let begun = self.songs.begin(key, &take.track, another, asks);
        stage(|| match &begun {
            Ok(Fetch::Here(_)) => format!("song {key}: it is here"),
            Ok(_) => format!("song {key}: asked where it is"),
            Err(problem) => format!("song {key}: cannot be had, {problem:?}"),
        });
        let (fetch, problem) = match begun {
            Ok(Fetch::Afar) if self.remote.is_none() => {
                let text = tr!("Cider is not connected. It is in Settings");
                (Fetch::Failed, Some(Problem::Other(text.into())))
            }
            Ok(fetch) => (fetch, None),
            Err(problem) => (Fetch::Failed, Some(problem)),
        };
        take.whole = matches!(fetch, Fetch::Here(_));
        take.fetch = fetch;
        (take, problem)
    }

    /// Makes a song current in place of the one before.
    fn enter(&mut self, mut take: Take) {
        self.leave();
        self.clock = match take.early.take() {
            Some(clock) if self.wanted => {
                take.since = Some(Instant::now());
                clock
            }
            _ => stopped(take.start),
        };
        self.status = match (self.wanted, take.loaded) {
            // It was prepared and follows without a gap, so nobody waits.
            (true, true) => Status::Playing,
            (true, false) => Status::Loading,
            (false, _) => Status::Paused,
        };
        let waits = take.fetch.input().is_none() && !take.is_afar();
        self.now = Some(take);
        // Somebody may still go there.
        self.set_aside();
        if waits {
            // The old one falls silent now, not when this one has arrived.
            self.silence();
        } else {
            self.load();
        }
    }

    /// Gives the current song to the sound engine if it is wanted and can begin.
    fn load(&mut self) {
        if !self.wanted {
            return;
        }
        let is_afar = self.is_afar();
        let Some(take) = &mut self.now else {
            return;
        };
        let input = take.fetch.input();
        if input.is_none() && !is_afar {
            return;
        }
        take.loaded = true;
        stage(|| format!("song {}: given to the sound engine", take.key));
        if !self.private {
            self.heard
                .insert(take.key, (Arc::clone(&take.track), SystemTime::now()));
        }
        let Some(input) = input else {
            self.audio.stop();
            if let Some(remote) = &self.remote {
                self.remote_busy = true;
                remote.load(sung_cider::Song {
                    key: take.key,
                    track: Arc::clone(&take.track),
                    start: take.start,
                });
                remote.play();
            }
            return;
        };
        let gain = self.levels.factor(&mut take.level);
        self.audio
            .load(self.manner.song(take, input, gain, Join::default()));
        let key = take.key;
        self.let_go();
        self.measure(key);
        self.audio.play();
    }

    /// Measures a song if all of it is here.
    fn measure(&mut self, key: u64) {
        let Some(take) = self.find(key) else {
            return;
        };
        let path = match &take.fetch {
            Fetch::Here(path) => Some(path.clone()),
            Fetch::Arriving { feed, .. } => feed.whole(),
            _ => None,
        };
        let id = take.track.id.clone();
        if let Some(path) = path {
            self.levels.measure(&id, path.clone());
            self.blends.measure(&id, path);
        }
    }

    /// It was found out how a song begins and ends, or could not be. The next one is told its join
    /// anew if it is not heard yet.
    pub(crate) fn looked(&mut self, id: &TrackId, answer: &Result<sung_audio::Edges, AudioError>) {
        self.blends.measured(id, answer);
        let first = self.now.iter().chain(&self.next);
        if first.into_iter().any(|take| take.track.id == *id) {
            self.unprepare();
        }
    }

    /// Plays every song as loud as this from now on, or as it is. Asked for, this is heard at once.
    pub(crate) fn set_aim(&mut self, aim: Option<Loudness>) {
        if !self.levels.set_aim(aim) {
            return;
        }
        for take in self.now.iter_mut().chain(&mut self.next) {
            if take.loaded && !take.is_afar() {
                let factor = self.levels.factor_again(&mut take.level);
                self.audio.gain(take.key, factor);
            }
        }
        self.measure_all();
    }

    /// Measures the songs that are here, as far as that was not done.
    fn measure_all(&mut self) {
        let keys: Vec<_> = self.takes_mut().map(|take| take.key).collect();
        for key in keys {
            self.measure(key);
        }
    }

    /// Plays one song louder or quieter than it is from now on, in decibels.
    pub(crate) fn set_trim(&mut self, id: &TrackId, trim: f32) {
        self.levels.set_trim(id, trim);
        let first = self.now.iter_mut().chain(&mut self.next);
        for take in first.chain(&mut self.stock) {
            if take.track.id != *id {
                continue;
            }
            take.level.set_trim(self.levels.trim(id));
            if take.loaded && !take.is_afar() {
                let factor = self.levels.factor(&mut take.level);
                self.audio.gain(take.key, factor);
            }
        }
    }

    /// What the person adds to the level of the current song, in decibels.
    pub(crate) fn trim(&self) -> f32 {
        self.track()
            .map_or(0.0, |track| self.levels.trim(&track.id))
    }

    /// A song was measured, or could not be.
    pub(crate) fn measured(
        &mut self,
        id: &TrackId,
        answer: Result<sung_audio::Loudness, AudioError>,
    ) {
        let Some(loudness) = self.levels.measured(id, answer) else {
            return;
        };
        for take in self.takes_mut() {
            if take.track.id == *id {
                take.level.measured(loudness);
            }
        }
        // The sound engine may have the next song already. Nobody hears it yet, so nothing moves.
        if let Some(next) = &mut self.next
            && next.track.id == *id
            && next.loaded
        {
            let factor = self.levels.factor_again(&mut next.level);
            self.audio.gain(next.key, factor);
        }
    }

    fn fail(&mut self, problem: Problem) {
        self.clock = stopped(self.position());
        self.silence();
        if let Some(take) = &mut self.now {
            take.fetch = Fetch::Failed;
            take.loaded = false;
        }
        self.status = Status::Failed(problem.clone());
        self.outcomes.push_back(Outcome::Failed(problem));
    }

    fn find(&mut self, key: u64) -> Option<&mut Take> {
        self.takes_mut().find(|take| take.key == key)
    }

    fn is_seeking(&self) -> bool {
        self.now.as_ref().is_some_and(|take| take.seeking.is_some())
    }

    fn is_now(&self, key: u64) -> bool {
        self.now.as_ref().is_some_and(|take| take.key == key)
    }

    /// Whether Cider has the current song, and it is this one.
    fn is_heard_afar(&self, key: u64) -> bool {
        let is_it = |take: &Take| take.key == key && take.loaded && take.is_afar();
        self.now.as_ref().is_some_and(is_it)
    }

    // Answers.

    /// The address of a song arrived, or did not.
    pub(crate) fn resolved(&mut self, key: u64, answer: Result<Sound, Problem>) {
        let Some(track) = self.find(key).map(|take| Arc::clone(&take.track)) else {
            return;
        };
        stage(|| match &answer {
            Ok(sound) => format!("song {key}: {}", sound.how),
            Err(problem) => format!("song {key}: not found, {problem:?}"),
        });
        let fetch = answer.and_then(|sound| {
            let (length, loudness) = (sound.duration, sound.loudness);
            let fetch = self.songs.download(key, &track, sound);
            fetch
                .map(|fetch| (fetch, length, loudness))
                .map_err(|error| Problem::Other(error.to_string().into()))
        });
        match fetch {
            Ok((fetch, length, loudness)) => {
                if let Some(take) = self.find(key) {
                    take.fetch = fetch;
                    if let Some(loudness) = loudness {
                        take.level.said(loudness);
                    }
                    learn_length(take, length);
                }
                if self.is_now(key) {
                    self.load();
                }
            }
            Err(_) if self.is_ahead(key) => self.sleep(),
            Err(problem) if self.is_now(key) => self.fail(problem),
            // It is tried again when it is its turn, and only then said.
            Err(_) => self.spoil(key),
        }
    }

    /// A download ended.
    pub(crate) fn fetched(&mut self, key: u64, answer: Result<(), sung_net::Error>) {
        let is_now = self.is_now(key);
        stage(|| match &answer {
            Ok(()) => format!("song {key}: all of it is here"),
            Err(error) => format!("song {key}: the download broke off, {error}"),
        });
        let expired = answer.as_ref().is_err_and(sung_net::Error::is_expired);
        if expired && (self.is_ahead(key) || !is_now) && self.address_anew(key) {
            return;
        }
        if answer.is_err() && self.is_ahead(key) {
            self.sleep();
            return;
        }
        let Some(take) = self.find(key) else {
            return;
        };
        match answer {
            Ok(()) => {
                take.whole = true;
                self.measure(key);
            }
            // What has arrived is played first. The sound engine says when that is over.
            Err(error) if is_now => take.lost = Some(error),
            Err(_) => self.spoil(key),
        }
    }

    /// Whether this is the current song, which nobody waits for.
    fn is_ahead(&self, key: u64) -> bool {
        let is_it = |take: &Take| take.key == key && !take.loaded;
        !self.wanted && self.now.as_ref().is_some_and(is_it)
    }

    /// Looks once more for a song that nobody waits for yet and whose address stopped working.
    /// Returns whether there is hope.
    fn address_anew(&mut self, key: u64) -> bool {
        let takes = self.now.iter_mut().chain(&mut self.next);
        let mut takes = takes.chain(&mut self.stock);
        let Some(take) = takes.find(|take| take.key == key && !take.again) else {
            return false;
        };
        let (wanted, asks) = (Some(Another::Address), self.levels.asks(&take.level));
        let Ok(fetch) = self.songs.begin(key, &take.track, wanted, asks) else {
            return false;
        };
        take.again = true;
        take.fetch = fetch;
        if std::mem::take(&mut take.loaded) {
            self.audio.prepare(None);
        }
        true
    }

    /// The current song could not be fetched ahead of time. It is tried again when it is wanted.
    fn sleep(&mut self) {
        if let Some(take) = &mut self.now {
            take.fetch = Fetch::Asleep;
        }
    }

    /// A song that was made ready will not do as it is.
    fn spoil(&mut self, key: u64) {
        let mut takes = self.next.iter_mut().chain(&mut self.stock);
        if let Some(take) = takes.find(|take| take.key == key) {
            take.fetch = Fetch::Failed;
            if std::mem::take(&mut take.loaded) {
                self.audio.prepare(None);
            }
        }
    }

    /// Something happened to the sound.
    pub(crate) fn sound(&mut self, event: Event) {
        match event {
            Event::Sounding {
                key,
                at,
                heard,
                rate,
            } if self.is_now(key) => {
                if let Some(take) = &mut self.now {
                    if take.since.is_none() {
                        stage(|| format!("song {key}: heard"));
                    }
                    take.since.get_or_insert_with(Instant::now);
                    take.seeking.take_if(|to| to.abs_diff(at) < ONE_FRAME);
                }
                // A pause may have been asked for since. It is on its way.
                if self.wanted {
                    self.status = Status::Playing;
                    if !self.is_seeking() {
                        self.clock = Clock {
                            at,
                            taken: heard,
                            rate,
                        };
                    }
                }
            }
            // The next song began over the end of this one, which is as good as over. That it is
            // comes later, and is only for the history.
            Event::Sounding {
                key,
                at,
                heard,
                rate,
            } => {
                let next = self.next.as_mut();
                if let Some(next) = next.filter(|next| next.key == key && next.loaded) {
                    next.early = Some(Clock {
                        at,
                        taken: heard,
                        rate,
                    });
                    self.outcomes.push_back(Outcome::Ended);
                }
            }
            Event::Paused { key, at } if self.is_now(key) && !self.wanted => {
                if !self.is_seeking() {
                    self.clock = stopped(at);
                }
            }
            Event::Waiting { key, at } if self.is_now(key) => {
                stage(|| format!("song {key}: waits for more of it"));
                if !self.is_seeking() {
                    self.clock = stopped(at);
                }
                if self.wanted {
                    self.status = Status::Loading;
                }
            }
            Event::Over {
                key,
                listened,
                finished,
            } => self.over(key, listened, finished),
            Event::Broken { key, at, error } => self.broken(key, at, error),
            Event::Length(key, length) => {
                if let Some(take) = self.find(key) {
                    learn_length(take, Some(length));
                }
            }
            Event::Devices(devices) => {
                self.devices = devices
                    .into_iter()
                    .map(|device| Device {
                        id: device.id,
                        name: device.name,
                    })
                    .collect();
            }
            Event::Route(route) => self.route = route,
            Event::Mono(mono) => self.mono = mono,
            Event::NoOutput(error) => {
                self.pause();
                self.outcomes
                    .push_back(Outcome::NoOutput(error.to_string()));
            }
            Event::Unplugged => self.outcomes.push_back(Outcome::Unplugged),
            // About a song that was replaced since.
            Event::Paused { .. } | Event::Waiting { .. } => {}
        }
    }

    /// Something happened in Cider. Somebody may have done that in its own window, and that counts
    /// as much as what is done here.
    pub(crate) fn afar(&mut self, event: &Afar) {
        match *event {
            Afar::Sounding { key, at, taken } if self.is_heard_afar(key) => {
                if let Some(take) = &mut self.now {
                    take.since.get_or_insert_with(Instant::now);
                }
                self.wanted = true;
                self.status = Status::Playing;
                let rate = 1.0;
                self.clock = Clock { at, taken, rate };
            }
            Afar::Paused { key, at } if self.is_heard_afar(key) => {
                self.clock = stopped(at);
                if std::mem::take(&mut self.wanted) {
                    self.leave();
                }
                self.status = Status::Paused;
            }
            Afar::Taken { key, at } if self.is_heard_afar(key) => {
                self.clock = stopped(at);
                self.leave();
                self.stop_sound();
                self.status = Status::Paused;
                if std::mem::take(&mut self.wanted) {
                    self.outcomes.push_back(Outcome::Taken);
                }
            }
            Afar::Broken { key, at, trouble } if self.is_heard_afar(key) => {
                self.clock = stopped(at);
                if self.wanted {
                    self.fail(trouble.into());
                } else {
                    // Nobody waits for it. It is loaded anew when somebody does.
                    self.stop_sound();
                }
            }
            Afar::Length(key, length) => {
                if let Some(take) = self.find(key) {
                    learn_length(take, Some(length));
                }
            }
            Afar::Over {
                key,
                listened,
                finished,
            } => self.over(key, listened, finished),
            // About a song that was replaced since, or for the engine.
            Afar::Sounding { .. }
            | Afar::Paused { .. }
            | Afar::Taken { .. }
            | Afar::Broken { .. }
            | Afar::Restore(_) => {}
        }
    }

    fn over(&mut self, key: u64, listened: Duration, finished: bool) {
        let heard = self.heard.remove(&key);
        if let Some(play) = heard.and_then(|song| worth_keeping(song, listened, finished)) {
            self.outcomes.push_back(Outcome::Heard(play));
        }
        if finished && self.is_now(key) {
            self.outcomes.push_back(Outcome::Ended);
        }
    }

    fn broken(&mut self, key: u64, at: Duration, error: AudioError) {
        if !self.is_now(key) {
            if matches!(error, AudioError::Decode(_))
                && let Some(track) = self.find(key).map(|take| Arc::clone(&take.track))
            {
                self.songs.forget(&track);
            }
            return self.spoil(key);
        }
        let Some(take) = &mut self.now else {
            return;
        };
        let lost = take.lost.take();
        let (item, track, tried) = (take.item(), Arc::clone(&take.track), take.again);
        let album = Arc::clone(&take.album);
        let was_cached = matches!(take.fetch, Fetch::Here(_));
        let start = at.max(take.start);
        let expired = lost.as_ref().is_some_and(sung_net::Error::is_expired);
        let unreadable = lost.is_none() && matches!(error, AudioError::Decode(_));
        let is_ours = matches!(
            track.source,
            Source::YouTube | Source::Subsonic | Source::Jellyfin
        );
        if unreadable && is_ours {
            self.songs.forget(&track);
        }
        // The music server has one format only.
        let has_more = was_cached || track.source == Source::YouTube;
        if !tried && is_ours && (expired || unreadable && has_more) {
            // An old address gets a new one, an old file is fetched anew, and a fresh one that
            // cannot be read is asked for in the other format.
            let another = if !unreadable {
                Some(Another::Address)
            } else if was_cached {
                None
            } else {
                Some(Another::Format)
            };
            let level = self.now.take().map_or_default(|take| take.level);
            let row = Following {
                item,
                album,
                at: start,
            };
            let (take, problem) = self.take(row, Some((level, another)));
            self.enter_or_fail(take, problem);
            return;
        }
        self.clock = stopped(at);
        self.fail(match (lost, error) {
            (Some(sung_net::Error::Offline(_)), _) | (None, AudioError::Cut) => Problem::Offline,
            (Some(error), _) if error.is_expired() => Problem::Unavailable,
            (Some(error), _) => Problem::Other(error.to_string().into()),
            (None, AudioError::Missing(name)) => Problem::Missing(name.into()),
            (None, error) => Problem::Other(error.to_string().into()),
        });
    }

    // The songs to come.

    /// The first moments of a song were decoded, or could not be.
    pub(crate) fn opened(&mut self, key: u64, answer: Result<Beginning, AudioError>) {
        self.opening.take_if(|(opening, _)| *opening == key);
        stage(|| {
            format!(
                "song {key}: its first moments are {}",
                if answer.is_ok() {
                    "held"
                } else {
                    "not to be had"
                }
            )
        });
        if let Some(take) = self.find(key) {
            take.beginning = answer.map_or(Start::Unheld, Start::Held);
        }
    }

    /// Has the first moments of the songs that are here decoded, one after the other.
    fn open_more(&mut self) {
        while self.opening.is_none() {
            let takes = self.now.iter().chain(&self.next).chain(&self.stock);
            let mut unopened = takes.filter_map(|take| Some((take, take.unopened()?)));
            let Some((take, path)) = unopened.next() else {
                return;
            };
            let (key, inbox) = (take.key, self.inbox.clone());
            let opening = Opening::start(&path, take.start, self.manner.pace, move |answer| {
                let _ = inbox.send(Message::Opened(key, answer));
            });
            match opening {
                Ok(opening) => self.opening = Some((key, opening)),
                // Without a thread for it, it starts as any other.
                Err(_) => {
                    if let Some(take) = self.find(key) {
                        take.beginning = Start::Unheld;
                    }
                }
            }
        }
    }

    /// The first row somebody may go to that something has to be done for, once everything before
    /// it is done.
    fn lacking(&self) -> Option<&Likely> {
        let is_done = |take: &Take| take.is_settled();
        if !self.now.as_ref().is_some_and(is_done) {
            return None;
        }
        let next_is_done = match &self.next {
            Some(next) => is_done(next),
            None => self.following.is_none(),
        };
        if !next_is_done || !self.stock.iter().all(is_done) {
            return None;
        }
        self.likely.iter().find(|row| {
            let has = self.stock.iter().any(|take| take.is(&row.item, row.at));
            !has && (row.fetches && self.songs.is_generous() || self.songs.has(&row.item.track))
        })
    }

    /// When [`Self::prepare`] has something to do. `None` while it waits for something else.
    pub(crate) fn prepare_at(&self) -> Option<Instant> {
        let now = self.now.as_ref()?;
        if self.clock.rate <= 0.0 {
            return None;
        }
        // The moment when only so much time is left.
        let left = |ahead: Duration| {
            let left = now.track.duration?.saturating_sub(self.clock.at);
            Some(self.clock.taken + self.takes(left).saturating_sub(ahead))
        };
        let is_here = now.whole || now.is_afar();
        let others = now.since.filter(|_| self.lacking().is_some());
        let next = match &self.next {
            // The line is for the current song until it is here. Then the next one is fetched, so
            // that whoever wants it has it at once. Someone who skips through a list faster than
            // that causes no requests for songs that are never heard.
            None if is_here && self.following.is_some() => now.since,
            // Cider does not end a song to the sample, so nothing is to follow it that closely.
            Some(next) if !now.is_afar() && !next.loaded && next.fetch.input().is_some() => {
                let ahead = DECODE_AHEAD + self.join(now, next).overlap;
                Some(left(ahead).unwrap_or(self.clock.taken))
            }
            _ => None,
        };
        others.into_iter().chain(next).min()
    }

    /// For how long the end of `now` sounds with the beginning of `next`. An album is one piece,
    /// and a song that follows by itself has a beginning that was not chosen to be missed.
    ///
    /// By ear nothing is missed of a beginning, so that is for all songs but those of an album.
    fn join(&self, now: &Take, next: &Take) -> Join {
        let by_ear = self.manner.by_ear;
        let is_afar = now.is_afar() || next.is_afar();
        let is_chosen = by_ear || next.origin != Origin::Autoplay;
        if is_afar || !is_chosen || same_album(&now.track, &next.track) {
            return Join::default();
        }
        // Half of a song at least is heard alone.
        let half = |take: &Take| {
            let length = take.track.duration.unwrap_or_default();
            self.takes(length.saturating_sub(take.start)) / 2
        };
        let most = half(now).min(half(next));
        if by_ear {
            let edges = |take: &Take| {
                let edges = self.blends.edges(&take.track.id);
                Edges {
                    before: self.takes(edges.before),
                    rises: self.takes(edges.rises),
                    fades: self.takes(edges.fades),
                    after: self.takes(edges.after),
                }
            };
            return blending::join(edges(now), edges(next), most);
        }
        let overlap = self.manner.overlap;
        Join {
            overlap: if most >= overlap {
                overlap
            } else {
                Duration::ZERO
            },
            ..Join::default()
        }
    }

    /// Fetches or decodes the songs to come if it is time.
    pub(crate) fn prepare(&mut self) {
        self.open_more();
        while self.prepare_at().is_some_and(|at| at <= Instant::now()) {
            if let Some(Likely { item, at, .. }) = self.lacking().cloned() {
                // Where it stands is found out when somebody goes there.
                let album = Arc::default();
                // If this fails it is said when it is its turn.
                let (take, _) = self.take(Following { item, album, at }, None);
                let (key, whole) = (take.key, take.whole);
                self.stock.push(take);
                if whole {
                    self.measure(key);
                }
            } else if let Some(mut next) = self.next.take() {
                let join = self.now.as_ref().map(|now| self.join(now, &next));
                // One that was ready while the current song was still on its way was put behind it
                // before it was known how loud that is.
                self.place(&mut next);
                let input = next.fetch.input();
                let next = self.next.insert(next);
                let (Some(join), Some(input)) = (join, input) else {
                    return;
                };
                next.loaded = true;
                let gain = self.levels.factor(&mut next.level);
                let song = self.manner.song(next, input, gain, join);
                self.audio.prepare(Some(song));
            } else if let Some(row) = self.following.clone() {
                // If this fails it is said when it is its turn.
                let (take, _) = self.take(row, None);
                let (key, whole) = (take.key, take.whole);
                self.next = Some(take);
                if whole {
                    self.measure(key);
                }
            }
        }
    }
}

/// An entry for the history, unless the song was only passed by.
pub(crate) fn worth_keeping(
    (track, at): (Arc<Track>, SystemTime),
    listened: Duration,
    finished: bool,
) -> Option<Play> {
    (finished || listened >= HEARD).then_some(Play {
        track,
        at,
        listened,
        finished,
    })
}

fn stopped(at: Duration) -> Clock {
    Clock {
        at,
        taken: Instant::now(),
        rate: 0.0,
    }
}

/// Fills in the length of a song whose source did not say it.
fn learn_length(take: &mut Take, length: Option<Duration>) {
    if take.track.duration.is_none() && length.is_some_and(|length| !length.is_zero()) {
        let mut track = (*take.track).clone();
        track.duration = length;
        take.track = Arc::new(track);
    }
}
