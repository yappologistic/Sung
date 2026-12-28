//! What a program or a person outside the window can ask for, and what they are told: the words
//! of `--volume`, `--like` and the like, and one line of JSON about what plays.

use std::io::Write;
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use sung_model::{Command, Edit, Repeat, Status};

use crate::view::{View, file_address};

/// The most letters of words to look for, or of an address.
const WORDS: usize = 500;

/// A number to go to, or by which to change what is.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
pub enum Step {
    /// To there.
    To(f64),
    /// By so much from where it is.
    By(f64),
}

/// Something that is on or off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum Switch {
    /// On.
    On,
    /// Off.
    Off,
    /// The other of the two.
    Turn,
}

impl Switch {
    fn from(self, now: bool) -> bool {
        match self {
            Self::On => true,
            Self::Off => false,
            Self::Turn => !now,
        }
    }

    /// The word for it on the bus and the command line.
    pub(crate) fn word(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Off => "off",
            Self::Turn => "turn",
        }
    }

    pub(crate) fn read(word: &str) -> Option<Self> {
        [Self::On, Self::Off, Self::Turn]
            .into_iter()
            .find(|one| one.word() == word)
    }
}

/// Something about the window that is asked for outside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wish {
    /// Show it, with the token that lets it come to the front, if the desktop gave one.
    Open(Option<String>),
    /// End the application.
    Quit,
}

/// One thing to do, for the player that runs.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub enum Order {
    /// Play, or pause.
    Toggle,
    /// Go to the next song.
    Next,
    /// Go to the song before.
    Previous,
    /// The volume, in percent.
    Volume(Step),
    /// The place in the song, in seconds.
    Seek(Step),
    /// Like the song that is on.
    Like(Switch),
    /// Play in a random order.
    Shuffle(Switch),
    /// What happens at the end. `None` is the next of the three.
    Repeat(Option<Repeat>),
    /// Play, if nothing does.
    Resume,
    /// Play what an address leads to, or the first song that has the words.
    Play(String),
    /// The same at the end of the queue.
    Queue(String),
}

pub(crate) fn repeat_word(repeat: Option<Repeat>) -> &'static str {
    match repeat {
        None => "turn",
        Some(Repeat::Off) => "off",
        Some(Repeat::All) => "all",
        Some(Repeat::One) => "one",
    }
}

pub(crate) fn read_repeat(word: &str) -> Option<Order> {
    [
        None,
        Some(Repeat::Off),
        Some(Repeat::All),
        Some(Repeat::One),
    ]
    .into_iter()
    .find(|repeat| repeat_word(*repeat) == word)
    .map(Order::Repeat)
}

impl Order {
    /// What the engine is asked for, given what plays now. `None` is nothing: there is no song to
    /// like, or it is what it should be.
    pub(crate) fn command(self, now: &View) -> Option<Command> {
        let player = &now.snapshot.player;
        match self {
            Self::Toggle => Some(Command::Toggle),
            Self::Resume => Some(Command::Resume),
            Self::Next => Some(Command::Next),
            Self::Previous => Some(Command::Previous),
            Self::Volume(step) => {
                let to = match step {
                    Step::To(percent) => percent / 100.0,
                    Step::By(percent) => f64::from(player.volume) + percent / 100.0,
                };
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "a volume needs no more than seven digits"
                )]
                to.is_finite()
                    .then(|| Command::Volume(to.clamp(0.0, 1.0) as f32))
            }
            Self::Seek(step) => {
                let length = now.length()?;
                let to = match step {
                    Step::To(seconds) => seconds,
                    Step::By(seconds) => now.position(Instant::now()).as_secs_f64() + seconds,
                };
                // What is too large for a time is past the end, too.
                let to = Duration::try_from_secs_f64(to.max(0.0)).unwrap_or(length);
                Some(Command::Seek(to.min(length)))
            }
            Self::Like(switch) => {
                let track = player.track.as_ref()?;
                let to = switch.from(now.snapshot.liked);
                (to != now.snapshot.liked).then(|| Command::Edit(Edit::Like(Arc::clone(track), to)))
            }
            Self::Shuffle(switch) => {
                let to = switch.from(player.shuffle);
                (to != player.shuffle).then_some(Command::Shuffle(to))
            }
            Self::Repeat(to) => {
                let to = to.unwrap_or(match player.repeat {
                    Repeat::Off => Repeat::All,
                    Repeat::All => Repeat::One,
                    Repeat::One => Repeat::Off,
                });
                Some(Command::Repeat(to))
            }
            Self::Play(words) => found(&words, false),
            Self::Queue(words) => found(&words, true),
        }
    }

    /// Has it done, if there is anything to do.
    pub(crate) fn give(self, view: &RwLock<View>, send: &(dyn Fn(Command) + Send + Sync)) {
        let command = self.command(&view.read());
        if let Some(command) = command {
            send(command);
        }
    }

    /// What a player that has just been started does with it. `None` for what is about a song that
    /// plays already.
    pub fn first(self) -> Option<Command> {
        match self {
            Self::Toggle
            | Self::Resume
            | Self::Next
            | Self::Previous
            | Self::Play(_)
            | Self::Queue(_) => self.command(&View::default()),
            _ => None,
        }
    }
}

