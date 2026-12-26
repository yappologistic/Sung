//! What Cider is doing for us, worked out from what it was asked and what it says.
//!
//! Pure: the time is an argument, requests are returned. Apple's player takes a moment to start,
//! to pause and to seek, and says so only once it has. For [`SETTLING`] after a request a reading
//! that disagrees with it is the request still taking hold; after that what Cider says counts.
//! Somebody may use Cider's own window at any time, and that is followed and never fought.

use std::sync::Arc;
use std::time::{Duration, Instant};

use sung_model::Track;

use crate::Trouble;
use crate::rows::PlayParams;

/// How often Cider is read while it plays for us.
const PLAYING: Duration = Duration::from_secs(1);
/// How often while it is paused, for somebody who goes on in its own window, and how long.
const PAUSED: Duration = Duration::from_secs(2);
const PAUSED_FOR: Duration = Duration::from_secs(60);
/// How often after that. A question to a program on this computer costs a millisecond.
const FORGOTTEN: Duration = Duration::from_secs(15);
/// The first look after a song was asked for.
const FIRST: Duration = Duration::from_millis(300);
const SETTLING: Duration = Duration::from_secs(3);
/// A song that has not begun by then does not.
const PATIENCE: Duration = Duration::from_secs(20);
/// Readings in a row that may fail.
const MISSES: u8 = 3;
/// When something else is there and the song was this close to its end, it ended.
const NEAR_END: Duration = Duration::from_secs(4);
/// When it stands still this close to its end, it ended.
const AT_END: Duration = Duration::from_millis(1500);
/// The end is looked for this long after it is due, not a second later.
const AFTER_END: Duration = Duration::from_millis(150);
/// A clock that is off by less is left alone. Each correction is a change for everybody who
/// shows the position.
const DRIFT: Duration = Duration::from_millis(200);
/// A song that is to begin before this just begins.
const TOP: Duration = Duration::from_secs(1);

/// One song to play.
#[derive(Clone, Debug)]
pub struct Song {
    /// Names this playing of it in events.
    pub key: u64,
    /// The song.
    pub track: Arc<Track>,
    /// Where to begin.
    pub start: Duration,
}

/// What happened. The same things that the sound engine tells of its songs, and in the same
/// order: [`Self::Over`] comes exactly once for every song that was loaded, and is the last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// It is heard from here on.
    Sounding {
        /// Which.
        key: u64,
        /// The place at `taken`.
        at: Duration,
        /// When that was.
        taken: Instant,
    },
    /// It stands still here.
    Paused {
        /// Which.
        key: u64,
        /// Where.
        at: Duration,
    },
    /// Somebody plays something else in Cider itself. The song is given up without a word to
    /// Cider, and [`Self::Over`] follows.
    Taken {
        /// Which.
        key: u64,
        /// Where it was.
        at: Duration,
    },
    /// It cannot go on, and [`Self::Over`] follows.
    Broken {
        /// Which.
        key: u64,
        /// Where.
        at: Duration,
        /// Why.
        trouble: Trouble,
    },
    /// Its exact length.
    Length(u64, Duration),
    /// It is over.
    Over {
        /// Which.
        key: u64,
        /// How much of it was heard.
        listened: Duration,
        /// Whether it reached its end.
        finished: bool,
    },
    /// Whether Cider's own autoplay has to be turned on again when we are done. To be kept, so
    /// that it is done after a crash as well.
    Restore(bool),
}

/// What to ask Cider.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Ask {
    /// To play a song from its start.
    Start(Arc<str>),
    Play,
    Pause,
    Seek(Duration),
}

/// What Cider says it is doing.
#[derive(Clone, Debug, Default)]
pub(crate) struct Reading {
    /// The song it has, if any.
    pub(crate) song: Option<PlayParams>,
    pub(crate) title: Option<String>,
    pub(crate) at: Duration,
    pub(crate) length: Option<Duration>,
    pub(crate) playing: bool,
}

