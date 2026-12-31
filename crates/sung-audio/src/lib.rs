//! Turns files into sound. Knows no songs, only [`Input`]s and the keys its caller gives them.
//!
//! ```text
//!  file or Feed ── ffmpeg ── reader thread ── ring (8 s) ──┐
//!                                                          ├─ mixer, in the output's callback
//!  the next one ── ffmpeg ── reader thread ── ring (8 s) ──┘
//! ```
//!
//! `ffmpeg` decodes, in a process of its own: it reads every format there is, trims the silence
//! that MP3, AAC and Opus encoders add at both ends, and a damaged file can only take down that
//! process. Everything is converted to 48 kHz stereo floating point, the rate `PipeWire` runs at
//! by default.
//!
//! The mixer runs inside the output's callback and must never wait. It takes no lock that anyone
//! else holds, allocates nothing, and talks to the control thread through two rings: orders in,
//! notes out. A join is exact: the first sample of the next song follows the last sample of the
//! song before. Two songs may also overlap, each at the power that keeps their sum even. What a
//! person has done to the sound, its [`Shape`], follows after that, and is not there otherwise.
//!
//! [`Audio`] is the handle. Its methods return at once and what happens comes back as
//! [`Event`]s.

mod about;
mod beginning;
mod blend;
mod control;
mod decoder;
mod edges;
mod effects;
mod ends;
mod gauge;
mod input;
mod mixer;
mod output;
#[cfg(target_os = "linux")]
mod plugs;
mod spectrum;
mod tape;
mod watch;

use std::sync::Arc;
use std::sync::mpsc::channel;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use control::{Control, Message, Post, Work};
use spectrum::Scope;
use sung_language::tr;
use sung_process::Program;

pub use about::About;
pub use beginning::{Beginning, Opening};
pub use blend::Blend;
pub use edges::{Edges, Look};
pub use effects::{Crossfeed, Curve, FARTHEST, PITCHES, Room, Shape, TONES};
pub use gauge::{Gauge, Loudness};
pub use input::{Feed, Input};
pub use mixer::Render;
pub use output::{Device, Lost, Output, Speakers, Stream};
pub use spectrum::{BANDS, Spectrum};
pub use sung_process::Stop;
pub use tape::Tape;
pub use watch::{Change, Route, Watch};

/// Frames per second, everywhere in this crate.
pub const RATE: u32 = 48_000;
/// Samples per frame: left, right.
pub const CHANNELS: usize = 2;

/// Names one playing of a song. The caller chooses a new one each time, also when a song repeats.
pub type Key = u64;

/// Why there is no sound.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The decoder is not installed. Its name.
    #[error("{}", tr!("{program} is not installed", program = .0))]
    Missing(String),
    /// The file cannot be read as sound. What the decoder said.
    #[error("{}", tr!("cannot be decoded: {error}", error = .0))]
    Decode(String),
    /// The file never arrived whole.
    #[error("{}", tr!("the download stopped"))]
    Cut,
    /// No output could be opened.
    #[error("{}", tr!("no sound output: {error}", error = .0))]
    Output(String),
}

/// How fast a song plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace {
    /// Seconds of song per second, 0.5 to 2. At 1 the samples are left alone.
    pub speed: f32,
    /// Keeps the pitch. Otherwise faster is also higher.
    pub keep_pitch: bool,
}

impl From<sung_process::Error> for Error {
    fn from(error: sung_process::Error) -> Self {
        match error {
            sung_process::Error::Missing(name) => Self::Missing(name),
            refused @ sung_process::Error::Refused { .. } => Self::Decode(refused.to_string()),
        }
    }
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            speed: 1.0,
            keep_pitch: true,
        }
    }
}

/// One thing to play.
#[derive(Clone, Debug)]
pub struct Song {
    /// Its name in events.
    pub key: Key,
    /// Where its data is.
    pub input: Input,
    /// Where to begin.
    pub start: Duration,
    /// The factor for its samples, beside the volume. The caller sees to it that nothing gets
    /// louder than full scale.
    pub gain: f32,
    /// How fast it plays.
    pub pace: Pace,
    /// For how long the end of the song before sounds with its beginning, when it is prepared. It
    /// is shorter when less than that is left once this song is ready, and zero is a join
    /// without a gap.
    pub overlap: Duration,
    /// How the two change places in that time.
    pub blend: Blend,
    /// How long before its end that end has to be known, so that the next song can overlap it.
    pub tail: Duration,
    /// Its first moments, if they were decoded before, with which it sounds at once. Those of
    /// another file, place or speed are not used.
    pub beginning: Option<Beginning>,
}

