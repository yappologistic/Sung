//! Cider's player, driven from a thread of its own.

use std::fmt;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::Deserialize;
use serde_json::json;
use sung_net::Cancel;

use crate::connection::{Api, Connection, Trouble};
use crate::driver::{Ask, Driver, Event, Outcome, Reading, Song};
use crate::rows::{PlayParams, is_own, length, lenient};

/// Dragging the volume asks for many; Cider gets the last one after this.
const VOLUME: Duration = Duration::from_millis(120);
/// How long an end waits for Cider to pause and to have its autoplay back.
const FAREWELL: Duration = Duration::from_millis(400);

#[derive(Debug)]
enum Message {
    /// Connects, so that the person sees whether it works.
    Reach,
    Restore,
    Load(Song),
    Play,
    Pause,
    Seek(Duration),
    Volume(f32),
    Release,
    Quit,
}

/// The handle. Its methods return at once, and what happens comes back as [`Event`]s. Dropping it
/// pauses what plays, gives Cider its autoplay back and joins the thread, which takes less than
/// half a second even if Cider does not answer.
pub struct Remote {
    inbox: Sender<Message>,
    /// Ends a reading that is under way: what it finds is from before the next message.
    reading: Arc<Mutex<Cancel>>,
    /// Ends everything.
    all: Cancel,
    /// Hears that the thread is done, by losing the other end.
    done: Receiver<()>,
    thread: Option<JoinHandle<()>>,
}

impl fmt::Debug for Remote {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Remote").finish_non_exhaustive()
    }
}

impl Remote {
    /// Starts the thread, which sleeps until there is something to do. `event` runs on it.
    pub fn start(
        connection: Connection,
        event: impl Fn(Event) + Send + 'static,
    ) -> std::io::Result<Self> {
        let (inbox, messages) = channel();
        let reading = Arc::new(Mutex::new(Cancel::new()));
        let all = Cancel::new();
        let worker = Worker {
            connection,
            event: Box::new(event),
            driver: Driver::default(),
            reading: Arc::clone(&reading),
            all: all.clone(),
            wanted: false,
            volume: None,
            volume_due: None,
            holds: Hold::Not,
        };
        let (ends, done) = channel();
        let thread = std::thread::Builder::new()
            .name("cider".into())
            .spawn(move || {
                worker.run(&messages);
                drop(ends);
            })?;
        Ok(Self {
            inbox,
            reading,
            all,
            done,
            thread: Some(thread),
        })
    }

    /// Connects now, not when something is asked for.
    pub fn reach(&self) {
        self.send(Message::Reach);
    }

    /// Says that Cider's autoplay was turned off by us before the last end, which came too early
    /// to turn it on again.
    pub fn restore(&self) {
        self.send(Message::Restore);
    }

    /// Plays a song in place of any other.
    pub fn load(&self, song: Song) {
        self.send(Message::Load(song));
    }

    /// Lets the song sound, now or when it has begun.
    pub fn play(&self) {
        self.send(Message::Play);
    }

    /// Pauses.
    pub fn pause(&self) {
        self.send(Message::Pause);
    }

    /// Goes to a place in the song.
    pub fn seek(&self, to: Duration) {
        self.send(Message::Seek(to));
    }

    /// Sets how loud Cider is, 0 to 1, while it plays for us.
    pub fn volume(&self, volume: f32) {
        self.send(Message::Volume(volume));
    }

    /// Stops, and leaves Cider as it was. To be called also when a song is over by itself and no
    /// other follows here.
    pub fn release(&self) {
        self.send(Message::Release);
    }

    fn send(&self, message: Message) {
        // The thread only ends with this handle.
        let _ = self.inbox.send(message);
        self.reading.lock().cancel();
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        self.send(Message::Quit);
        if let Some(thread) = self.thread.take() {
            let _ = self.done.recv_timeout(FAREWELL);
            // Whatever is still under way ends within a tenth of a second.
            self.all.cancel();
            // A panic there was already reported by the panic hook.
            let _ = thread.join();
        }
    }
}