#[derive(Debug)]
struct Current {
    key: u64,
    remote: Arc<str>,
    title: Arc<str>,
    length: Option<Duration>,
    /// The place when `since` was taken, or while it stands still.
    base: Duration,
    /// `Some` while it is heard.
    since: Option<Instant>,
    /// Whether it should be heard.
    wanted: bool,
    /// It was asked for then and has not begun.
    starting: Option<Instant>,
    /// How much was heard before `since`.
    listened: Duration,
}

impl Current {
    fn at(&self, now: Instant) -> Duration {
        let passed = self.since.map(|since| now.saturating_duration_since(since));
        let at = self.base + passed.unwrap_or_default();
        self.length.map_or(at, |length| at.min(length))
    }

    /// Goes on from another place, heard or not.
    fn put(&mut self, at: Duration, heard: bool, now: Instant) {
        if let Some(since) = self.since {
            self.listened += now.saturating_duration_since(since);
        }
        self.base = at;
        self.since = heard.then_some(now);
    }

    fn is_in(&self, reading: &Reading) -> bool {
        let Some(song) = &reading.song else {
            return false;
        };
        let ids = [&song.id, &song.catalog_id];
        if ids.iter().all(|id| id.is_none()) {
            return reading.title.as_deref() == Some(&*self.title);
        }
        ids.into_iter().flatten().any(|id| **id == *self.remote)
    }

    fn is_within(&self, far: Duration, at: Duration) -> bool {
        self.length
            .is_some_and(|length| length.saturating_sub(at) <= far)
    }

    fn sounding(&self, at: Duration, taken: Instant) -> Event {
        Event::Sounding {
            key: self.key,
            at,
            taken,
        }
    }
}

/// Events for the player and questions for Cider, in the order they came up.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Outcome {
    pub(crate) events: Vec<Event>,
    pub(crate) asks: Vec<Ask>,
}

impl Outcome {
    fn tell(event: Event) -> Self {
        Self {
            events: vec![event],
            asks: Vec::new(),
        }
    }

    fn ask(ask: Ask) -> Self {
        Self {
            events: Vec::new(),
            asks: vec![ask],
        }
    }
}

/// One song at a time.
#[derive(Debug, Default)]
pub(crate) struct Driver {
    current: Option<Current>,
    /// When Cider was last asked to do something.
    asked: Option<Instant>,
    /// When it is read next.
    look: Option<Instant>,
    misses: u8,
}

impl Driver {
    pub(crate) fn is_active(&self) -> bool {
        self.current.is_some()
    }

    /// When Cider has to be read, if at all.
    pub(crate) fn look_at(&self) -> Option<Instant> {
        self.look.filter(|_| self.is_active())
    }

    // What the player wants.

    pub(crate) fn load(&mut self, song: &Song, wanted: bool, now: Instant) -> Outcome {
        let events = self.give_up(false, now);
        let remote = Arc::clone(&song.track.remote);
        self.current = Some(Current {
            key: song.key,
            remote: Arc::clone(&remote),
            title: Arc::clone(&song.track.title),
            length: song.track.duration,
            base: song.start,
            since: None,
            wanted,
            starting: Some(now),
            listened: Duration::ZERO,
        });
        self.asked(now);
        self.look = Some(now + FIRST);
        self.misses = 0;
        Outcome {
            events,
            asks: vec![Ask::Start(remote)],
        }
    }

    pub(crate) fn play(&mut self, now: Instant) -> Outcome {
        let Some(current) = self.current.as_mut().filter(|current| !current.wanted) else {
            return Outcome::default();
        };
        current.wanted = true;
        if current.starting.is_some() {
            return Outcome::default();
        }
        current.put(current.base, true, now);
        let event = current.sounding(current.base, now);
        self.asked(now);
        self.look = Some(now + PLAYING);
        Outcome {
            events: vec![event],
            asks: vec![Ask::Play],
        }
    }

