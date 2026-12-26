//! Songs whose first moments were decoded before they were asked for. They have to sound the same as
//! any other.

use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::time::Duration;

use sung_audio::{Beginning, Error, Event, Opening, Pace, Song};

use crate::rig::{Rig, ffmpeg, over, ruler, song, sounding};

const PATIENCE: Duration = Duration::from_secs(20);

fn open(path: &Path, start: Duration, pace: Pace) -> Result<Beginning, Error> {
    let (sender, inbox) = channel();
    let opening = Opening::start(path, start, pace, move |answer| {
        sender.send(answer).unwrap();
    });
    let answer = inbox.recv_timeout(PATIENCE).unwrap();
    drop(opening);
    answer
}

/// Plays a song to its end and returns what was heard.
fn play(song: Song) -> Vec<f32> {
    let mut rig = Rig::new();
    let key = song.key;
    rig.audio.load(song);
    rig.audio.play();
    rig.until(over(key));
    assert!(rig.overs()[0].2, "{:?}", rig.events);
    rig.sound().to_vec()
}

/// Noise without a silent beginning, in the formats that songs come in.
fn noises(directory: &Path, seconds: f32) -> Vec<PathBuf> {
    let source = format!("anoisesrc=color=pink:amplitude=0.5:r=44100:d={seconds}:seed=1");
    let kinds = [
        ("a.webm", "libopus"),
        ("a.m4a", "aac"),
        ("a.mp3", "libmp3lame"),
        ("a.flac", "flac"),
    ];
    let made = kinds.map(|(name, codec)| {
        let path = directory.join(name);
        let to = path.to_str().unwrap();
        ffmpeg(&["-f", "lavfi", "-i", &source, "-ac", "2", "-c:a", codec, to]);
        path
    });
    made.into()
}

#[track_caller]
fn sounds_the_same(path: &Path, start: Duration, pace: Pace) {
    let plain = Song {
        pace,
        ..song(1, path, start)
    };
    let held = Song {
        beginning: Some(open(path, start, pace).unwrap()),
        ..plain.clone()
    };
    let (plain, held) = (play(plain), play(held));
    let differs = plain
        .iter()
        .zip(&held)
        .position(|(one, other)| one != other);
    assert_eq!(
        differs,
        None,
        "{} from {start:?} at {pace:?}",
        path.display()
    );
    // Whatever comes after the last sample is silence.
    let sound = |heard: &[f32]| heard.iter().rposition(|sample| *sample != 0.0);
    assert_eq!(sound(&plain), sound(&held));
    assert!(sound(&plain) > Some(10_000));
}

#[test]
fn a_song_with_a_held_beginning_has_the_same_samples() {
    let dir = tempfile::tempdir().unwrap();
    for path in noises(dir.path(), 4.0) {
        sounds_the_same(&path, Duration::ZERO, Pace::default());
        sounds_the_same(&path, Duration::from_millis(1234), Pace::default());
        for keep_pitch in [false, true] {
            let speed = 1.25;
            sounds_the_same(&path, Duration::ZERO, Pace { speed, keep_pitch });
        }
    }
}

/// All of it is held, and the decoder that follows has nothing to add.
#[test]
fn a_song_shorter_than_what_is_held_ends_where_it_ends() {
    let dir = tempfile::tempdir().unwrap();
    for path in noises(dir.path(), 0.7) {
        sounds_the_same(&path, Duration::ZERO, Pace::default());
    }
}

/// With the file gone no decoder can say anything, and it is heard all the same.
#[test]
fn it_sounds_before_its_decoder_is_there() {
    let dir = tempfile::tempdir().unwrap();
    let path = ruler(dir.path(), "a.wav", 480_000);
    let beginning = Some(open(&path, Duration::ZERO, Pace::default()).unwrap());
    std::fs::remove_file(&path).unwrap();
    let mut rig = Rig::new();
    rig.audio.load(Song {
        beginning,
        ..song(1, &path, Duration::ZERO)
    });
    rig.audio.play();
    rig.until(sounding(1));
    rig.until(|event| matches!(event, Event::Broken { key: 1, .. }));
}

#[test]
fn a_beginning_of_something_else_is_not_used() {
    let dir = tempfile::tempdir().unwrap();
    let paths = noises(dir.path(), 3.0);
    let [path, other] = [&paths[0], &paths[3]];
    let pace = Pace {
        speed: 1.25,
        keep_pitch: false,
    };
    let second = Duration::from_secs(1);
    let right = play(song(1, path, Duration::ZERO));
    for wrong in [
        open(other, Duration::ZERO, Pace::default()),
        open(path, second, Pace::default()),
        open(path, Duration::ZERO, pace),
    ] {
        let heard = play(Song {
            beginning: Some(wrong.unwrap()),
            ..song(1, path, Duration::ZERO)
        });
        assert_eq!(right, heard);
    }
}

#[test]
fn what_is_no_sound_has_no_beginning() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.webm");
    std::fs::write(&path, "no sound").unwrap();
    assert!(open(&path, Duration::ZERO, Pace::default()).is_err());
    assert!(open(&dir.path().join("none"), Duration::ZERO, Pace::default()).is_err());
}
