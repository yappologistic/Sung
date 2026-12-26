//! A player whose sound a test pulls and reads.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use sung_audio::{Audio, Event, Input, Key, Output, RATE, Song, Tape};

/// Longer than anything here takes, also on a busy machine.
const PATIENCE: Duration = Duration::from_secs(20);

pub(crate) struct Rig {
    pub(crate) audio: Audio,
    pub(crate) tape: Tape,
    pub(crate) inbox: Receiver<Event>,
    pub(crate) events: Vec<Event>,
    /// Events a test has dealt with.
    seen: usize,
    /// Everything pulled so far, the left channel.
    pub(crate) heard: Vec<f32>,
    /// Whether time also passes while a decoder has nothing to give: for tests about that.
    pub(crate) goes_on: bool,
}

impl Rig {
    pub(crate) fn new() -> Self {
        let tape = Tape::default();
        Self::through(tape.clone(), tape)
    }

    /// Plays through `output`, which ends in `tape`.
    pub(crate) fn through(output: impl Output + 'static, tape: Tape) -> Self {
        let (events, inbox) = channel();
        let audio = Audio::start(output, move |event| {
            events.send(event).ok();
        })
        .unwrap();
        Self {
            audio,
            tape,
            inbox,
            events: Vec::new(),
            seen: 0,
            heard: Vec::new(),
            goes_on: false,
        }
    }

    /// Pulls 20 ms, once everything asked for is done, and waits until that is dealt with. So time
    /// passes only here, however slow the machine is.
    pub(crate) fn step(&mut self) {
        let frames = RATE as usize / 50;
        self.settle(frames);
        let sound = self.tape.pull(frames);
        self.heard.extend(sound.iter().step_by(2));
        self.settle(frames);
    }

    /// Waits until the player has done and told everything and has `frames` to go on with.
    pub(crate) fn settle(&mut self, frames: usize) {
        let begin = Instant::now();
        let mut left = Duration::from_millis(1);
        while !self.tape.reaches(frames) {
            assert!(begin.elapsed() < PATIENCE, "stuck. {:?}", self.events);
            self.events.extend(self.inbox.recv_timeout(left));
            if self.goes_on {
                left = Duration::ZERO;
                break;
            }
        }
        // Without a stream nothing passes at all, and somebody still has to open one.
        if !self.tape.is_playing() && !left.is_zero() {
            self.events.extend(self.inbox.recv_timeout(left));
        }
        self.events.extend(self.inbox.try_iter());
    }

    /// Waits for an event like this while no time passes for the listener.
    pub(crate) fn hold(&mut self, wanted: impl Fn(&Event) -> bool) {
        while !self.events.iter().any(&wanted) {
            self.events.push(self.inbox.recv_timeout(PATIENCE).unwrap());
        }
    }

    /// Pulls until an event like this has come after the last one asked for, and returns it.
    pub(crate) fn until(&mut self, wanted: impl Fn(&Event) -> bool) -> Event {
        let begin = Instant::now();
        loop {
            let found = self.events[self.seen..].iter().position(&wanted);
            if let Some(at) = found {
                self.seen += at + 1;
                return self.events[self.seen - 1].clone();
            }
            assert!(begin.elapsed() < PATIENCE, "never came. {:?}", self.events);
            self.settle(1);
            if self.events[self.seen..].iter().any(&wanted) {
                continue;
            }
            self.step();
        }
    }

    /// Forgets everything up to now.
    pub(crate) fn clear(&mut self) {
        self.events.clear();
        self.seen = 0;
        self.heard.clear();
    }

    pub(crate) fn pull(&mut self, time: Duration) {
        for _ in 0..time.as_millis() / 20 {
            self.step();
        }
    }

    /// Waits for this many frames of sound after the silence at the beginning. What was told
    /// meanwhile counts as dealt with.
    pub(crate) fn until_heard(&mut self, frames: usize) {
        let begin = Instant::now();
        while self.sound().len() < frames {
            assert!(begin.elapsed() < PATIENCE, "silent. {:?}", self.events);
            self.step();
        }
        self.seen = self.events.len();
    }

    /// What was heard, without the silence before it.
    pub(crate) fn sound(&self) -> &[f32] {
        let start = self.heard.iter().position(|sample| *sample != 0.0);
        &self.heard[start.unwrap_or(self.heard.len())..]
    }

