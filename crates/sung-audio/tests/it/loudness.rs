//! Measuring songs, and the factor each is played with.

use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use sung_audio::{Error, Event, Gauge, Loudness, Song};
use sung_testkit::{alone, children};

use crate::rig::{Rig, decoded, decoded_whole, ffmpeg, mark, over, ruler, song, wave};

fn measure(path: &Path) -> Result<Loudness, Error> {
    let (sender, inbox) = channel();
    let _gauge = Gauge::start(path, move |answer| sender.send(answer).unwrap()).unwrap();
    inbox.recv_timeout(Duration::from_secs(20)).unwrap()
}

/// A file of floating point samples made from a formula for each channel.
fn made(directory: &Path, formula: &str, seconds: u32) -> PathBuf {
    let path = directory.join("made.wav");
    let source = format!("aevalsrc={formula}:s=48000:d={seconds}");
    let name = path.to_str().unwrap();
    ffmpeg(&["-f", "lavfi", "-i", &source, "-c:a", "pcm_f32le", name]);
    path
}

fn near(value: f32, wanted: f32, room: f32) -> bool {
    (value - wanted).abs() <= room
}

/// The first two signals of EBU Tech 3341, and the true peak of its number 15: a tone whose
/// samples all miss its top by 3 dB.
#[test]
fn it_measures_as_the_standard_wants() {
    let dir = tempfile::tempdir().unwrap();
    for level in [-23.0_f32, -33.0] {
        let tone = format!("{}*sin(2*PI*1000*t)", 10_f32.powf(level / 20.0));
        let path = made(dir.path(), &format!("{tone}|{tone}"), 20);
        let found = measure(&path).unwrap();
        assert!(near(found.integrated, level, 0.11), "{level}: {found:?}");
        assert!(near(found.peak, level, 0.21), "{level}: {found:?}");
    }
    // A tone that begins at once has an edge, which is higher.
    let tone = r"0.5*min(1\,2*t)*min(1\,2*(5-t))*sin(2*PI*12000*t+PI/4)";
    let path = made(dir.path(), &format!("{tone}|{tone}"), 5);
    let samples = decoded(&path).into_iter().fold(0.0, f32::max);
    assert!(near(20.0 * samples.log10(), -9.03, 0.1));
    let found = measure(&path).unwrap();
    assert!((-6.41..=-5.79).contains(&found.peak), "{found:?}");
}

/// One channel becomes two on its way to the speakers, and what they play is what counts.
#[test]
fn it_measures_what_is_played() {
    let dir = tempfile::tempdir().unwrap();
    let path = made(dir.path(), "0.5*sin(2*PI*1000*t)", 5);
    let found = measure(&path).unwrap();
    let played = decoded(&path).into_iter().fold(0.0, f32::max);
    assert!(near(found.peak, 20.0 * played.log10(), 0.11), "{found:?}");
    // For a tone at 1 kHz in both channels loudness and peak are the same number.
    assert!(near(found.integrated, found.peak, 0.15), "{found:?}");
}

#[test]
fn silence_and_what_is_no_sound() {
    let dir = tempfile::tempdir().unwrap();
    let silence = Loudness {
        integrated: -70.0,
        peak: -70.0,
    };
    assert_eq!(measure(&made(dir.path(), "0|0", 2)), Ok(silence));
    let path = dir.path().join("text");
    std::fs::write(&path, "no sound").unwrap();
    assert!(matches!(measure(&path), Err(Error::Decode(_))));
}

#[test]
fn dropping_it_gives_up() {
    if !alone() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = made(dir.path(), "0.1|0.1", 600);
    let (sender, inbox) = channel();
    let gauge = Gauge::start(&path, move |answer| sender.send(answer).unwrap()).unwrap();
    let me = std::process::id();
    while children(me, "ffmpeg").unwrap().is_empty() {
        std::thread::park_timeout(Duration::from_millis(5));
    }
    let begin = Instant::now();
    drop(gauge);
    assert!(begin.elapsed() < Duration::from_millis(500));
    assert!(inbox.recv().is_err(), "it answered all the same");
    assert_eq!(children(me, "ffmpeg").unwrap(), Vec::<u32>::new());
}