impl Song {
    /// A song from its beginning, as it is.
    pub fn new(key: Key, input: Input) -> Self {
        Self {
            key,
            input,
            start: Duration::ZERO,
            gain: 1.0,
            pace: Pace::default(),
            overlap: Duration::ZERO,
            blend: Blend::default(),
            tail: Duration::ZERO,
            beginning: None,
        }
    }
}

/// What happened.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Sound comes out from here on: after a start, a seek, a pause, a wait, another speed, or as
    /// the song before ended. A prepared song that overlaps its end begins before
    /// [`Self::Over`] is told of the one before.
    Sounding {
        /// What sounds.
        key: Key,
        /// The position heard at `heard`.
        at: Duration,
        /// When it is heard. A little in the future, by the delay of the output.
        heard: Instant,
        /// Seconds of song per second from here on.
        rate: f32,
    },
    /// It went silent because it was paused.
    Paused {
        /// What was playing.
        key: Key,
        /// Where it stopped.
        at: Duration,
    },
    /// It went silent because data is missing. It goes on by itself.
    Waiting {
        /// What was playing.
        key: Key,
        /// Where it stopped.
        at: Duration,
    },
    /// It is over: played to its end, replaced or broken. Told exactly once for each song that was
    /// loaded or joined, and for nothing else.
    Over {
        /// What is over.
        key: Key,
        /// How much of it was heard, whatever was skipped or heard twice.
        listened: Duration,
        /// Whether it reached its end.
        finished: bool,
    },
    /// It cannot go on, and [`Self::Over`] follows. Also told of a prepared song before its turn,
    /// which is then no longer prepared.
    Broken {
        /// What broke.
        key: Key,
        /// Where.
        at: Duration,
        /// Why.
        error: Error,
    },
    /// Its exact length, known once it is decoded to the end.
    Length(Key, Duration),
    /// The outputs there are, after [`Audio::list_devices`] and whenever one comes or goes.
    Devices(Vec<Device>),
    /// The output in use went away or its headphones were pulled out. The sound goes on through
    /// another one if there is one.
    Unplugged,
    /// Sound goes somewhere else from now on, or it is known now where. For the outputs' names see
    /// [`Event::Devices`].
    Route(Route),
    /// There is no output to play through. It pauses.
    NoOutput(Error),
    /// The song that sounds is one in mono, so [`Shape::singer`] leaves it as it is; or it is not,
    /// after all. Only told while that is asked for.
    Mono(bool),
}

/// What the control thread is asked to do.
#[derive(Debug)]
pub(crate) enum Command {
    Load(Song),
    Prepare(Option<Song>),
    Play,
    Pause,
    Seek(Duration),
    Pace(Pace, Duration),
    Stop,
    Volume(f32),
    Dim(f32, Duration),
    Gain(Key, f32),
    Shape(Shape),
    Original(bool),
    Device(Option<Arc<str>>),
    ListDevices,
}

/// Plays one song and joins the next one to it. Dropping it stops the sound, tells
/// [`Event::Over`] for the song it interrupts, ends the decoders and joins the threads.
#[derive(Debug)]
pub struct Audio {
    post: Post,
    spectrum: Spectrum,
    thread: Option<JoinHandle<()>>,
}

impl Audio {
    /// Starts the control thread. Nothing is opened until something plays.
    ///
    /// `event` runs on the control thread and must not block it for long.
    pub fn start(
        output: impl Output + 'static,
        event: impl Fn(Event) + Send + 'static,
    ) -> std::io::Result<Self> {
        let (sender, inbox) = channel();
        let to_itself = sender.clone();
        let work = Arc::new(Work::default());
        let own_work = Arc::clone(&work);
        let scope = Arc::new(Scope::new());
        let spectrum = Spectrum::new(Arc::clone(&scope));
        let thread = std::thread::Builder::new()
            .name("audio".into())
            .spawn(move || {
                let post = Post::new(to_itself, std::thread::current(), own_work);
                Control::new(Box::new(output), Box::new(event), post, scope).run(&inbox);
            })?;
        Ok(Self {
            post: Post::new(sender, thread.thread().clone(), work),
            spectrum,
            thread: Some(thread),
        })
    }

