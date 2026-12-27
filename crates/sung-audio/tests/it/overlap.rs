//! Two songs at once at the join, and the slow fade of the sleep timer.

use std::iter::repeat_n;
use std::path::Path;
use std::time::Duration;

use sung_audio::{Blend, Event, Feed, Input, Song};

use crate::rig::{Rig, decoded, decoded_whole, over, song, sounding, wave};

const SECOND: Duration = Duration::from_secs(1);

/// `seconds` of one value.
fn flat(directory: &Path, name: &str, seconds: usize, value: f32) -> std::path::PathBuf {
    wave(directory, name, repeat_n(value, seconds * 48_000))
}

fn overlapping(key: u64, path: &Path, overlap: Duration) -> Song {
    Song {
        overlap,
        ..song(key, path, Duration::ZERO)
    }
}

/// A song whose end is known early enough for the longest overlap.
fn with_tail(song: Song) -> Song {
    Song {
        tail: Duration::from_secs(12),
        ..song
    }
}

#[test]
fn the_end_and_the_beginning_sound_together_at_even_power() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (
        flat(dir.path(), "a.wav", 5, 0.25),
        flat(dir.path(), "b.wav", 4, 0.5),
    );
    let mut rig = Rig::new();
    rig.audio.load(with_tail(song(1, &a, Duration::ZERO)));
    rig.audio.prepare(Some(overlapping(2, &b, 2 * SECOND)));
    rig.audio.play();
    rig.hold(decoded_whole(2));
    rig.until(sounding(1));
    let Event::Sounding { at, .. } = rig.until(sounding(2)) else {
        panic!()
    };
    assert_eq!(at, Duration::ZERO);
    assert!(rig.overs().is_empty(), "the old one still sounds");
    rig.until(over(2));
    assert_eq!(rig.overs(), [(1, 5 * SECOND, true), (2, 4 * SECOND, true)]);
    let sound = rig.sound();
    let sound = &sound[..7 * 48_000];
    let near = |value: f32, wanted: f32| (value - wanted).abs() < 1e-4;
    assert!(sound[..3 * 48_000].iter().all(|sample| *sample == 0.25));
    assert!(sound[5 * 48_000..].iter().all(|sample| *sample == 0.5));
    for (n, sample) in sound[3 * 48_000..5 * 48_000].iter().enumerate() {
        let part = n as f32 / 96_000.0 * std::f32::consts::FRAC_PI_2;
        assert!(near(*sample, 0.25 * part.cos() + 0.5 * part.sin()), "{n}");
    }
}

/// Two songs with a bass each, joined where the one fades and the other begins loud.
#[test]
fn by_ear_the_bass_of_one_song_takes_the_place_of_the_other() {
    let dir = tempfile::tempdir().unwrap();
    let tones = |name: &str, bass: f32, high: f32| {
        let tone = move |pitch: f32, n: usize| {
            let turn = pitch * (n % 48_000) as f32 / 48_000.0;
            0.2 * (std::f32::consts::TAU * turn).cos()
        };
        let samples = (0..6 * 48_000).map(move |n| tone(bass, n) + tone(high, n));
        wave(dir.path(), name, samples)
    };
    let (a, b) = (tones("a.wav", 40.0, 1_000.0), tones("b.wav", 50.0, 3_000.0));
    let mut rig = Rig::new();
    rig.audio.load(with_tail(song(1, &a, Duration::ZERO)));
    rig.audio.prepare(Some(Song {
        blend: Blend {
            comes: (0.0, 0.25),
            goes: (0.75, 1.0),
            bass: Some((0.4, 0.6)),
        },
        ..overlapping(2, &b, 4 * SECOND)
    }));
    rig.audio.play();
    rig.hold(decoded_whole(2));
    rig.until(over(2));
    let sound = &rig.sound()[..8 * 48_000];
    // Both songs are as they were outside of it.
    let [first, second] = [&a, &b].map(|path| decoded(path));
    let other = |(a, b): (&[f32], &[f32])| a.iter().zip(b).position(|(a, b)| a != b);
    assert_eq!(other((&sound[..2 * 48_000], &first)), None);
    assert_eq!(other((&sound[6 * 48_000..], &second[4 * 48_000..])), None);
    // Tenths of a second hold whole turns of all four tones.
    for (tenth, piece) in sound.as_chunks::<4_800>().0.iter().enumerate() {
        let of = |pitch| strength(piece, pitch) / 0.2;
        let (old, new) = (of(40.0), of(50.0));
        let part = (tenth as f32 / 10.0 - 2.0) / 4.0;
        if (0.05..0.38).contains(&part) {
            assert!(old > 0.98 && new < 0.15, "{part}: {old} {new}");
        } else if (0.62..0.95).contains(&part) {
            assert!(new > 0.98 && old < 0.15, "{part}: {old} {new}");
        }
        // Never two of them, and what lies above is there from either from the first on.
        assert!(old.hypot(new) < 1.1, "{part}: {old} {new}");
        let highs = of(1_000.0).hypot(of(3_000.0));
        assert!((0.97..1.45).contains(&highs), "{part}: {highs}");
    }
    // Nothing jumps: the steepest of these waves goes 0.08 from one sample to the next, and two
    // of them with their basses together less than twice that.
    let steps = sound.windows(2).map(|pair| (pair[0] - pair[1]).abs());
    assert!(steps.fold(0.0, f32::max) < 0.12);
}