    pub(crate) fn pause(&mut self, now: Instant) -> Outcome {
        let Some(current) = self.current.as_mut().filter(|current| current.wanted) else {
            return Outcome::default();
        };
        current.wanted = false;
        let at = current.at(now);
        current.put(at, false, now);
        let key = current.key;
        self.asked(now);
        self.look = Some(now + PAUSED);
        Outcome {
            events: vec![Event::Paused { key, at }],
            asks: vec![Ask::Pause],
        }
    }

    pub(crate) fn seek(&mut self, to: Duration, now: Instant) -> Outcome {
        let Some(current) = &mut self.current else {
            return Outcome::default();
        };
        if current.starting.is_some() {
            // It goes there once it has begun.
            current.base = to;
            return Outcome::default();
        }
        let heard = current.since.is_some();
        current.put(to, heard, now);
        let events = heard.then(|| current.sounding(to, now));
        self.asked(now);
        Outcome {
            events: events.into_iter().collect(),
            asks: vec![Ask::Seek(to)],
        }
    }

    /// Lets go of the song, because the player has another one or none.
    pub(crate) fn release(&mut self, now: Instant) -> Outcome {
        let sounds = self
            .current
            .as_ref()
            .is_some_and(|current| current.wanted || current.starting.is_some());
        Outcome {
            events: self.give_up(false, now),
            asks: sounds.then_some(Ask::Pause).into_iter().collect(),
        }
    }

    /// Cider did not do what it was asked.
    pub(crate) fn failed(&mut self, trouble: Trouble, now: Instant) -> Outcome {
        let Some(current) = &self.current else {
            return Outcome::default();
        };
        let mut events = vec![Event::Broken {
            key: current.key,
            at: current.at(now),
            trouble,
        }];
        events.extend(self.give_up(false, now));
        Outcome {
            events,
            asks: Vec::new(),
        }
    }

    fn asked(&mut self, now: Instant) {
        self.asked = Some(now);
    }

    /// Forgets the song.
    fn give_up(&mut self, finished: bool, now: Instant) -> Vec<Event> {
        self.look = None;
        let over = self.current.take().map(|mut current| {
            current.put(current.at(now), false, now);
            Event::Over {
                key: current.key,
                listened: current.listened,
                finished,
            }
        });
        over.into_iter().collect()
    }

    // What Cider says.

    /// Reading it did not work.
    pub(crate) fn missed(&mut self, trouble: Trouble, now: Instant) -> Outcome {
        self.misses += 1;
        if self.misses >= MISSES {
            return self.failed(trouble, now);
        }
        self.look = Some(now + PLAYING);
        Outcome::default()
    }

    pub(crate) fn read(&mut self, reading: &Reading, now: Instant) -> Outcome {
        self.misses = 0;
        let settled = self.asked.is_none_or(|asked| now > asked + SETTLING);
        let paused_long = self.asked.is_none_or(|asked| now > asked + PAUSED_FOR);
        let Some(current) = &mut self.current else {
            return Outcome::default();
        };
        self.look = Some(match (current.wanted, paused_long) {
            (true, _) => now + PLAYING,
            (false, false) => now + PAUSED,
            (false, true) => now + FORGOTTEN,
        });
        let is_ours = current.is_in(reading);
        let mut events = Vec::new();
        if is_ours && let Some(length) = reading.length.filter(|new| Some(*new) != current.length) {
            current.length = Some(length);
            events.push(Event::Length(current.key, length));
        }
        if let Some(begun) = current.starting {
            let outcome = if is_ours && reading.playing {
                self.begin(reading.at, now)
            } else if now > begun + PATIENCE {
                self.failed(Trouble::NotStarted, now)
            } else {
                Outcome::default()
            };
            events.extend(outcome.events);
            return Outcome { events, ..outcome };
        }
        let last = current.at(now);
        let near_end = current.is_within(NEAR_END, last);
        let ended = if is_ours {
            !reading.playing && (current.is_within(AT_END, reading.at) || near_end && settled)
        } else {
            near_end
        };
        if current.since.is_some() && ended {
            // Whatever is there now, if anything, came after it.
            events.extend(self.give_up(true, now));
        } else if !is_ours {
            if settled {
                let key = current.key;
                events.push(Event::Taken { key, at: last });
                events.extend(self.give_up(false, now));
            }
        } else if reading.playing {
            // It may also have been let go on in Cider itself.
            if settled && (!current.wanted || reading.at.abs_diff(last) > DRIFT) {
                current.wanted = true;
                current.put(reading.at, true, now);
                events.push(current.sounding(reading.at, now));
            }
            if current.wanted {
                let left = current
                    .length
                    .map(|all| all.saturating_sub(current.at(now)));
                let wait = left.map_or(PLAYING, |left| (left + AFTER_END).min(PLAYING));
                self.look = Some(now + wait);
            }
        } else if !current.wanted {
            // It went on for a moment after it was asked to pause.
            if settled && reading.at.abs_diff(last) > DRIFT {
                current.put(reading.at, false, now);
                let key = current.key;
                events.push(Event::Paused {
                    key,
                    at: reading.at,
                });
            }
        } else if settled {
            current.wanted = false;
            current.put(reading.at, false, now);
            let key = current.key;
            events.push(Event::Paused {
                key,
                at: reading.at,
            });
            self.look = Some(now + PAUSED);
            self.asked = Some(now);
        }
        Outcome {
            events,
            asks: Vec::new(),
        }
    }