/// Whether Cider's autoplay is off because of us. It would choose a song itself when ours ends,
/// and that is for the queue here to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hold {
    Not,
    /// It was off anyway, or nobody could say.
    Nothing,
    /// We turned it off.
    Off,
}

struct Worker {
    connection: Connection,
    event: Box<dyn Fn(Event) + Send>,
    driver: Driver,
    reading: Arc<Mutex<Cancel>>,
    all: Cancel,
    /// Whether songs are to sound.
    wanted: bool,
    volume: Option<f32>,
    volume_due: Option<Instant>,
    holds: Hold,
}

#[derive(Deserialize)]
struct Playing {
    is_playing: bool,
}

#[derive(Deserialize)]
struct NowPlaying {
    #[serde(default, deserialize_with = "lenient")]
    info: Option<Info>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Info {
    #[serde(default, deserialize_with = "lenient")]
    name: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    play_params: Option<PlayParams>,
    #[serde(default, deserialize_with = "lenient")]
    current_playback_time: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    duration_in_millis: Option<f64>,
}

#[derive(Deserialize)]
struct Autoplay {
    #[serde(default, deserialize_with = "lenient")]
    value: Option<bool>,
}

impl Worker {
    fn run(mut self, messages: &Receiver<Message>) {
        loop {
            let due = self.driver.look_at().into_iter().chain(self.volume_due);
            let message = match due.min() {
                None => messages.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(at) => messages.recv_timeout(at.saturating_duration_since(Instant::now())),
            };
            match message {
                Ok(Message::Quit) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(message) => self.obey(message),
                Err(RecvTimeoutError::Timeout) => self.look(),
            }
        }
        self.release();
    }

    fn obey(&mut self, message: Message) {
        let now = Instant::now();
        let outcome = match message {
            Message::Reach => {
                // Whether that worked is told by the connection.
                let _ = self.connection.reach(&self.all);
                return;
            }
            Message::Restore => {
                self.holds = Hold::Off;
                return self.give_back();
            }
            Message::Volume(volume) => {
                self.volume = Some(volume.clamp(0.0, 1.0));
                if self.driver.is_active() {
                    self.volume_due = Some(now + VOLUME);
                }
                return;
            }
            Message::Release | Message::Quit => {
                self.wanted = false;
                return self.release();
            }
            Message::Load(song) => {
                self.hold();
                if self.volume.is_some() {
                    self.volume_due = Some(now);
                }
                self.driver.load(&song, self.wanted, now)
            }
            Message::Play => {
                self.wanted = true;
                self.driver.play(now)
            }
            Message::Pause => {
                self.wanted = false;
                self.driver.pause(now)
            }
            Message::Seek(to) => self.driver.seek(to, now),
        };
        self.follow(outcome);
    }

    /// Tells what happened and asks what is to be asked.
    fn follow(&mut self, outcome: Outcome) {
        for event in outcome.events {
            if matches!(event, Event::Sounding { .. }) {
                self.wanted = true;
            }
            if matches!(event, Event::Paused { .. } | Event::Taken { .. }) {
                self.wanted = false;
            }
            (self.event)(event);
        }
        for ask in outcome.asks {
            if let Err(trouble) = self.ask(&ask) {
                // A pause or a seek that does not arrive shows in the next reading.
                let matters = matches!(ask, Ask::Start(_) | Ask::Play);
                if matters && trouble != Trouble::Cancelled {
                    let outcome = self.driver.failed(trouble, Instant::now());
                    outcome.events.into_iter().for_each(&self.event);
                }
            }
        }
    }