    /// Shows how strong each part of the sound is.
    pub fn spectrum(&self) -> Spectrum {
        self.spectrum.clone()
    }

    /// Makes `song` the current one, in place of any other. It sounds as soon as it can if
    /// playing. If it was prepared with the same key it begins at once, and if it has joined
    /// already it goes on.
    pub fn load(&self, song: Song) {
        self.send(Command::Load(song));
    }

    /// Chooses what follows the current song without a gap, or nothing. Asking for the one that
    /// is prepared already does nothing.
    pub fn prepare(&self, song: Option<Song>) {
        self.send(Command::Prepare(song));
    }

    /// Lets the current song sound, now or when it is loaded.
    pub fn play(&self) {
        self.send(Command::Play);
    }

    /// Fades out within 10 ms and stays there.
    pub fn pause(&self) {
        self.send(Command::Pause);
    }

    /// Goes to a time in the current song. The sound before goes on until the new one is there.
    pub fn seek(&self, to: Duration) {
        self.send(Command::Seek(to));
    }

    /// Plays the current song at another speed from now on. `at` is where it is, to begin with.
    /// The sound before goes on until the new one is there, which then begins where that is.
    pub fn pace(&self, pace: Pace, at: Duration) {
        self.send(Command::Pace(pace, at));
    }

    /// Stops and forgets the current and the prepared song.
    pub fn stop(&self) {
        self.send(Command::Stop);
    }

    /// Sets how loud it is, 0 to 1 as heard.
    pub fn volume(&self, heard: f32) {
        self.send(Command::Volume(heard));
    }

    /// Moves a second volume, beside [`Self::volume`], to `to` in a straight line of this length.
    /// It is 1 at first. Its time only passes while something sounds.
    pub fn dim(&self, to: f32, over: Duration) {
        self.send(Command::Dim(to, over));
    }

    /// Changes [`Song::gain`] of a song that is loaded or prepared, within 10 ms if it sounds.
    pub fn gain(&self, key: Key, factor: f32) {
        self.send(Command::Gain(key, factor));
    }

    /// Has this done to the sound from now on, within 20 ms if something sounds. Without any of it the
    /// samples are left alone.
    pub fn shape(&self, shape: Shape) {
        self.send(Command::Shape(shape));
    }

    /// Lets the sound be heard as it is without [`Self::shape`], to compare, until it is told
    /// otherwise. What keeps peaks down stays.
    pub fn original(&self, on: bool) {
        self.send(Command::Original(on));
    }

    /// Chooses the output by its [`Device::id`]. `None`, and a device that is not there, follow
    /// the system's choice.
    pub fn device(&self, id: Option<Arc<str>>) {
        self.send(Command::Device(id));
    }

    /// Asks for [`Event::Devices`].
    pub fn list_devices(&self) {
        self.send(Command::ListDevices);
    }

    fn send(&self, command: Command) {
        self.post.send(Message::Command(command));
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        self.post.send(Message::Quit);
        if let Some(thread) = self.thread.take() {
            // A panic there was already reported by the panic hook.
            let _ = thread.join();
        }
    }
}

/// Runs the decoder on a moment of silence, so that the system has it in memory when a song needs
/// it. It is 180 libraries of 240 MB together: read from a busy disk that took four seconds, and
/// 0.05 s once they had been read. Blocks, so call it from a worker thread; `stop` ends it from
/// another. If it does not work, the first song says why.
pub fn warm(stop: &Stop) {
    let _ = Program::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-f", "lavfi", "-i", "anullsrc"])
        .args(["-t", "0.01", "-f", "f32le", "pipe:1"])
        .finish(1 << 20, stop);
}

/// Frames in a stretch of time, to the nearest.
pub(crate) fn frames(time: Duration) -> u64 {
    let nanos = time.as_nanos() * u128::from(RATE);
    u64::try_from((nanos + 500_000_000) / 1_000_000_000).unwrap_or(u64::MAX)
}

/// The time some frames take.
pub(crate) fn time(frames: u64) -> Duration {
    let rate = u64::from(RATE);
    let nanos = (frames % rate) * 1_000_000_000 / rate;
    Duration::new(frames / rate, u32::try_from(nanos).unwrap_or(0))
}