    /// The song has begun, at `at`.
    fn begin(&mut self, at: Duration, now: Instant) -> Outcome {
        let Some(current) = &mut self.current else {
            return Outcome::default();
        };
        current.starting = None;
        if !current.wanted {
            // Somebody paused before there was anything to pause.
            self.asked = Some(now);
            return Outcome::ask(Ask::Pause);
        }
        let to = current.base;
        if to >= TOP && at + AT_END < to {
            // Cider begins every song at its top.
            current.put(to, true, now);
            let event = current.sounding(to, now);
            self.asked = Some(now);
            return Outcome {
                events: vec![event],
                asks: vec![Ask::Seek(to)],
            };
        }
        current.put(at, true, now);
        Outcome::tell(current.sounding(at, now))
    }
}

#[cfg(test)]
mod tests {
    use sung_model::{Source, TrackId};

    use super::*;

    const SECOND: Duration = Duration::from_secs(1);
    const TENTH: Duration = Duration::from_millis(100);
    const LENGTH: Duration = Duration::from_secs(30);

    fn song(key: u64) -> Song {
        let remote: Arc<str> = format!("{key}").into();
        Song {
            key,
            track: Arc::new(Track {
                id: TrackId(format!("am_{key}").into()),
                source: Source::AppleMusic,
                remote,
                title: "A song".into(),
                artists: Vec::new(),
                album: None,
                duration: None,
                art: None,
                explicit: false,
            }),
            start: Duration::ZERO,
        }
    }

    /// Cider with one song in it, which does what it is asked some time later.
    struct Deck {
        song: Option<Arc<str>>,
        at: Duration,
        playing: bool,
        lag: Duration,
        waiting: Vec<(Instant, Ask)>,
    }

    impl Deck {
        fn new(lag: Duration) -> Self {
            Self {
                song: None,
                at: Duration::ZERO,
                playing: false,
                lag,
                waiting: Vec::new(),
            }
        }

        fn ask(&mut self, asks: Vec<Ask>, now: Instant) {
            let at = now + self.lag;
            self.waiting.extend(asks.into_iter().map(|ask| (at, ask)));
        }

        fn pass(&mut self, now: Instant) {
            if self.playing {
                self.at = (self.at + TENTH).min(LENGTH);
                self.playing = self.at < LENGTH;
            }
            let due = self.waiting.extract_if(.., |(at, _)| *at <= now);
            for (_, ask) in due {
                match ask {
                    Ask::Start(id) => {
                        (self.song, self.at, self.playing) = (Some(id), Duration::ZERO, true);
                    }
                    Ask::Play => self.playing = self.song.is_some() && self.at < LENGTH,
                    Ask::Pause => self.playing = false,
                    Ask::Seek(to) => self.at = to.min(LENGTH),
                }
            }
        }

