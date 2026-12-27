//! What a person has done to the sound, through the whole player.

use std::f32::consts::TAU;
use std::path::{Path, PathBuf};
use std::time::Duration;

use sung_audio::{Crossfeed, Event, FARTHEST, Room, Shape, Song};

use crate::rig::{Rig, over, ruler, song, sounding, wave};

const SECOND: Duration = Duration::from_secs(1);

fn tone(directory: &Path, seconds: usize, pitch: f32, size: f32) -> PathBuf {
    let samples = (0..seconds * 48_000).map(|n| {
        let turn = pitch * (n % 48_000) as f32 / 48_000.0;
        size * (TAU * turn).sin()
    });
    wave(directory, "tone.wav", samples)
}

fn playing(path: &Path, shape: Shape) -> Rig {
    let mut rig = Rig::new();
    rig.audio.shape(shape);
    rig.audio.load(song(1, path, Duration::ZERO));
    rig.audio.play();
    rig.until(sounding(1));
    rig
}

fn hall() -> Shape {
    Shape {
        room: Room::Hall,
        depth: 1.0,
        ..Shape::default()
    }
}

/// How strong a tone is in this sound, 1 for a sine at full scale.
fn strength(sound: &[f32], pitch: f32) -> f32 {
    let (mut sin, mut cos) = (0.0_f64, 0.0_f64);
    for (n, sample) in sound.iter().enumerate() {
        let turn = f64::from(pitch) * (n % 48_000) as f64 / 48_000.0;
        let (s, c) = (std::f64::consts::TAU * turn).sin_cos();
        sin += s * f64::from(*sample);
        cos += c * f64::from(*sample);
    }
    (2.0 * sin.hypot(cos) / sound.len() as f64) as f32
}

/// Without effects each sample is the one in the file, and again once they were taken back.
#[test]
fn nothing_asked_for_leaves_every_sample_alone() {
    let dir = tempfile::tempdir().unwrap();
    let path = ruler(dir.path(), "a.wav", 5 * 48_000);
    let mut rig = playing(&path, Shape::default());
    rig.pull(SECOND);
    let up = Shape {
        tone: [4.0; 10],
        crossfeed: Crossfeed::Wide,
        singer: 1.0,
        ..hall()
    };
    rig.audio.shape(up);
    rig.pull(SECOND);
    rig.audio.shape(Shape::default());
    rig.until(over(1));
    let whole = crate::rig::decoded(&path);
    let heard = rig.sound();
    let same = |from: usize, to: usize| {
        let pairs = heard[from..to].iter().zip(&whole[from..to]);
        pairs.filter(|(a, b)| a.to_bits() == b.to_bits()).count()
    };
    assert_eq!(same(0, 47_000), 47_000);
    assert!(
        same(60_000, 90_000) < 300,
        "it was something else meanwhile"
    );
    assert_eq!(same(144_000, 240_000), 96_000);
}

/// Whatever is asked for, in whatever order and however soon, the sound never jumps.
#[test]
fn no_change_is_a_click() {
    let dir = tempfile::tempdir().unwrap();
    let path = tone(dir.path(), 13, 220.0, 0.5);
    let mut rig = playing(&path, Shape::default());
    let mut seed = 11_u32;
    let mut any = |of: u32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 16) % of
    };
    for round in 0..120 {
        let mut shape = Shape::default();
        if any(3) > 0 {
            shape.tone = std::array::from_fn(|_| any(25) as f32 - FARTHEST);
        }
        let rooms = [
            Room::None,
            Room::Hall,
            Room::Wide,
            Room::NextDoor,
            Room::Radio,
        ];
        shape.room = rooms[any(5) as usize];
        shape.depth = any(11) as f32 / 10.0;
        let feeds = [Crossfeed::Off, Crossfeed::Light, Crossfeed::Wide];
        shape.crossfeed = feeds[any(3) as usize];
        shape.singer = any(3) as f32 / 2.0;
        shape.limit = any(2) == 0;
        if round % 10 == 9 {
            shape = Shape::default();
        }
        rig.audio.original(any(6) == 0);
        rig.audio.shape(shape);
        rig.pull(Duration::from_millis(20 * u64::from(1 + any(8))));
    }
    // The tone itself moves by 0.0144 from one sample to the next, and the strained amplifier of the
    // radio by up to three times that.
    let steps = rig.sound().windows(2).map(|pair| (pair[1] - pair[0]).abs());
    let worst = steps.fold(0.0, f32::max);
    assert!(worst < 0.055, "{worst}");
}

/// A song that is raised past full scale is turned down at its peaks and keeps its form. The guard
/// that is there without the limiter bends it, which is heard as other tones.
#[test]
fn raised_peaks_are_limited_and_not_bent() {
    let dir = tempfile::tempdir().unwrap();
    let path = tone(dir.path(), 3, 500.0, 0.8);
    let bent = |limit| {
        let mut rig = Rig::new();
        rig.audio.shape(Shape {
            limit,
            ..Shape::default()
        });
        let song = Song {
            gain: 2.0,
            ..song(1, &path, Duration::ZERO)
        };
        rig.audio.load(song);
        rig.audio.play();
        rig.until(over(1));
        let sound = &rig.sound()[48_000..96_000];
        let peak = sound.iter().fold(0.0_f32, |most, x| most.max(x.abs()));
        assert!(peak <= if limit { 0.892 } else { 1.0 }, "{peak}");
        assert!(strength(sound, 500.0) > 0.85);
        strength(sound, 1_500.0)
    };
    assert!(bent(false) > 0.05);
    assert!(bent(true) < 0.001);
}