fn found(words: &str, queue: bool) -> Option<Command> {
    let words = words.trim();
    let fits = !words.is_empty() && words.chars().count() <= WORDS;
    fits.then(|| Command::PlayFound {
        words: words.into(),
        queue,
    })
}

/// What plays, as one line of JSON. `text`, `tooltip` and `class` are what a bar such as Waybar
/// shows as it is.
#[derive(PartialEq, Serialize)]
struct Line<'a> {
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    artist: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    album: Option<&'a str>,
    /// The address of the cover's file.
    #[serde(skip_serializing_if = "Option::is_none")]
    cover: Option<String>,
    /// Seconds.
    position: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    length: Option<f64>,
    /// Percent.
    volume: u8,
    muted: bool,
    shuffle: bool,
    repeat: &'static str,
    liked: bool,
    /// The place of the song in the queue, from 1, and how many there are.
    queue: [usize; 2],
    text: String,
    tooltip: String,
    class: &'static str,
}

/// The line for a player that does not run.
pub(crate) const CLOSED: &str = r#"{"status":"closed","text":"","tooltip":"","class":"closed"}"#;

/// Writes lines to `out`, each at once, and none that is the same as the one before.
pub(crate) fn each_once(out: &mut impl Write) -> impl FnMut(&str) -> std::io::Result<()> {
    let mut last = String::new();
    move |line| {
        if line == last {
            return Ok(());
        }
        line.clone_into(&mut last);
        writeln!(out, "{line}")?;
        out.flush()
    }
}

/// A tenth of a second is as fine as anybody shows it.
fn seconds(time: Duration) -> f64 {
    (time.as_secs_f64() * 10.0).round() / 10.0
}

/// Whether somebody who follows is to be told: anything but the time that went by.
pub(crate) fn differ(now: &View, before: &View) -> bool {
    let still = |view| Line {
        position: 0.0,
        ..Line::of(view)
    };
    still(now) != still(before) || now.jumped_from(before)
}

/// What plays now.
pub(crate) fn line(now: &View) -> String {
    serde_json::to_string(&Line::of(now)).unwrap_or_else(|_| CLOSED.to_owned())
}

impl<'a> Line<'a> {
    fn of(now: &'a View) -> Self {
        let player = &now.snapshot.player;
        let status = match player.status {
            Status::Idle => "stopped",
            Status::Loading => "loading",
            Status::Playing => "playing",
            Status::Paused => "paused",
            Status::Failed(_) => "failed",
        };
        let track = player.track.as_deref();
        let artist = track
            .map(sung_model::Track::artist_line)
            .filter(|artist| !artist.is_empty());
        let words = |join: &str| match (track, &artist) {
            (Some(track), Some(artist)) => format!("{}{join}{artist}", track.title),
            (Some(track), None) => track.title.to_string(),
            (None, _) => String::new(),
        };
        let queue = &now.snapshot.queue;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "it is between 0 and 100"
        )]
        let volume = (player.volume.clamp(0.0, 1.0) * 100.0).round() as u8;
        Self {
            status,
            title: track.map(|track| &*track.title),
            album: track.and_then(|track| Some(&*track.album.as_ref()?.title)),
            cover: now.art.as_deref().map(file_address),
            position: seconds(now.position(Instant::now())),
            length: now.length().map(seconds),
            volume,
            muted: player.muted,
            shuffle: player.shuffle,
            repeat: repeat_word(Some(player.repeat)),
            liked: now.snapshot.liked,
            queue: [queue.current.map_or(0, |at| at + 1), queue.items.len()],
            text: words(" · "),
            tooltip: words("\n"),
            class: status,
            artist,
        }
    }
}