        fn reading(&self) -> Reading {
            Reading {
                song: self.song.as_ref().map(|id| PlayParams {
                    id: Some(id.to_string()),
                    catalog_id: None,
                }),
                title: None,
                at: self.at,
                length: self.song.is_some().then_some(LENGTH),
                playing: self.playing,
            }
        }
    }

    /// A driver, a Cider, and what the player would show.
    struct Room {
        now: Instant,
        deck: Deck,
        driver: Driver,
        /// The place, when that was, and whether it is heard from there on.
        shown: (Duration, Instant, bool),
        loaded: Vec<u64>,
        over: Vec<(u64, bool, Duration)>,
        told: Vec<Event>,
    }

    impl Room {
        fn new(lag: Duration) -> Self {
            let now = Instant::now();
            Self {
                now,
                deck: Deck::new(lag),
                driver: Driver::default(),
                shown: (Duration::ZERO, now, false),
                loaded: Vec::new(),
                over: Vec::new(),
                told: Vec::new(),
            }
        }

        fn at(&self) -> Duration {
            let (at, taken, heard) = self.shown;
            at + if heard {
                self.now - taken
            } else {
                Duration::ZERO
            }
        }

        fn take(&mut self, outcome: Outcome) {
            self.deck.ask(outcome.asks, self.now);
            for event in outcome.events {
                match &event {
                    Event::Sounding { at, taken, .. } => self.shown = (*at, *taken, true),
                    Event::Paused { at, .. } | Event::Taken { at, .. } => {
                        self.shown = (*at, self.now, false);
                    }
                    Event::Over {
                        key,
                        listened,
                        finished,
                    } => self.over.push((*key, *finished, *listened)),
                    _ => {}
                }
                self.told.push(event);
            }
        }

        fn load(&mut self, key: u64) {
            self.loaded.push(key);
            self.shown = (Duration::ZERO, self.now, false);
            let outcome = self.driver.load(&song(key), true, self.now);
            self.take(outcome);
        }

        fn pause(&mut self) {
            self.shown = (self.at(), self.now, false);
            let outcome = self.driver.pause(self.now);
            self.take(outcome);
        }

        fn play(&mut self) {
            let outcome = self.driver.play(self.now);
            self.take(outcome);
        }

        /// Lets time pass.
        fn wait(&mut self, time: Duration) {
            let end = self.now + time;
            while self.now < end {
                self.now += TENTH;
                self.deck.pass(self.now);
                if self.driver.look_at().is_some_and(|at| at <= self.now) {
                    let outcome = self.driver.read(&self.deck.reading(), self.now);
                    self.take(outcome);
                }
            }
        }
    }

    #[test]
    fn a_song_is_played_to_its_end_and_no_further() {
        for lag in [Duration::ZERO, SECOND, 2 * SECOND + TENTH] {
            let mut room = Room::new(lag);
            room.load(1);
            room.wait(lag + 5 * SECOND);
            assert!(room.at().abs_diff(room.deck.at) <= DRIFT, "{lag:?}");
            // It is known a moment after it is over, whenever that is.
            while room.deck.playing {
                room.wait(TENTH);
                assert_eq!(room.over, []);
            }
            room.wait(4 * TENTH);
            let [(1, true, listened)] = room.over[..] else {
                panic!("{:?}", room.told);
            };
            assert!(listened.abs_diff(LENGTH) < SECOND, "{listened:?}");
        }
    }