/// The bass comes up by itself, and with it nothing gets past full scale.
#[test]
fn a_loud_curve_does_not_clip() {
    let dir = tempfile::tempdir().unwrap();
    let path = tone(dir.path(), 3, 63.0, 0.88);
    let mut shape = Shape::default();
    shape.tone[1] = FARTHEST;
    let mut rig = playing(&path, shape);
    rig.until(over(1));
    let sound = &rig.sound()[48_000..96_000];
    assert!((strength(sound, 63.0) - 0.88).abs() < 0.03);
    assert!(strength(sound, 189.0) < 0.001, "it is bent");
}

#[test]
fn holding_the_original_is_the_song_as_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let path = ruler(dir.path(), "a.wav", 3 * 48_000);
    let mut rig = playing(&path, hall());
    rig.audio.original(true);
    rig.pull(SECOND);
    rig.audio.original(false);
    rig.until(over(1));
    let whole = crate::rig::decoded(&path);
    let start = rig.heard.iter().position(|sample| *sample != 0.0).unwrap();
    let file = &whole[5_000..40_000];
    // The limiter is 1.5 ms behind, and nothing else happens.
    let is_it = |by: usize| {
        let heard = &rig.heard[start + 5_000 + by..];
        heard.iter().zip(file).all(|(a, b)| a == b)
    };
    assert!((0..=72).any(is_it), "it is not the song");
}

/// The last echo of a hall is heard after the song, and is gone before the device rests.
#[test]
fn a_hall_rings_on_and_ends_softly() {
    let dir = tempfile::tempdir().unwrap();
    let path = tone(dir.path(), 2, 440.0, 0.5);
    let mut rig = playing(&path, hall());
    rig.until(over(1));
    let before = rig.heard.len();
    for _ in 0..12 {
        rig.step();
    }
    let after = &rig.heard[before..];
    let loudest = |part: &[f32]| part.iter().fold(0.0_f32, |most, x| most.max(x.abs()));
    assert!(loudest(&after[..960]) > 0.02, "it is cut off");
    assert!(
        loudest(&after[after.len() - 480..]) < 1e-6,
        "it does not end"
    );
    let steps = after.windows(2).map(|pair| (pair[1] - pair[0]).abs());
    assert!(steps.fold(0.0, f32::max) < 0.03);
    // Nothing of it comes back with the next song.
    let quiet = ruler(dir.path(), "b.wav", 48_000);
    rig.clear();
    rig.audio.load(song(2, &quiet, Duration::ZERO));
    rig.audio.play();
    rig.until(over(2));
    assert!(loudest(&rig.heard) < 0.05);
}

/// A song in mono is all middle, and is left as it is. That is told, also when it is over.
#[test]
fn a_song_in_mono_keeps_its_singer() {
    let dir = tempfile::tempdir().unwrap();
    let sides = tone(dir.path(), 6, 1_000.0, 0.5);
    let mono = dir.path().join("mono.wav");
    let (from, to) = (sides.to_str().unwrap(), mono.to_str().unwrap());
    crate::rig::ffmpeg(&["-i", from, "-af", "pan=stereo|c0=c0|c1=c0", to]);
    let singer = Shape {
        singer: 1.0,
        ..Shape::default()
    };
    let mut rig = playing(&mono, singer);
    rig.until(|event| *event == Event::Mono(true));
    rig.audio.prepare(Some(song(2, &sides, Duration::ZERO)));
    rig.until(over(1));
    let sound = rig.sound();
    // From its first moment on.
    assert!(strength(&sound[4_800..24_000], 1_000.0) > 0.45);
    assert!(strength(&sound[192_000..240_000], 1_000.0) > 0.45);
    rig.until(|event| *event == Event::Mono(false));
    rig.until(over(2));
    // Only the left channel sounds, so half of it is middle.
    let sound = rig.sound();
    let sound = &sound[sound.len() - 96_000..sound.len() - 48_000];
    assert!((strength(sound, 1_000.0) - 0.26).abs() < 0.03);
}

/// A file may hold samples that are no numbers. A filter that has seen one gives nothing else from
/// then on, and every song after that would be lost.
#[test]
fn a_sample_that_is_no_number_spoils_only_itself() {
    let dir = tempfile::tempdir().unwrap();
    for wrong in [f32::NAN, f32::INFINITY, f32::MAX] {
        let samples = (0..4 * 48_000).map(|n| {
            if (48_000..48_010).contains(&n) {
                wrong
            } else {
                0.25 * (TAU * 440.0 * (n % 48_000) as f32 / 48_000.0).sin()
            }
        });
        let path = wave(dir.path(), "broken.wav", samples);
        let all = Shape {
            tone: [3.0; 10],
            crossfeed: Crossfeed::Light,
            singer: 0.5,
            limit: true,
            ..hall()
        };
        let mut rig = playing(&path, all);
        rig.until(over(1));
        let heard = rig.sound();
        assert!(heard.iter().all(|sample| sample.is_finite()), "{wrong}");
        let end = strength(&heard[3 * 48_000..4 * 48_000 - 4_800], 440.0);
        assert!(end > 0.05, "{wrong}: {end}");
    }
}
