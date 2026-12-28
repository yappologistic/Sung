//! Nothing is left behind, however long the music plays.

use std::time::Duration;

use sung_audio::{Pace, Song};
use sung_testkit::{Usage, alone};

use crate::rig::{Rig, over, ruler, song, sounding};

/// Threads, open files and decoders of this process.
fn held() -> (usize, usize, usize) {
    let Usage {
        threads,
        files,
        children,
        ..
    } = Usage::now();
    (threads, files, children)
}

/// What is held once it is the same for a tenth of a second: a thread that was joined is still
/// listed for a moment.
fn settled() -> (usize, usize, usize) {
    let (mut last, mut same) = (held(), 0);
    while same < 10 {
        std::thread::park_timeout(Duration::from_millis(10));
        let now = held();
        same = if now == last { same + 1 } else { 0 };
        last = now;
    }
    last
}

/// Songs played to the end, skipped, sought in and stopped.
#[test]
fn soak_songs() {
    if !alone() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = ruler(dir.path(), "a.wav", 14_400);
    let mut key = 0;
    compare(|rig| {
        for _ in 0..25 {
            key += 4;
            rig.audio.load(song(key, &path, Duration::ZERO));
            rig.audio
                .prepare(Some(song(key + 1, &path, Duration::ZERO)));
            rig.audio.play();
            rig.until(sounding(key + 1));
            rig.audio
                .prepare(Some(song(key + 2, &path, Duration::ZERO)));
            rig.audio.seek(Duration::from_millis(100));
            rig.step();
            rig.audio.load(song(key + 3, &path, Duration::ZERO));
            rig.until(over(key + 1));
            rig.audio.stop();
            rig.until(over(key + 3));
            rig.clear();
        }
    });
}

/// Songs that overlap, at speeds that change while they do.
#[test]
fn soak_speeds_and_overlaps() {
    if !alone() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = ruler(dir.path(), "a.wav", 28_800);
    let overlap = Duration::from_millis(200);
    let speeds = [0.5, 0.9, 1.0, 1.5, 2.0];
    let mut key = 0;
    compare(|rig| {
        for turn in 0..25 {
            key += 3;
            let pace = |turn: usize| Pace {
                speed: speeds[turn % speeds.len()],
                keep_pitch: turn.is_multiple_of(2),
            };
            let like = |key| Song {
                pace: pace(turn),
                overlap,
                tail: overlap,
                ..song(key, &path, Duration::ZERO)
            };
            rig.audio.load(like(key));
            rig.audio.prepare(Some(like(key + 1)));
            rig.audio.play();
            // Both of them sound now.
            rig.until(sounding(key + 1));
            rig.audio.pace(pace(turn + 1), Duration::from_millis(50));
            rig.step();
            if turn % 2 == 0 {
                rig.audio.prepare(Some(like(key + 2)));
                rig.until(over(key + 1));
            }
            rig.audio.stop();
            rig.until(over(key + if turn % 2 == 0 { 2 } else { 1 }));
            rig.clear();
        }
    });
}

/// Does the same again and again and compares what is held.
fn compare(mut turns: impl FnMut(&mut Rig)) {
    let mut rig = Rig::new();
    let mut round = |rig: &mut Rig| {
        turns(rig);
        // A moment for the last decoder to be let go.
        for _ in 0..20 {
            rig.step();
        }
    };
    round(&mut rig);
    round(&mut rig);
    let before = (settled(), Usage::now().memory);
    for _ in 0..4 {
        round(&mut rig);
    }
    let after = (settled(), Usage::now().memory);
    assert!(is_no_more(after.0, before.0), "{before:?} {after:?}");
    // Two rings of 3 MB may be freed or not yet returned to the system at either moment.
    assert!(after.1 <= before.1 + 8192, "{before:?} {after:?}");
    drop(rig);
    let (threads, _, decoders) = settled();
    assert!(threads < before.0.0, "{threads} threads, {before:?}");
    assert_eq!(decoders, 0);
}

/// Threads of the system may have ended meanwhile: Windows begins a program with some of its own.
fn is_no_more(now: (usize, usize, usize), before: (usize, usize, usize)) -> bool {
    now.0 <= before.0 && now.1 <= before.1 && now.2 <= before.2
}