    #[test]
    fn what_happens_in_cider_itself_is_followed() {
        let mut room = Room::new(Duration::ZERO);
        room.load(1);
        room.wait(6 * SECOND);
        room.deck.playing = false;
        room.wait(2 * SECOND);
        assert!(matches!(
            room.told.last(),
            Some(Event::Paused { key: 1, .. })
        ));
        room.deck.playing = true;
        room.wait(6 * SECOND);
        assert!(matches!(
            room.told.last(),
            Some(Event::Sounding { key: 1, .. })
        ));
        // Another song there is not ours to stop.
        room.deck.song = Some("999".into());
        room.wait(2 * SECOND);
        assert!(
            room.told
                .iter()
                .any(|event| matches!(event, Event::Taken { key: 1, .. }))
        );
        assert!(matches!(room.over[..], [(1, false, _)]));
        assert!(room.deck.playing && room.deck.waiting.is_empty());
    }

    #[test]
    fn a_song_that_does_not_begin_is_given_up() {
        let mut room = Room::new(Duration::from_secs(60));
        room.load(1);
        room.wait(18 * SECOND);
        assert_eq!(room.told, []);
        room.wait(3 * SECOND);
        assert!(matches!(
            room.told[..],
            [
                Event::Broken {
                    trouble: Trouble::NotStarted,
                    ..
                },
                Event::Over {
                    finished: false,
                    ..
                }
            ]
        ));
    }

    #[test]
    fn a_song_goes_on_from_its_middle() {
        let mut room = Room::new(TENTH);
        room.loaded.push(1);
        let from = Song {
            start: 12 * SECOND,
            ..song(1)
        };
        let outcome = room.driver.load(&from, true, room.now);
        room.take(outcome);
        room.wait(2 * SECOND);
        assert!(room.at() > 12 * SECOND && room.at() < 15 * SECOND);
        assert!(room.deck.at > 12 * SECOND);
        room.wait(4 * SECOND);
        assert!(room.at().abs_diff(room.deck.at) <= DRIFT);
    }

    /// We and somebody at Cider do anything at any time, and Cider is slow. Once it has been
    /// quiet for some seconds, what is shown is what Cider does; every song is over exactly once,
    /// in order; and a pause is never undone by an old reading.
    #[test]
    fn it_always_comes_to_agree_with_cider() {
        let mut dice = 0x2545_f491_4f6c_dd1d_u64;
        let mut roll = |end: u64| {
            dice ^= dice << 13;
            dice ^= dice >> 7;
            dice ^= dice << 17;
            dice % end
        };
        for round in 0..400 {
            let mut room = Room::new(TENTH * u32::try_from(roll(25)).unwrap());
            let mut key = 0;
            for _ in 0..12 {
                match roll(9) {
                    0 | 1 => {
                        key += 1;
                        room.load(key);
                    }
                    2 => room.pause(),
                    3 => room.play(),
                    4 => {
                        let to = SECOND * u32::try_from(roll(30)).unwrap();
                        if room.driver.is_active() {
                            room.shown.0 = to;
                            room.shown.1 = room.now;
                        }
                        let outcome = room.driver.seek(to, room.now);
                        room.take(outcome);
                    }
                    5 => room.deck.playing = false,
                    6 => room.deck.playing = room.deck.song.is_some() && room.deck.at < LENGTH,
                    7 => room.deck.song = Some("999".into()),
                    _ => {
                        let outcome = room.driver.release(room.now);
                        room.take(outcome);
                    }
                }
                room.wait(TENTH * u32::try_from(roll(60)).unwrap());
            }
            room.wait(27 * SECOND);
            // A song that ends right now is known to be over a moment later.
            for _ in 0..6 {
                if room.driver.is_active() && room.shown.2 != room.deck.playing {
                    room.wait(TENTH);
                }
            }
            let story = format!("round {round}: {:?}", room.told);
            if room.driver.is_active() {
                let heard = room.shown.2;
                assert_eq!(heard, room.deck.playing, "{story}");
                let off = room.at().abs_diff(room.deck.at);
                assert!(off <= DRIFT + 2 * TENTH, "off by {off:?} in {story}");
            }
            let over: Vec<u64> = room.over.iter().map(|(key, ..)| *key).collect();
            let still = usize::from(room.driver.is_active());
            assert_eq!(over, room.loaded[..room.loaded.len() - still], "{story}");
        }
    }
}
