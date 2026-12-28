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

use sung_audio::{
    Audio, Change, Device, Error, Event, Lost, Output, Render, Song, Speakers, Stream, Watch,
};
use sung_testkit::{alone, assert_no_leak, family, kill};

#[cfg(target_os = "linux")]
use self::linux::{EXACT, NAME, Sink, record, wakes};
#[cfg(target_os = "macos")]
use self::macos::{EXACT, NAME, Sink, record, wakes};
#[cfg(windows)]
use self::windows::{EXACT, NAME, Sink, record, wakes};
use crate::rig::{noise, over, song, sounding, wave};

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
        for program in family(self.0.id()).unwrap_or_default() {
            kill(program).ok();
        }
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
        let event = inbox.recv_timeout(Duration::from_secs(20)).unwrap();
        if wanted(&event) {
            return event;
        }
    }
}

/// How often this process is woken in a second.
fn wakes_a_second() -> u64 {
    const LONG: u64 = 5;
    // To count takes some wakes as well.
    let (before, begin) = (wakes(), wakes());
    std::thread::sleep(Duration::from_secs(LONG));
    (wakes() - begin).saturating_sub(begin - before) / LONG
}

/// Whether this process sleeps while nothing plays and nothing changes. The system may still be busy
/// with what was before, for some seconds.
fn assert_quiet() {
    let is_quiet = (0..3).any(|_| {
        let woken = wakes_a_second();
        println!("{woken} wakes in a quiet second");
        woken < 3
    });
    assert!(is_quiet);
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
        if let Some(device) = devices.iter().find(|device| is_silent(device)) {
            return Arc::clone(&device.id);
        }
        let late = begin.elapsed() > Duration::from_secs(5);
        assert!(!late, "it is not among {devices:?}");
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

/// Anything lower is no sound of ours.
const QUIET: f32 = 0.01;

/// The left channel of a recording, from the first sound on.
fn heard_in(recording: &Path) -> Vec<f32> {
    let recorded = fs::read(recording).unwrap();
    let left = recorded
        .as_chunks::<8>()
        .0
        .iter()
        .map(|frame| f32::from_le_bytes(frame[..4].try_into().unwrap()));
    // A device may hiss a little while nothing plays.
    left.skip_while(|sample| sample.abs() < QUIET).collect()
}

/// Frames of each of the two songs: 8 s.
const SONG: usize = 384_000;

/// Whether both songs were heard without a gap, a jump or a sample that was changed.
fn assert_whole(heard: &[f32], exact: bool) {
    if exact {
        let wrong = (0..2 * SONG)
            .filter(|frame| heard.get(*frame) != Some(&tone(*frame)))
            .count();
        println!("{wrong} of {} frames differ from the files", 2 * SONG);
        assert_eq!(wrong, 0);
        return;
    }
    let (end, jumps) = jumps(heard);
    assert!(jumps.is_empty(), "{jumps:?}");
    assert!(end.abs_diff(2 * SONG) < 200, "{end}");
}

/// How many frames of the tone there are, and the pieces where it does not go on as it should: from
/// and to which frame, and by how much at most. The device may have another rate and fewer bits. A
/// tone is still one where every sample follows from the two before it, and a piece that is missing
/// or silent is where it does not.
fn jumps(heard: &[f32]) -> (usize, Vec<(usize, usize, f64)>) {
    let bend = 2.0 * (std::f64::consts::TAU / ROUND as f64).cos();
    let end = heard.iter().rposition(|sample| sample.abs() > QUIET);
    let end = end.unwrap() + 1;
    let inside = &heard[200..end - 200];
    let off = inside
        .array_windows()
        .map(|[a, b, c]| (f64::from(*a) + f64::from(*c) - bend * f64::from(*b)).abs());
    let mut pieces: Vec<(usize, usize, f64)> = Vec::new();
    for (at, off) in (200..).zip(off).filter(|(_, off)| *off > 0.002) {
        match pieces.last_mut() {
            Some((_, to, most)) if at - *to < ROUND => (*to, *most) = (at, most.max(off)),
            _ => pieces.push((at, at, off)),
        }
    }
    println!("{end} frames of the tone, not as it should be at {pieces:?}");
    (end, pieces)
}

#[test]
#[ignore = "needs a device that gives back what it is given"]
fn a_real_device_gets_every_sample_and_may_go_away() {
    let sink = Sink::new();
    let (audio, inbox, heard) = through(&sink);
    assert_whole(&heard, EXACT);
    // Nothing plays, so nothing wakes.
    assert_quiet();
    // The device goes away in the middle of a song, and nothing else may be opened.
    let dir = tempfile::tempdir().unwrap();
    let path = wave(dir.path(), "a.wav", (0..96_000).map(tone));
    audio.load(song(3, &path, Duration::ZERO));
    audio.play();
    wait(&inbox, sounding(3));
    drop(sink);
    wait(&inbox, |event| matches!(event, Event::NoOutput(_)));
}

/// On Windows only a person can choose the rate of an output. The test above has whatever it is.
#[cfg(not(windows))]
#[test]
#[ignore = "needs a device that gives back what it is given"]
fn a_device_with_another_rate_plays_as_long_and_as_high() {
    let sink = Sink::with_rate(44_100);
    let (_audio, _inbox, heard) = through(&sink);
    assert_whole(&heard, false);
}

/// Plays two songs into the device that join, and returns what it was given.
fn through(_there: &Sink) -> (Audio, Receiver<Event>, Vec<f32>) {
    let dir = tempfile::tempdir().unwrap();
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
    let one = wave(dir.path(), "a.wav", (0..SONG).map(tone));
    let two = wave(dir.path(), "b.wav", (SONG..2 * SONG).map(tone));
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
    assert!((join - heard).abs_diff(Duration::from_secs(8)) < Duration::from_millis(40));
    wait(&inbox, over(2));
    std::thread::sleep(Duration::from_secs(1));
    drop(recorder);
    (audio, inbox, heard_in(&recording))
}

/// Without a device of its own, the sound goes where the system has it, and goes on there when that
/// changes. The song is played so low that it disturbs nobody on the way.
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
        gain: 0.05,
        ..song(1, &path, Duration::ZERO)
    };
    let sink = Sink::new();
    // Where there is no other device, this one is the choice.
    #[cfg(windows)]
    wait(
        &inbox,
        |event| matches!(event, Event::Route(route) if route.system.is_some()),
    );
    let recording = dir.path().join("recording");
    let recorder = record(&recording);
    std::thread::sleep(CONNECTS);
    #[cfg(target_os = "macos")]
    let id = listed(&audio, &inbox);
    // On a Mac it goes through whatever that has first.
    audio.load(low);
    audio.play();
    wait(&inbox, sounding(1));
    #[cfg(target_os = "macos")]
    {
        sink.choose();
        wait(
            &inbox,
            |event| matches!(event, Event::Route(route) if route.system.as_ref() == Some(&id)),
        );
    }
    std::thread::sleep(Duration::from_secs(2));
    drop(recorder);
    let heard = heard_in(&recording);
    assert!(heard.len() > 48_000, "{} frames came there", heard.len());
    // Pulled out, which stops the music.
    drop(sink);
    wait(&inbox, |event| matches!(event, Event::Unplugged));
}

