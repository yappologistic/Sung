//! The real output, through PipeWire, into a device that nobody hears. Needs a sound server and
//! `pactl`, and adds a device to the desktop for some seconds, so it only runs when asked:
//! `cargo test -p sung-audio --test it device -- --ignored --nocapture`.

#![expect(
    clippy::disallowed_methods,
    reason = "a real device plays in real time, and the test waits as a person would"
)]

use std::fs;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use sung_audio::{
    Audio, Change, Device, Error, Event, Lost, Output, Render, Speakers, Stream, Watch,
};

use crate::rig::{mark, over, ruler, song, sounding};

const NAME: &str = "sung_test_null";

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
            Some(id) if id.contains(NAME) => self.0.open(device, render, lost),
            _ => Err(Error::Output("not the silent device".to_owned())),
        }
    }
}

/// A device that leads nowhere, for as long as this lives.
struct Sink(String);

impl Sink {
    fn new() -> Self {
        let output = Command::new("pactl")
            .args(["load-module", "module-null-sink"])
            .arg(format!("sink_name={NAME}"))
            .args(["rate=48000", "format=float32le", "channels=2"])
            .arg("sink_properties=priority.session=0")
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        Self(String::from_utf8(output.stdout).unwrap().trim().to_owned())
    }
}

impl Drop for Sink {
    fn drop(&mut self) {
        Command::new("pactl")
            .args(["unload-module", &self.0])
            .status()
            .ok();
    }
}

/// Records what the device is given.
struct Recorder(Child);

impl Drop for Recorder {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

fn wait(inbox: &Receiver<Event>, wanted: impl Fn(&Event) -> bool) -> Event {
    loop {
        let event = inbox.recv_timeout(Duration::from_secs(10)).unwrap();
        if wanted(&event) {
            return event;
        }
    }
}

/// How often the threads of this process were woken so far.
fn wakes() -> u64 {
    let tasks = fs::read_dir("/proc/self/task").unwrap();
    tasks
        .filter_map(|task| fs::read_to_string(task.unwrap().path().join("status")).ok())
        .filter_map(|status| {
            let line = status
                .lines()
                .find_map(|line| line.strip_prefix("voluntary_ctxt_switches:"))?;
            line.trim().parse::<u64>().ok()
        })
        .sum()
}

#[test]
#[ignore = "needs a sound server"]
fn a_real_device_gets_every_sample_and_may_go_away() {
    let dir = tempfile::tempdir().unwrap();
    let sink = Sink::new();
    let recording = dir.path().join("recording");
    let recorder = Recorder(
        Command::new("parec")
            .arg(format!("--device={NAME}.monitor"))
            .args([
                "--format=float32le",
                "--rate=48000",
                "--channels=2",
                "--raw",
                // Or it is killed with the last second still in its hands.
                "--latency-msec=20",
            ])
            .stdout(Stdio::from(fs::File::create(&recording).unwrap()))
            .spawn()
            .unwrap(),
    );
    let (events, inbox) = channel();
    let audio = Audio::start(OnlySilent(Speakers), move |event| {
        events.send(event).ok();
    })
    .unwrap();
    // The device shows up a moment after it was made.
    let begin = Instant::now();
    let id = loop {
        audio.list_devices();
        let Event::Devices(devices) = wait(&inbox, |event| matches!(event, Event::Devices(_)))
        else {
            panic!()
        };
        if let Some(device) = devices.into_iter().find(|device| device.id.contains(NAME)) {
            break device.id;
        }
        assert!(begin.elapsed() < Duration::from_secs(5), "it is not listed");
        std::thread::sleep(Duration::from_millis(100));
    };
    // The recorder connects.
    std::thread::sleep(Duration::from_millis(500));
    audio.device(Some(id));
    let one = ruler(dir.path(), "a.wav", 96_000);
    let two = ruler(dir.path(), "b.wav", 96_000);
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
    let recorded = fs::read(&recording).unwrap();
    let left: Vec<f32> = recorded
        .as_chunks::<8>()
        .0
        .iter()
        .map(|frame| f32::from_le_bytes(frame[..4].try_into().unwrap()))
        .collect();
    let first = left.iter().position(|sample| *sample != 0.0).unwrap();
    let wrong = (0..192_000)
        .filter(|frame| left.get(first + frame) != Some(&mark(frame % 96_000)))
        .count();
    println!("{wrong} of 192000 frames differ from the files");
    assert_eq!(wrong, 0);
    // Nothing plays, so nothing wakes.
    let before = wakes();
    std::thread::sleep(Duration::from_secs(2));
    println!("{} wakes in two silent seconds", wakes() - before);
    // The device goes away in the middle of a song, and nothing else may be opened.
    audio.load(song(3, &one, Duration::ZERO));
    audio.play();
    wait(&inbox, sounding(3));
    drop(sink);
    wait(&inbox, |event| matches!(event, Event::NoOutput(_)));
}

/// Every sound server says so when a device comes or goes, without being asked.
#[test]
#[ignore = "needs a sound server"]
fn real_devices_are_noticed() {
    let (events, inbox) = channel();
    let audio = Audio::start(OnlySilent(Speakers), move |event| {
        events.send(event).ok();
    })
    .unwrap();
    let listed = |event: &Event, wanted: bool| match event {
        Event::Devices(devices) => devices.iter().any(|device| device.id.contains(NAME)) == wanted,
        _ => false,
    };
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
    let before = wakes();
    std::thread::sleep(Duration::from_secs(3));
    println!("{} wakes in three quiet seconds", wakes() - before);
    let begin = Instant::now();
    drop(audio);
    assert!(begin.elapsed() < Duration::from_millis(200));
}
