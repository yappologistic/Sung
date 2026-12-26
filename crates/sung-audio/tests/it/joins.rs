//! One song after the other, to the sample.

use std::path::PathBuf;
use std::time::Duration;

use sung_audio::{Event, RATE};

use crate::rig::{
    Rig, decoded, decoded_whole, decoded_with, ffmpeg, mark, over, ruler, song, sounding,
};

/// The two halves of one tone, as two files of a format, become one tone again: what is heard is
/// one file's samples and then the other's, with nothing between, and as long as the tone.
fn joins(ending: &str, codec: &[&str], source_rate: u32) {
    let dir = tempfile::tempdir().unwrap();
    let mut paths = Vec::new();
    // Two and one and a half seconds, neither a whole number of codec frames.
    let halves = [2.0, 1.5];
    for (number, length) in halves.iter().enumerate() {
        let path = dir.path().join(format!("{number}.{ending}"));
        let tone = format!("sine=440.7:r={source_rate}:d={length}");
        let mut args = vec!["-f", "lavfi", "-i", &tone, "-af", "volume=4", "-ac", "2"];
        args.extend(codec);
        args.push(path.to_str().unwrap());
        ffmpeg(&args);
        paths.push(path);
    }
    // Version 6.1 plays what fills the last packet of AAC, unless it is told how long the sound is.
    let alone = |(path, length): (&PathBuf, &f64)| match ending {
        "m4a" => decoded_with(path, &["-t", &length.to_string()]),
        _ => decoded(path),
    };
    let parts: Vec<Vec<f32>> = paths.iter().zip(&halves).map(alone).collect();
    let whole = (halves.iter().sum::<f64>() * f64::from(RATE)) as usize;
    let expected = parts.concat();
    assert!(
        expected.len().abs_diff(whole) <= 4,
        "{ending} is not trimmed"
    );

    let mut rig = Rig::new();
    rig.audio.load(song(1, &paths[0], Duration::ZERO));
    rig.audio.prepare(Some(song(2, &paths[1], Duration::ZERO)));
    rig.hold(decoded_whole(1));
    rig.hold(decoded_whole(2));
    rig.audio.play();
    rig.until(over(2));
    assert!(
        !rig.events
            .iter()
            .any(|event| matches!(event, Event::Waiting { .. }))
    );
    // Encoders may leave the very first samples at zero, so the ends are lined up instead.
    let end = rig.heard.iter().rposition(|sample| *sample != 0.0).unwrap();
    let last = expected.iter().rposition(|sample| *sample != 0.0).unwrap();
    let start = end - last;
    assert!(
        rig.heard[start..=end] == expected[..=last],
        "{ending} does not join"
    );
}

#[test]
fn flac() {
    joins("flac", &["-c:a", "flac"], 44_100);
}

#[test]
fn mp3() {
    joins("mp3", &["-c:a", "libmp3lame", "-b:a", "192k"], 44_100);
}

#[test]
fn aac() {
    joins("m4a", &["-c:a", "aac", "-b:a", "128k"], 44_100);
}

#[test]
fn opus_in_webm() {
    joins("webm", &["-c:a", "libopus", "-b:a", "128k"], 48_000);
}

#[test]
fn vorbis() {
    joins("ogg", &["-c:a", "libvorbis"], 44_100);
}

#[test]
fn a_long_chain_loses_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let frames = 30_011;
    let path = ruler(dir.path(), "a.wav", frames);
    let mut rig = Rig::new();
    rig.audio.load(song(1, &path, Duration::ZERO));
    rig.audio.prepare(Some(song(2, &path, Duration::ZERO)));
    rig.hold(decoded_whole(1));
    rig.hold(decoded_whole(2));
    rig.audio.play();
    for key in 2..8 {
        rig.until(sounding(key));
        if key < 7 {
            rig.audio
                .prepare(Some(song(key + 1, &path, Duration::ZERO)));
            rig.hold(decoded_whole(key + 1));
        }
    }
    rig.until(over(7));
    let expected: Vec<f32> = (0..7).flat_map(|_| (0..frames).map(mark)).collect();
    let wrong = rig.sound().iter().zip(&expected).position(|(a, b)| a != b);
    assert_eq!(
        wrong.map(|at| (at / frames, at % frames, rig.sound()[at])),
        None
    );
    assert!(rig.sound().len() >= expected.len());
    let overs = rig.overs();
    let keys: Vec<_> = overs.iter().map(|(key, ..)| *key).collect();
    assert_eq!(keys, [1, 2, 3, 4, 5, 6, 7]);
    assert!(overs.iter().all(|(_, listened, finished)| {
        *finished && listened.as_micros().abs_diff(625_229) < 2
    }));
}

#[test]
fn a_prepared_song_that_is_skipped_to_begins_at_its_first_sample() {
    let dir = tempfile::tempdir().unwrap();
    let long = ruler(dir.path(), "a.wav", 480_000);
    let next = ruler(dir.path(), "b.wav", 50_000);
    let mut rig = Rig::new();
    rig.audio.load(song(1, &long, Duration::from_secs(4)));
    rig.audio.prepare(Some(song(2, &next, Duration::ZERO)));
    rig.audio.play();
    rig.until(sounding(1));
    rig.until_heard(9_600);
    rig.audio.load(song(2, &next, Duration::ZERO));
    rig.until(over(2));
    assert!(!rig.overs()[0].2 && rig.overs()[1].2);
    // The whole of it was played, the first 10 ms of it under the end of the other.
    assert_eq!(rig.overs()[1].1.as_micros(), 1_041_666);
    let sound = rig.sound();
    let last = sound
        .iter()
        .rposition(|sample| *sample == mark(49_999))
        .unwrap();
    assert!((480..50_000).all(|frame| sound[last + 1 + frame - 50_000] == mark(frame)));
}