#[test]
fn every_song_has_its_own_factor_from_its_first_sample_to_its_last() {
    let dir = tempfile::tempdir().unwrap();
    let path = ruler(dir.path(), "a.wav", 48_000);
    let at = |key, gain| Song {
        gain,
        ..song(key, &path, Duration::ZERO)
    };
    let mut rig = Rig::new();
    rig.audio.load(at(1, 0.5));
    rig.audio.prepare(Some(at(2, 0.25)));
    rig.audio.play();
    rig.hold(decoded_whole(2));
    rig.until(over(2));
    let sound = rig.sound();
    let expected = (0..96_000).map(|frame| {
        let gain = if frame < 48_000 { 0.5 } else { 0.25 };
        mark(frame % 48_000) * gain
    });
    let wrong = sound.iter().zip(expected).filter(|(a, b)| **a != *b);
    assert_eq!(wrong.count(), 0);
}

/// A quiet song has a loud moment too. What the device is given past full scale it cuts off.
#[test]
fn a_quiet_song_made_louder_is_bent_and_not_cut() {
    let dir = tempfile::tempdir().unwrap();
    let steps = [0.2, 0.44, 0.46, 0.6, 0.9, -0.9];
    let samples = (0..48_000).map(|frame| steps[frame / 8_000]);
    let path = wave(dir.path(), "a.wav", samples);
    let mut rig = Rig::new();
    rig.audio.load(Song {
        gain: 2.0,
        ..song(1, &path, Duration::ZERO)
    });
    rig.audio.play();
    rig.until(over(1));
    let heard: Vec<f32> = (0..6).map(|n| rig.sound()[n * 8_000 + 4_000]).collect();
    assert_eq!(heard[..2], [0.4, 0.88], "what has room is left as it is");
    assert!(heard[2] > 0.891 && heard[2] < 0.92);
    assert!(
        heard[2] < heard[3] && heard[3] < heard[4] && heard[4] <= 1.0,
        "{heard:?}"
    );
    assert_eq!(heard[5], -heard[4]);
}

#[test]
fn the_first_sample_ever_has_the_volume_that_was_set() {
    let dir = tempfile::tempdir().unwrap();
    let path = ruler(dir.path(), "a.wav", 48_000);
    let mut rig = Rig::new();
    rig.audio.volume(0.5);
    rig.audio.load(song(1, &path, Duration::ZERO));
    rig.audio.play();
    rig.until_heard(1_000);
    let wrong = (0..1_000).filter(|frame| rig.sound()[*frame] != mark(*frame) * 0.125);
    assert_eq!(wrong.count(), 0);
}

#[test]
fn a_factor_that_changes_glides_and_survives_a_seek() {
    let dir = tempfile::tempdir().unwrap();
    let path = ruler(dir.path(), "a.wav", 60 * 48_000);
    let mut rig = Rig::new();
    rig.audio.load(song(1, &path, Duration::ZERO));
    rig.audio.play();
    rig.until_heard(96_000);
    rig.audio.gain(1, 0.5);
    rig.until_heard(200_000);
    let sound = rig.sound();
    let ratio = |frame: usize| sound[frame] / mark(frame);
    assert_eq!(ratio(95_000), 1.0);
    assert_eq!(ratio(199_000), 0.5);
    let largest = (95_000..199_000)
        .map(|frame| (ratio(frame) - ratio(frame + 1)).abs())
        .fold(0.0, f32::max);
    // 480 steps from 1 to 0.5.
    assert!(largest < 0.0011, "{largest}");
    let target = Duration::from_secs(50);
    rig.audio.seek(target);
    rig.until(|event| matches!(event, Event::Sounding { at, .. } if *at >= target));
    rig.until_heard(rig.sound().len() + 24_000);
    let last = *rig.sound().last().unwrap();
    let quiet = (mark(50 * 48_000) * 0.5)..=(mark(60 * 48_000) * 0.5);
    assert!(quiet.contains(&last), "{last}");
}
