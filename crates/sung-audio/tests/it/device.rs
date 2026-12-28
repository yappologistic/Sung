//! The real output, into a device that nobody hears and that comes and goes. What that is, and what
//! it needs, is told for each system below. The desktop has that device for some seconds, so this
//! only runs when asked:
//! `cargo test -p sung-audio --test it device -- --ignored --nocapture --test-threads 1`.

#![expect(
    clippy::disallowed_methods,
    clippy::panic,
    clippy::print_stdout,
    reason = "a real device plays in real time, the test waits as a person would, and whoever runs \
              it reads what it measured"
)]

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

use std::fs;
use std::path::Path;
use std::process::Child;
#[cfg(not(target_os = "linux"))]
use std::process::Command;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

#[cfg(not(target_os = "linux"))]
use sung_audio::Song;
use sung_audio::{
    Audio, Change, Device, Error, Event, Lost, Output, Render, Speakers, Stream, Watch,
};

#[cfg(target_os = "linux")]
use self::linux::{EXACT, NAME, Sink, record, wakes};
#[cfg(target_os = "macos")]
use self::macos::{EXACT, NAME, Sink, record, wakes};
#[cfg(windows)]
use self::windows::{EXACT, NAME, Sink, record, wakes};
use crate::rig::{over, song, sounding, wave};

/// How long a program that records takes to begin.
const CONNECTS: Duration = Duration::from_secs(if cfg!(target_os = "linux") { 1 } else { 4 });

fn is_silent(device: &Device) -> bool {
    device.name.contains(NAME) || device.id.contains(NAME)
}

/// The speakers, except that only the silent device can be opened.
struct OnlySilent(Speakers);

impl Output for OnlySilent {
    fn devices(&mut self) -> Vec<Device> {
        self.0.devices()
    }

    fn watch(&mut self, changed: Box<dyn Fn(Change) + Send>) -> Option<Watch> {
        self.0.watch(changed)
    }

    fn open(
        &mut self,
        device: Option<&str>,
        render: Render,
        lost: Lost,
    ) -> Result<Box<dyn Stream>, Error> {
        match device {
            Some(id)
                if self
                    .devices()
                    .iter()
                    .any(|one| is_silent(one) && &*one.id == id) =>
            {
                self.0.open(device, render, lost)
            }
            _ => Err(Error::Output("not the silent device".to_owned())),
        }
    }
}

/// A program that records. It is killed when this is dropped.
struct Recorder(Child);