    fn ask(&self, ask: &Ask) -> Result<(), Trouble> {
        self.connection.with(&self.all, |api| {
            let (what, body) = match ask {
                // Something that is only in the person's library is named by its place there.
                Ask::Start(id) if is_own(id) => {
                    let href = format!("/v1/me/library/songs/{id}");
                    ("play-item-href", json!({ "href": href }))
                }
                Ask::Start(id) => ("play-item", json!({ "type": "songs", "id": id })),
                Ask::Play => ("play", json!({})),
                Ask::Pause => ("pause", json!({})),
                Ask::Seek(to) => ("seek", json!({ "position": to.as_secs_f64() })),
            };
            api.post(what, &body, &self.all)
        })
    }

    /// Does what is due.
    fn look(&mut self) {
        let now = Instant::now();
        if self.volume_due.take_if(|at| *at <= now).is_some()
            && let Some(volume) = self.volume
        {
            let body = json!({ "volume": volume });
            // The next one will do.
            let _ = self
                .connection
                .with(&self.all, |api| api.post("volume", &body, &self.all));
        }
        if self.driver.look_at().is_none_or(|at| at > now) {
            return;
        }
        let cancel = Cancel::new();
        *self.reading.lock() = cancel.clone();
        let reading = self.connection.with(&cancel, |api| read(api, &cancel));
        let now = Instant::now();
        let outcome = match reading {
            Ok(reading) => self.driver.read(&reading, now),
            // A message has come, and it is looked at again after that.
            Err(Trouble::Cancelled) => return,
            Err(trouble) => self.driver.missed(trouble, now),
        };
        self.follow(outcome);
    }

    fn release(&mut self) {
        let outcome = self.driver.release(Instant::now());
        self.follow(outcome);
        self.give_back();
    }

    /// Turns Cider's autoplay off while it plays for us.
    fn hold(&mut self) {
        if self.holds != Hold::Not {
            return;
        }
        let on = self
            .connection
            .with(&self.all, |api| autoplays(api, &self.all));
        self.holds = Hold::Nothing;
        if on == Ok(true) {
            // Kept before it is done, or a crash in between would leave it off for good.
            (self.event)(Event::Restore(true));
            let done = self.toggle();
            if done.is_ok() {
                self.holds = Hold::Off;
            } else {
                (self.event)(Event::Restore(false));
            }
        }
    }

    /// Turns it on again if that was us.
    fn give_back(&mut self) {
        if std::mem::replace(&mut self.holds, Hold::Not) != Hold::Off {
            return;
        }
        let on = self
            .connection
            .with(&self.all, |api| autoplays(api, &self.all));
        let done = match on {
            Ok(false) => self.toggle(),
            // Somebody did that in Cider.
            Ok(true) => Ok(()),
            Err(trouble) => Err(trouble),
        };
        match done {
            Ok(()) => (self.event)(Event::Restore(false)),
            // Tried again when the next song is let go, or at the next start.
            Err(_) => self.holds = Hold::Off,
        }
    }

    fn toggle(&self) -> Result<(), Trouble> {
        self.connection.with(&self.all, |api| {
            api.post("toggle-autoplay", &json!({}), &self.all)
        })
    }
}

fn autoplays(api: &Api, cancel: &Cancel) -> Result<bool, Trouble> {
    let answer: Option<Autoplay> = api.get("autoplay", cancel)?;
    Ok(answer.and_then(|answer| answer.value).unwrap_or(false))
}

fn read(api: &Api, cancel: &Cancel) -> Result<Reading, Trouble> {
    let now = match api.get::<NowPlaying>("now-playing", cancel) {
        // It has no song.
        Err(Trouble::Gone) => None,
        other => other?,
    };
    let playing: Option<Playing> = api.get("is-playing", cancel)?;
    let info = now.and_then(|now| now.info);
    let at = info.as_ref().and_then(|info| info.current_playback_time);
    Ok(Reading {
        at: at
            .and_then(|at| Duration::try_from_secs_f64(at).ok())
            .unwrap_or_default(),
        length: length(info.as_ref().and_then(|info| info.duration_in_millis)),
        title: info.as_ref().and_then(|info| info.name.clone()),
        song: info.map(|info| info.play_params.unwrap_or_default()),
        playing: playing.is_some_and(|playing| playing.is_playing),
    })
}