/// The one that was chosen goes while it plays. That is told, for whoever wants the music to pause
/// then, and the sound is there again once the output is.
#[test]
#[ignore = "needs a device that gives back what it is given"]
fn a_chosen_output_may_be_pulled_out_and_put_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = wave(dir.path(), "a.wav", (0..60 * 48_000).map(tone));
    let (events, inbox) = channel();
    let audio = Audio::start(Speakers, move |event| {
        events.send(event).ok();
    })
    .unwrap();
    let sink = Sink::new();
    let id = listed(&audio, &inbox);
    audio.device(Some(Arc::clone(&id)));
    audio.load(Song {
        gain: 0.05,
        ..song(1, &path, Duration::ZERO)
    });
    audio.play();
    wait(&inbox, sounding(1));
    std::thread::sleep(Duration::from_secs(1));
    let begin = Instant::now();
    drop(sink);
    wait(&inbox, |event| matches!(event, Event::Unplugged));
    println!("told {:?} after it was pulled out", begin.elapsed());
    audio.pause();

    let _sink = Sink::new();
    assert_eq!(listed(&audio, &inbox), id);
    let recording = dir.path().join("recording");
    let recorder = record(&recording);
    std::thread::sleep(CONNECTS);
    audio.play();
    std::thread::sleep(Duration::from_secs(3));
    drop(recorder);
    let heard = heard_in(&recording);
    assert!(heard.len() > 48_000, "{} frames came there", heard.len());
}

/// Speakers of which one is asked for that nobody has.
struct Nobodys(Speakers);

impl Output for Nobodys {
    fn devices(&mut self) -> Vec<Device> {
        self.0.devices()
    }

    fn watch(&mut self, changed: Box<dyn Fn(Change) + Send>) -> Option<Watch> {
        self.0.watch(changed)
    }

    fn open(
        &mut self,
        _: Option<&str>,
        render: Render,
        lost: Lost,
    ) -> Result<Box<dyn Stream>, Error> {
        self.0.open(Some("nobody's"), render, lost)
    }
}