impl Drop for Recorder {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

/// Records with `ffmpeg`, from what these arguments name.
#[cfg(not(target_os = "linux"))]
fn record_with(from: &[&str], to: &Path) -> Recorder {
    let mut program = Command::new("ffmpeg");
    program.args(["-nostdin", "-v", "warning", "-y"]).args(from);
    program.args([
        "-ac",
        "2",
        "-ar",
        "48000",
        "-f",
        "f32le",
        "-flush_packets",
        "1",
    ]);
    Recorder(program.arg(to).spawn().unwrap())
}

fn wait(inbox: &Receiver<Event>, wanted: impl Fn(&Event) -> bool) -> Event {
    loop {
        let event = inbox.recv_timeout(Duration::from_secs(10)).unwrap();
        if wanted(&event) {
            return event;
        }
    }
}

/// Whether this process sleeps while nothing plays and nothing changes.
fn assert_quiet() {
    // To count takes some wakes as well.
    let (before, begin) = (wakes(), wakes());
    std::thread::sleep(Duration::from_secs(3));
    let woken = (wakes() - begin).saturating_sub(begin - before);
    println!("{woken} wakes in three quiet seconds");
    assert!(woken < 10);
}

/// The device's id. It shows up a moment after it was made.
fn listed(audio: &Audio, inbox: &Receiver<Event>) -> Arc<str> {
    let begin = Instant::now();
    loop {
        audio.list_devices();
        let Event::Devices(devices) = wait(inbox, |event| matches!(event, Event::Devices(_)))
        else {
            panic!()
        };
        if let Some(device) = devices.into_iter().find(is_silent) {
            return device.id;
        }
        assert!(begin.elapsed() < Duration::from_secs(5), "it is not listed");
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// How many frames of the tone go round once.
const ROUND: usize = 480;

/// A tone of 100 Hz that begins at its loudest.
fn tone(frame: usize) -> f32 {
    let turn = (frame % ROUND) as f64 / ROUND as f64 * std::f64::consts::TAU;
    (turn.cos() * 0.5) as f32
}

/// The left channel of a recording, from the first sound on.
fn heard_in(recording: &Path) -> Vec<f32> {
    let recorded = fs::read(recording).unwrap();
    let left = recorded
        .as_chunks::<8>()
        .0
        .iter()
        .map(|frame| f32::from_le_bytes(frame[..4].try_into().unwrap()));
    left.skip_while(|sample| *sample == 0.0).collect()
}

/// Whether four seconds of the tone were heard without a gap, a jump or a sample that was changed.
fn assert_whole(heard: &[f32]) {
    if EXACT {
        let wrong = (0..192_000)
            .filter(|frame| heard.get(*frame) != Some(&tone(*frame)))
            .count();
        println!("{wrong} of 192000 frames differ from the files");
        assert_eq!(wrong, 0);
        return;
    }
    // The device may have another rate and fewer bits. A tone is still one where every sample
    // follows from the two before it, and a piece that is missing or silent is where it does not.
    let bend = 2.0 * (std::f64::consts::TAU / ROUND as f64).cos();
    let end = heard
        .iter()
        .rposition(|sample| sample.abs() > 0.01)
        .unwrap();
    let inside = &heard[200..end - 200];
    let off = inside
        .array_windows()
        .map(|[a, b, c]| (f64::from(*a) + f64::from(*c) - bend * f64::from(*b)).abs());
    let (most, at) = off
        .zip(0..)
        .max_by(|(one, _), (other, _)| one.total_cmp(other))
        .unwrap();
    println!("{end} frames of the tone, off by {most} at most, at {at}");
    assert!(end.abs_diff(192_000) < 200, "{end}");
    assert!(most < 0.002, "{most} at {at}");
}

#[test]
#[ignore = "needs a device that gives back what it is given"]
fn a_real_device_gets_every_sample_and_may_go_away() {
    let dir = tempfile::tempdir().unwrap();
    let sink = Sink::new();
    let recording = dir.path().join("recording");
    let recorder = record(&recording);
    let (events, inbox) = channel();
    let audio = Audio::start(OnlySilent(Speakers), move |event| {
        events.send(event).ok();
    })
    .unwrap();
    let id = listed(&audio, &inbox);
    // The recorder connects.
    std::thread::sleep(CONNECTS);
    audio.device(Some(id));
    // The second goes on where the first ends.
    let one = wave(dir.path(), "a.wav", (0..96_000).map(tone));
    let two = wave(dir.path(), "b.wav", (96_000..192_000).map(tone));
    let asked = Instant::now();
    audio.load(song(1, &one, Duration::ZERO));
    audio.prepare(Some(song(2, &two, Duration::ZERO)));
    audio.play();
    let Event::Sounding { heard, .. } = wait(&inbox, sounding(1)) else {
        panic!()
    };
    println!("heard {:?} after it was asked for", heard - asked);
    let Event::Sounding { heard: join, .. } = wait(&inbox, sounding(2)) else {
        panic!()
    };
    println!("the join came {:?} later", join - heard);
    assert!((join - heard).abs_diff(Duration::from_secs(2)) < Duration::from_millis(40));
    wait(&inbox, over(2));
    std::thread::sleep(Duration::from_secs(1));
    drop(recorder);
    assert_whole(&heard_in(&recording));
    // Nothing plays, so nothing wakes.
    assert_quiet();
    // The device goes away in the middle of a song, and nothing else may be opened.
    audio.load(song(3, &one, Duration::ZERO));
    audio.play();
    wait(&inbox, sounding(3));
    drop(sink);
    wait(&inbox, |event| matches!(event, Event::NoOutput(_)));
}

/// Without a device of its own, the sound goes where the system has it, and goes on there when that
/// changes. The song is played so low that nobody hears it on the way.
#[cfg(not(target_os = "linux"))]
#[test]
#[ignore = "needs a device that gives back what it is given"]
fn the_choice_of_the_system_is_followed() {
    let dir = tempfile::tempdir().unwrap();
    let path = wave(dir.path(), "a.wav", (0..960_000).map(tone));
    let (events, inbox) = channel();
    let audio = Audio::start(Speakers, move |event| {
        events.send(event).ok();
    })
    .unwrap();
    let low = Song {
        gain: 0.001,
        ..song(1, &path, Duration::ZERO)
    };
    let sink = Sink::new();
    let id = listed(&audio, &inbox);
    let recording = dir.path().join("recording");
    let recorder = record(&recording);
    std::thread::sleep(CONNECTS);
    #[cfg(target_os = "macos")]
    {
        // First through whatever this computer has.
        audio.load(low);
        audio.play();
        wait(&inbox, sounding(1));
        sink.choose();
    }
    wait(
        &inbox,
        |event| matches!(event, Event::Route(route) if route.system.as_ref() == Some(&id)),
    );
    // Where there is no other device, this one is the choice.
    #[cfg(windows)]
    {
        audio.load(low);
        audio.play();
        wait(&inbox, sounding(1));
    }
    std::thread::sleep(Duration::from_secs(2));
    drop(recorder);
    let heard = heard_in(&recording);
    assert!(heard.len() > 48_000, "{} frames came there", heard.len());
    // Pulled out, which stops the music.
    drop(sink);
    wait(&inbox, |event| matches!(event, Event::Unplugged));
}

/// Every system says so when a device comes or goes, without being asked.
#[test]
#[ignore = "needs a device that gives back what it is given"]
fn real_devices_are_noticed() {
    let (events, inbox) = channel();
    let audio = Audio::start(OnlySilent(Speakers), move |event| {
        events.send(event).ok();
    })
    .unwrap();
    let listed = |event: &Event, wanted: bool| match event {
        Event::Devices(devices) => devices.iter().any(is_silent) == wanted,
        _ => false,
    };
    audio.list_devices();
    wait(&inbox, |event| listed(event, false));
    let begin = Instant::now();
    let sink = Sink::new();
    wait(&inbox, |event| listed(event, true));
    println!("noticed {:?} after it was made", begin.elapsed());
    let begin = Instant::now();
    drop(sink);
    wait(&inbox, |event| listed(event, false));
    println!("noticed {:?} after it went", begin.elapsed());
    std::thread::sleep(Duration::from_secs(1));
    assert_quiet();
    let begin = Instant::now();
    drop(audio);
    assert!(begin.elapsed() < Duration::from_millis(200));
}
