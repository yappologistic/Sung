//! Songs at another speed.

use std::time::Duration;

use sung_audio::{Event, Pace, Song};

use crate::rig::{Rig, decoded_whole, frame_of, mark, over, ruler, song, sounding, wave};

const SECOND: Duration = Duration::from_secs(1);

fn paced(song: Song, speed: f32, keep_pitch: bool) -> Song {
    Song {
        pace: Pace { speed, keep_pitch },
        ..song
    }
}

/// How often a sound swings in a second.
fn pitch(sound: &[f32]) -> f32 {
    let rises = sound
        .windows(2)
        .filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0);
    rises.count() as f32 / (sound.len() as f32 / 48_000.0)
}

#[test]
fn a_song_is_shorter_when_it_is_faster_and_keeps_its_pitch_if_asked() {
    let dir = tempfile::tempdir().unwrap();
    let tone =
        (0..480_000).map(|n| (n as f32 / 48_000.0 * 440.0 * std::f32::consts::TAU).sin() / 4.0);
    let path = wave(dir.path(), "a.wav", tone);
    for (speed, keep, wanted) in [
        (1.25, true, 440.0),
        (1.25, false, 550.0),
        (0.5, true, 440.0),
        (0.5, false, 220.0),
        (2.0, true, 440.0),
    ] {
        let mut rig = Rig::new();
        rig.audio
            .load(paced(song(1, &path, Duration::ZERO), speed, keep));
        rig.audio.play();
        let Event::Sounding { rate, .. } = rig.until(sounding(1)) else {
            panic!()
        };
        assert_eq!(rate, speed);
        rig.until(over(1));
        // Without the silence of a busy machine that decodes slower than this listens.
        let heard = rig.sound().iter().filter(|sample| **sample != 0.0).count() as f32 / 48_000.0;
        assert!(
            (heard - 10.0 / speed).abs() < 0.1,
            "{speed} {keep}: {heard} s"
        );
        let sound: Vec<f32> = rig.sound().iter().copied().filter(|s| *s != 0.0).collect();
        let found = pitch(&sound[24_000..]);
        assert!((found - wanted).abs() < 5.0, "{speed} {keep}: {found} Hz");
        let Some(Event::Length(_, length)) =
            rig.events.iter().find(|event| decoded_whole(1)(event))
        else {
            panic!()
        };
        assert!(length.abs_diff(10 * SECOND) < SECOND / 10, "{length:?}");
        let (_, listened, finished) = rig.overs()[0];
        assert!(finished && listened.abs_diff((10 * SECOND).div_f32(speed)) < SECOND / 10);
    }
}

/// The speed changes under way, faster and back, and the song goes on where it was.
#[test]
fn another_speed_goes_on_from_the_same_place() {
    let dir = tempfile::tempdir().unwrap();
    let path = ruler(dir.path(), "a.wav", 2_880_000);
    let mut rig = Rig::new();
    rig.audio.load(song(1, &path, Duration::ZERO));
    rig.audio.play();
    rig.until_heard(48_000);
    let place =
        |rig: &Rig| Duration::from_secs_f64(frame_of(*rig.heard.last().unwrap()) as f64 / 48_000.0);
    rig.events.clear();
    // Without its pitch a ruler can still be read.
    for speed in [2.0, 0.5, 1.0_f32] {
        let pace = Pace {
            speed,
            keep_pitch: false,
        };
        rig.audio.pace(pace, place(&rig));
        let there = |event: &Event| matches!(event, Event::Sounding { rate, .. } if *rate == speed);
        // Not much faster than a person listens, because it is about what is ready by then.
        while !rig.events.iter().any(there) {
            rig.step();
            std::thread::park_timeout(Duration::from_millis(5));
        }
        rig.pull(SECOND / 2);
    }
    rig.until(over(1));
    // This listens faster than a busy machine decodes. Waiting is silent and no jump.
    let sound = rig.sound().iter().filter(|sample| **sample != 0.0);
    let marks: Vec<usize> = sound.map(|sample| frame_of(*sample)).collect();
    // Two places are faded into each other for 10 ms and are no marks there; between those, no
    // step is larger than a moment.
    let mut last = 0;
    let mut largest = 0;
    let mut faded = 0;
    for mark in marks {
        if mark.abs_diff(last) <= 4 {
            last = mark;
            faded = 0;
        } else {
            faded += 1;
            if faded > 600 {
                largest = largest.max(mark.abs_diff(last));
                last = mark;
                faded = 0;
            }
        }
    }
    assert!(largest < 4_800, "it jumped by {largest} frames");
    assert_eq!(
        rig.sound()
            .iter()
            .rposition(|sample| *sample == mark(2_879_999))
            .map(|_| ()),
        Some(()),
        "back at 1 the samples are exact"
    );
    let (_, _, finished) = rig.overs()[0];
    assert!(finished);
}

#[test]
fn a_prepared_song_joins_without_a_gap_at_any_speed() {
    let dir = tempfile::tempdir().unwrap();
    let flat = |name| wave(dir.path(), name, std::iter::repeat_n(0.5, 96_000));
    let (a, b) = (flat("a.wav"), flat("b.wav"));
    let mut rig = Rig::new();
    rig.audio
        .load(paced(song(1, &a, Duration::ZERO), 1.5, true));
    rig.audio
        .prepare(Some(paced(song(2, &b, Duration::ZERO), 1.5, true)));
    rig.audio.play();
    rig.until(over(2));
    let silent = rig.sound()[..100_000]
        .iter()
        .filter(|sample| **sample == 0.0);
    assert_eq!(silent.count(), 0);
}