#[test]
#[ignore = "needs a device that gives back what it is given"]
fn an_output_that_is_not_there_is_named_so() {
    let dir = tempfile::tempdir().unwrap();
    let path = wave(dir.path(), "a.wav", (0..48_000).map(tone));
    let _sink = Sink::new();
    let (events, inbox) = channel();
    let audio = Audio::start(Nobodys(Speakers), move |event| {
        events.send(event).ok();
    })
    .unwrap();
    listed(&audio, &inbox);
    audio.load(song(1, &path, Duration::ZERO));
    audio.play();
    let Event::NoOutput(error) = wait(&inbox, |event| matches!(event, Event::NoOutput(_))) else {
        panic!()
    };
    assert_eq!(
        error,
        Error::Output("the chosen device is not there".to_owned())
    );
}

/// Each time the output asks for more, some of what it had is left. If that were not so there would
/// be a gap, whatever the device makes of it.
#[cfg(not(target_os = "linux"))]
#[test]
#[ignore = "needs a device that gives back what it is given"]
fn an_output_never_runs_dry() {
    never_runs_dry(&Sink::new());
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "needs a device that gives back what it is given"]
fn an_output_with_another_rate_never_runs_dry() {
    never_runs_dry(&Sink::with_rate(44_100));
}

#[cfg(not(target_os = "linux"))]
fn never_runs_dry(_there: &Sink) {
    use sung_native::sound;

    let is_ours = |output: &sound::Output| output.name.contains(NAME);
    let begin = Instant::now();
    let output = loop {
        if let Some(output) = sound::outputs().unwrap().into_iter().find(is_ours) {
            break output;
        }
        assert!(begin.elapsed() < Duration::from_secs(5), "it is not listed");
        std::thread::sleep(Duration::from_millis(100));
    };
    let dir = tempfile::tempdir().unwrap();
    let recording = dir.path().join("recording");
    let recorder = record(&recording);
    std::thread::sleep(CONNECTS);
    let (tell, told) = channel();
    let mut done = 0;
    let render = move |out: &mut [f32], delay| {
        for frame in out.as_chunks_mut::<2>().0 {
            *frame = [tone(done); 2];
            done += 1;
        }
        tell.send((Instant::now(), done, delay)).ok();
    };
    let stream = sound::Stream::open(Some(&output.id), 48_000, render, || {}).unwrap();
    stream.play().unwrap();
    std::thread::sleep(Duration::from_secs(40));
    stream.pause();
    drop(stream);
    drop(recorder);
    let asked: Vec<_> = told.iter().collect();
    // The first finds an empty buffer, so its delay is that of the device alone.
    let (_, _, empty) = asked[0];
    let left = asked[1..]
        .iter()
        .map(|(_, _, delay)| delay.saturating_sub(empty));
    let least = left.min().unwrap();
    let waits = asked.windows(2).map(|two| two[1].0 - two[0].0);
    println!(
        "{} pieces, {least:?} left at least, {empty:?} for the device",
        asked.len()
    );
    println!("the longest wait was {:?}", waits.max().unwrap());
    let heard = heard_in(&recording);
    println!(
        "{} frames were given and {} recorded",
        asked[asked.len() - 1].1,
        heard.len()
    );
    jumps(&heard);
    assert!(least > Duration::from_millis(5), "{least:?}");
}

/// The output asks for sound 23 times a second. Little else is to happen for a song, and no more
/// than that once the decoder is well ahead.
#[test]
#[ignore = "needs a device that gives back what it is given"]
fn a_song_that_plays_wakes_little_but_the_output() {
    let dir = tempfile::tempdir().unwrap();
    let path = noise(dir.path(), 60);
    let (events, inbox) = channel();
    let audio = Audio::start(OnlySilent(Speakers), move |event| {
        events.send(event).ok();
    })
    .unwrap();
    let _sink = Sink::new();
    let id = listed(&audio, &inbox);
    audio.device(Some(id));
    audio.load(song(1, &path, Duration::ZERO));
    audio.play();
    wait(&inbox, sounding(1));
    std::thread::sleep(Duration::from_secs(5));
    let woken = wakes_a_second();
    println!("{woken} wakes in a second of a song");
    assert!(woken < 80);
}

#[test]
#[ignore = "needs a device that gives back what it is given"]
fn outputs_that_were_closed_leave_nothing() {
    if !alone() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = wave(dir.path(), "a.wav", (0..96_000).map(tone));
    let _sink = Sink::new();
    assert_no_leak(8, 2048, |_| {
        let (events, inbox) = channel();
        let audio = Audio::start(OnlySilent(Speakers), move |event| {
            events.send(event).ok();
        })
        .unwrap();
        audio.device(Some(listed(&audio, &inbox)));
        audio.load(song(1, &path, Duration::ZERO));
        audio.play();
        wait(&inbox, sounding(1));
    });
}

/// Every system says so when a device comes or goes, without being asked.
#[test]
#[ignore = "needs a device that gives back what it is given"]
fn real_devices_are_noticed() {
    // Windows may have it from before.
    drop(Sink::new());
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