    /// The events that say how a song ended.
    pub(crate) fn overs(&self) -> Vec<(Key, Duration, bool)> {
        self.events
            .iter()
            .filter_map(|event| match event {
                Event::Over {
                    key,
                    listened,
                    finished,
                } => Some((*key, *listened, *finished)),
                _ => None,
            })
            .collect()
    }
}

pub(crate) fn sounding(key: Key) -> impl Fn(&Event) -> bool {
    move |event| matches!(event, Event::Sounding { key: this, .. } if *this == key)
}

pub(crate) fn decoded_whole(key: Key) -> impl Fn(&Event) -> bool {
    move |event| matches!(event, Event::Length(this, _) if *this == key)
}

pub(crate) fn over(key: Key) -> impl Fn(&Event) -> bool {
    move |event| matches!(event, Event::Over { key: this, .. } if *this == key)
}

pub(crate) fn song(key: Key, path: &Path, start: Duration) -> Song {
    Song {
        start,
        ..Song::new(key, Input::File(path.to_owned()))
    }
}

/// Runs `ffmpeg` and returns what it writes.
pub(crate) fn ffmpeg(args: &[&str]) -> Vec<u8> {
    let output = Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-y"])
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?}: {output:?}");
    output.stdout
}

/// A file in which every sample says where it is: the left channel of frame `n` holds
/// [`mark`]`(n)`. Floating point WAV at our rate, so nothing on the way changes it.
pub(crate) fn ruler(directory: &Path, name: &str, frames: usize) -> PathBuf {
    wave(directory, name, (0..frames).map(mark))
}

/// A file with these samples in the left channel, exactly.
pub(crate) fn wave(directory: &Path, name: &str, left: impl Iterator<Item = f32>) -> PathBuf {
    let path = directory.join(name);
    let data: Vec<u8> = left
        .flat_map(|sample| [sample, 0.0])
        .flat_map(f32::to_le_bytes)
        .collect();
    let mut file = Vec::with_capacity(data.len() + 44);
    file.extend(b"RIFF");
    file.extend((data.len() as u32 + 36).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16_u32.to_le_bytes());
    // Format 3 is floating point; 2 channels, 8 bytes a frame, 32 bits a sample.
    file.extend(3_u16.to_le_bytes());
    file.extend(2_u16.to_le_bytes());
    file.extend(RATE.to_le_bytes());
    file.extend((RATE * 8).to_le_bytes());
    file.extend(8_u16.to_le_bytes());
    file.extend(32_u16.to_le_bytes());
    file.extend(b"data");
    file.extend((data.len() as u32).to_le_bytes());
    file.extend(data);
    std::fs::write(&path, file).unwrap();
    path
}

const SCALE: f32 = 8_388_608.0;

/// Never zero, and exact for 87 seconds.
pub(crate) fn mark(frame: usize) -> f32 {
    (frame + 1) as f32 / SCALE
}

/// The frame a sample of a ruler says it is, at full volume. A faded one says nonsense.
pub(crate) fn frame_of(sample: f32) -> usize {
    ((sample * SCALE) as usize).saturating_sub(1)
}

/// What `ffmpeg` makes of a file by itself, the left channel.
pub(crate) fn decoded(path: &Path) -> Vec<f32> {
    decoded_with(path, &[])
}

/// The same when it is told something about the file.
pub(crate) fn decoded_with(path: &Path, said: &[&str]) -> Vec<f32> {
    let rate = RATE.to_string();
    let path = path.to_str().unwrap();
    let rest = ["-i", path, "-ac", "2", "-ar", &rate, "-f", "f32le", "-"];
    ffmpeg(&[said, &rest].concat())
        .as_chunks::<8>()
        .0
        .iter()
        .map(|frame| f32::from_le_bytes(frame[..4].try_into().unwrap()))
        .collect()
}

/// Pink noise in the format most songs come in.
pub(crate) fn noise(directory: &Path, seconds: u32) -> PathBuf {
    let path = directory.join("noise.webm");
    let source = format!("anoisesrc=color=pink:amplitude=0.5:r=48000:d={seconds}:seed=1");
    let name = path.to_str().unwrap();
    ffmpeg(&[
        "-f", "lavfi", "-i", &source, "-ac", "2", "-c:a", "libopus", name,
    ]);
    path
}