/// How strong a tone is in this sound, 1 for a sine at full scale.
fn strength(sound: &[f32], pitch: f32) -> f32 {
    let (mut sin, mut cos) = (0.0, 0.0);
    for (n, sample) in sound.iter().enumerate() {
        let (s, c) = (std::f32::consts::TAU * pitch * n as f32 / 48_000.0).sin_cos();
        sin += s * sample;
        cos += c * sample;
    }
    2.0 * f32::hypot(sin, cos) / sound.len() as f32
}

/// Twelve seconds are more than a decoder keeps for a song that is not overlapped.
#[test]
fn the_longest_overlap_is_as_long_as_it_says() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (
        flat(dir.path(), "a.wav", 26, 0.25),
        flat(dir.path(), "b.wav", 26, 0.25),
    );
    let mut rig = Rig::new();
    rig.audio.load(with_tail(song(1, &a, Duration::ZERO)));
    rig.audio.play();
    rig.until(sounding(1));
    rig.pull(SECOND);
    rig.audio.prepare(Some(overlapping(2, &b, 12 * SECOND)));
    rig.until(over(2));
    assert_eq!(rig.sound().len() / 48_000, 26 + 26 - 12);
}

#[test]
fn another_song_or_place_ends_both_without_a_click() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, c) = (
        flat(dir.path(), "a.wav", 14, 0.5),
        flat(dir.path(), "b.wav", 30, 0.5),
        flat(dir.path(), "c.wav", 1, 0.5),
    );
    for seek in [true, false] {
        let mut rig = Rig::new();
        rig.audio.load(with_tail(song(1, &a, Duration::ZERO)));
        rig.audio.prepare(Some(overlapping(2, &b, 10 * SECOND)));
        rig.audio.play();
        rig.until(sounding(2));
        rig.pull(SECOND / 2);
        if seek {
            rig.audio.seek(29 * SECOND);
            rig.until(over(1));
            rig.until(over(2));
        } else {
            rig.audio.load(song(3, &c, Duration::ZERO));
            rig.until(over(3));
        }
        let ends = rig.overs();
        assert_eq!(ends[0].0, 1);
        assert!(ends[0].2 && ends[0].1 < 14 * SECOND, "{ends:?}");
        let steps = rig.sound().windows(2).map(|pair| (pair[0] - pair[1]).abs());
        let sound = rig.sound();
        let last = sound.iter().rposition(|sample| *sample != 0.0).unwrap();
        // The songs begin and end at full level, which is a step of its own.
        let steps = steps.take(last - 1).filter(|step| *step > 0.01).count();
        assert_eq!(steps, usize::from(!seek));
    }
}

/// Nobody waits for it in silence and nothing is left out: what is left of the first song sounds
/// with it.
#[test]
fn a_song_that_is_late_for_the_overlap_sets_in_when_it_is_here() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (
        flat(dir.path(), "a.wav", 6, 0.25),
        flat(dir.path(), "b.wav", 4, 0.5),
    );
    let feed = Feed::new(b.clone());
    let mut rig = Rig::new();
    rig.audio.load(with_tail(song(1, &a, Duration::ZERO)));
    let late = Song::new(2, Input::Feed(feed.clone()));
    rig.audio.prepare(Some(Song {
        overlap: 4 * SECOND,
        ..late
    }));
    rig.hold(decoded_whole(1));
    rig.audio.play();
    // One of the four seconds has passed when it arrives.
    rig.goes_on = true;
    rig.until_heard(3 * 48_000);
    rig.goes_on = false;
    feed.finish(|| b);
    rig.hold(decoded_whole(2));
    rig.until(over(2));
    assert_eq!(rig.overs(), [(1, 6 * SECOND, true), (2, 4 * SECOND, true)]);
    let sound = rig.sound();
    let alone = sound.iter().position(|sample| *sample != 0.25).unwrap();
    assert!((3 * 48_000..3 * 48_000 + 2_000).contains(&alone), "{alone}");
    let end = sound.iter().rposition(|sample| *sample != 0.0).unwrap();
    assert!(end.abs_diff(alone + 4 * 48_000) < 3, "{end}");
}

#[test]
fn what_is_too_loud_together_is_bent_and_not_cut() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (
        flat(dir.path(), "a.wav", 3, 0.95),
        flat(dir.path(), "b.wav", 3, 0.95),
    );
    let mut rig = Rig::new();
    rig.audio.load(with_tail(song(1, &a, Duration::ZERO)));
    rig.audio.prepare(Some(overlapping(2, &b, SECOND)));
    rig.hold(decoded_whole(2));
    rig.audio.play();
    rig.until(over(2));
    let sound = rig.sound();
    let middle = &sound[2 * 48_000 + 12_000..3 * 48_000 - 12_000];
    assert!(middle.iter().all(|sample| *sample > 0.95 && *sample < 1.0));
    assert!(
        sound[..48_000].iter().all(|sample| *sample == 0.95),
        "alone it is left as it is"
    );
}

#[test]
fn the_slow_fade_is_a_line_and_can_be_taken_back() {
    let dir = tempfile::tempdir().unwrap();
    let a = flat(dir.path(), "a.wav", 6, 0.5);
    let mut rig = Rig::new();
    rig.audio.dim(0.0, 2 * SECOND);
    rig.audio.load(song(1, &a, Duration::ZERO));
    rig.audio.play();
    rig.until_heard(48_000);
    let half = rig.sound()[47_999];
    assert!((half - 0.25).abs() < 0.001, "{half}");
    rig.audio.dim(1.0, Duration::ZERO);
    rig.until(over(1));
    assert_eq!(rig.sound()[3 * 48_000], 0.5);
}
