//! Pause, seek, volume, and what is reported about them.

use std::collections::HashSet;
use std::time::Duration;

use sung_audio::{Device, Event, Route, Song, Tape};

use crate::rig::{Rig, decoded_whole, frame_of, mark, over, ruler, song, sounding};

const SECOND: Duration = Duration::from_secs(1);

#[test]
fn a_pause_misses_nothing_and_rests_the_device() {
    let dir = tempfile::tempdir().unwrap();
    let path = ruler(dir.path(), "a.wav", 144_000);
    let mut rig = Rig::new();
    rig.audio.load(song(1, &path, Duration::ZERO));
    rig.pull(SECOND / 5);
    assert!(
        !rig.tape.is_playing(),
        "nothing is opened before something plays"
    );
    rig.audio.play();
    rig.until_heard(48_000);
    rig.audio.pause();
    let Event::Paused { at, .. } = rig.until(|event| matches!(event, Event::Paused { .. })) else {
        panic!()
    };
    // 10 ms of fade, then silence.
    let stopped = rig.heard.iter().rposition(|sample| *sample != 0.0).unwrap();
    let full = rig
        .heard
        .iter()
        .rposition(|sample| *sample == mark(frame_of(*sample)))
        .unwrap();
    assert!(stopped - full <= 480);
    while rig.tape.is_playing() {
        rig.step();
    }
    rig.audio.play();
    let Event::Sounding { at: again, .. } = rig.until(sounding(1)) else {
        panic!()
    };
    assert_eq!(at, again);
    rig.until(over(1));
    // Every frame was heard once: counting full volume frames finds all but the two fades.
    let heard: HashSet<u32> = rig.heard.iter().map(|sample| sample.to_bits()).collect();
    let exact = |frame: usize| heard.contains(&mark(frame).to_bits());
    let at = (at.as_secs_f64() * 48_000.0).round() as usize;
    assert!((0..at - 480).step_by(97).all(exact));
    assert!((at + 480..144_000).step_by(97).all(exact));
    assert_eq!(rig.overs(), [(1, 3 * SECOND, true)]);
}

/// What fades out under the next song does not count as heard.
#[test]
fn a_song_that_is_left_counts_as_heard_up_to_there() {
    let dir = tempfile::tempdir().unwrap();
    let path = ruler(dir.path(), "a.wav", 5 * 48_000);
    let mut rig = Rig::new();
    rig.audio.load(song(1, &path, Duration::ZERO));
    rig.audio.play();
    rig.until_heard(48_000);
    rig.audio.load(song(2, &path, Duration::ZERO));
    rig.until(over(1));
    rig.pull(SECOND / 5);
    let whole = |(frame, sample): (usize, &f32)| *sample == mark(frame);
    let whole = rig.sound().iter().enumerate().take_while(|it| whole(*it));
    let frames = whole.count();
    assert!((48_000..5 * 48_000 - 480).contains(&frames), "{frames}");
    let (_, listened, _) = rig.overs()[0];
    assert_eq!((listened.as_secs_f64() * 48_000.0).round() as usize, frames);
}

/// Of many places only the last is gone to, but not after what was asked for later.
#[test]
fn a_place_is_for_the_song_it_was_asked_of() {
    let dir = tempfile::tempdir().unwrap();
    let path = ruler(dir.path(), "a.wav", 5 * 48_000);
    // Whether both are read in one go is up to the system, so it is tried more than once.
    for _ in 0..20 {
        let mut rig = Rig::new();
        rig.audio.load(song(1, &path, Duration::ZERO));
        rig.audio.play();
        rig.until(sounding(1));
        rig.audio.seek(2 * SECOND);
        rig.audio.seek(3 * SECOND);
        rig.audio.load(song(2, &path, Duration::ZERO));
        let Event::Sounding { at, .. } = rig.until(sounding(2)) else {
            panic!()
        };
        assert_eq!(at, Duration::ZERO);
    }
}

/// The song may end before the other place is decoded, and still it is this song that goes on.
#[test]
fn a_way_back_in_the_last_moment_counts() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (
        ruler(dir.path(), "a.wav", 48_000),
        ruler(dir.path(), "b.wav", 24_000),
    );
    for overlap in [Duration::ZERO, SECOND / 4] {
        let mut rig = Rig::new();
        rig.audio.load(Song {
            tail: overlap,
            ..song(1, &a, Duration::ZERO)
        });
        rig.audio.prepare(Some(Song {
            overlap,
            ..song(2, &b, Duration::ZERO)
        }));
        rig.audio.play();
        rig.hold(decoded_whole(2));
        rig.until_heard(34_000);
        rig.audio.seek(SECOND / 10);
        // The rest of it passes at once.
        rig.goes_on = true;
        rig.pull(SECOND);
        rig.goes_on = false;
        let from = |event: &Event| {
            let at = SECOND / 10;
            matches!(event, Event::Sounding { key: 1, at: this, .. } if *this == at)
        };
        rig.until(from);
        rig.until(over(2));
        let overs = rig.overs();
        assert_eq!(
            (overs[0].0, overs[1].0, overs.len()),
            (1, 2, 2),
            "{overs:?}"
        );
        assert!(overs[0].1 > SECOND * 8 / 5, "{overs:?}");
    }
}

#[test]
fn a_seek_lands_on_the_frame() {
    let dir = tempfile::tempdir().unwrap();
    let path = ruler(dir.path(), "a.wav", 480_000);
    let mut rig = Rig::new();
    rig.audio.load(song(1, &path, Duration::ZERO));
    rig.audio.play();
    rig.until_heard(24_000);
    rig.audio.seek(Duration::from_millis(7_250));
    let Event::Sounding { at, .. } = rig.until(sounding(1)) else {
        panic!()
    };
    assert_eq!(at, Duration::from_millis(7_250));
    rig.until(over(1));
    let sound = rig.sound();
    // The sound before went on until the new place was there, and then every frame from there.
    let last = sound
        .iter()
        .rposition(|sample| *sample == mark(479_999))
        .unwrap();
    let wanted = 7_250 * 48;
    assert!((wanted + 480..480_000).all(|frame| sound[last + 1 + frame - 480_000] == mark(frame)));
    let gap = sound[..last].iter().filter(|sample| **sample == 0.0);
    assert_eq!(gap.count(), 0);
    // Heard: what came before, and 2.75 s after. Not ten seconds.
    let (_, listened, finished) = rig.overs()[0];
    assert!(finished && listened > Duration::from_millis(3_200));
    assert!(listened < 8 * SECOND, "{listened:?}");
}

#[test]
fn many_seeks_end_at_the_last() {
    let dir = tempfile::tempdir().unwrap();
    let path = ruler(dir.path(), "a.wav", 480_000);
    let mut rig = Rig::new();
    rig.audio.load(song(1, &path, Duration::ZERO));
    rig.audio.play();
    rig.until(sounding(1));
    for tenth in 1..90 {
        rig.audio.seek(SECOND * tenth / 10);
        if tenth % 7 == 0 {
            rig.step();
        }
    }
    let last = SECOND * 89 / 10;
    rig.until(|event| matches!(event, Event::Sounding { at, .. } if *at == last));
    rig.until(over(1));
    assert_eq!(rig.overs().len(), 1);
}

#[test]
fn a_seek_while_paused_is_silent_and_a_seek_past_the_end_ends_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = ruler(dir.path(), "a.wav", 96_000);
    let mut rig = Rig::new();
    rig.audio.load(song(1, &path, Duration::ZERO));
    rig.audio.seek(SECOND);
    rig.pull(SECOND / 2);
    assert_eq!(rig.heard, Vec::<f32>::new());
    rig.audio.play();
    let Event::Sounding { at, .. } = rig.until(sounding(1)) else {
        panic!()
    };
    assert_eq!(at, SECOND);
    rig.audio.seek(5 * SECOND);
    rig.until(over(1));
    assert!(rig.overs()[0].2);
}

#[test]
fn the_length_is_told() {
    let dir = tempfile::tempdir().unwrap();
    let path = ruler(dir.path(), "a.wav", 60_000);
    let mut rig = Rig::new();
    rig.audio.load(song(5, &path, SECOND / 2));
    let event = rig.until(|event| matches!(event, Event::Length(..)));
    assert_eq!(event, Event::Length(5, Duration::from_millis(1_250)));
}

#[test]
fn volume_is_as_heard_and_changes_without_a_step() {
    let dir = tempfile::tempdir().unwrap();
    let path = ruler(dir.path(), "a.wav", 144_000);
    let mut rig = Rig::new();
    rig.audio.volume(0.5);
    rig.audio.load(song(1, &path, Duration::ZERO));
    rig.audio.play();
    rig.until_heard(48_000);
    rig.audio.volume(0.0);
    rig.until(over(1));
    let sound = rig.sound();
    // Half as loud is an eighth of the amplitude.
    let ratio = sound[40_000] / mark(40_000);
    assert!((ratio - 0.125).abs() < 0.001, "{ratio}");
    let silent = sound.iter().rposition(|sample| *sample != 0.0).unwrap();
    let steps = sound[silent - 470..silent].windows(2);
    let largest = steps
        .map(|pair| (pair[0] - pair[1]).abs())
        .fold(0.0, f32::max);
    assert!(largest < sound[silent - 480] / 100.0);
}

#[test]
fn stopping_ends_the_song() {
    let dir = tempfile::tempdir().unwrap();
    let path = ruler(dir.path(), "a.wav", 480_000);
    let mut rig = Rig::new();
    rig.audio.load(song(1, &path, Duration::ZERO));
    rig.audio.prepare(Some(song(2, &path, Duration::ZERO)));
    rig.audio.play();
    rig.until_heard(4_800);
    rig.audio.stop();
    rig.until(over(1));
    while rig.tape.is_playing() {
        rig.step();
    }
    assert_eq!(
        rig.overs().len(),
        1,
        "a song that was only prepared is never over"
    );
}

#[test]
fn a_lost_device_is_replaced_where_the_song_was() {
    let dir = tempfile::tempdir().unwrap();
    let path = ruler(dir.path(), "a.wav", 240_000);
    let headset = Device {
        id: "headset".into(),
        name: "Headset".into(),
    };
    let mut rig = Rig::new();
    rig.tape.set_devices(vec![headset.clone()]);
    rig.audio.device(Some(headset.id));
    rig.audio.load(song(1, &path, Duration::ZERO));
    rig.audio.play();
    rig.until_heard(48_000);
    rig.tape.set_devices(Vec::new());
    rig.tape.unplug();
    // The list from before may still be on its way.
    rig.until(|event| *event == Event::Devices(Vec::new()));
    rig.until(over(1));
    assert!(rig.heard.contains(&mark(200_000)));
    assert_eq!(rig.overs(), [(1, 5 * SECOND, true)]);
}

#[test]
fn a_device_that_comes_back_gets_the_sound_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = ruler(dir.path(), "a.wav", 960_000);
    let device = |id: &str| Device {
        id: id.into(),
        name: id.into(),
    };
    let listed = |event: &Event| matches!(event, Event::Devices(_));
    let mut rig = Rig::new();
    // Nobody asks for the list here.
    rig.tape.set_devices(vec![device("desk")]);
    assert_eq!(rig.until(listed), Event::Devices(vec![device("desk")]));
    // The headset that was chosen the last time is switched off.
    rig.audio.device(Some("headset".into()));
    rig.audio.load(song(1, &path, Duration::ZERO));
    rig.audio.play();
    rig.until_heard(4_800);
    assert_eq!(rig.tape.device(), None);
    let both = vec![device("desk"), device("headset")];
    rig.tape.set_devices(both.clone());
    assert_eq!(rig.until(listed), Event::Devices(both));
    let heard = rig.sound().len();
    rig.until_heard(heard + 48_000);
    assert_eq!(rig.tape.device().as_deref(), Some("headset"));
    // Another one that comes is no reason to move.
    let opened = rig.tape.device();
    rig.tape.set_devices(vec![device("headset"), device("tv")]);
    rig.until(listed);
    assert_eq!(rig.tape.device(), opened);
    assert!(rig.tape.is_playing());
}

#[test]
fn loading_the_song_that_has_joined_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (
        ruler(dir.path(), "a.wav", 48_000),
        ruler(dir.path(), "b.wav", 48_000),
    );
    let mut rig = Rig::new();
    rig.audio.load(song(1, &a, Duration::ZERO));
    rig.audio.prepare(Some(song(2, &b, Duration::ZERO)));
    rig.audio.play();
    rig.hold(decoded_whole(2));
    rig.until(sounding(2));
    rig.audio.load(song(2, &b, Duration::ZERO));
    rig.until(over(2));
    assert_eq!(rig.overs(), [(1, SECOND, true), (2, SECOND, true)]);
}

#[test]
fn a_song_that_is_interrupted_by_quitting_is_over() {
    let dir = tempfile::tempdir().unwrap();
    let path = ruler(dir.path(), "a.wav", 96_000);
    let mut rig = Rig::new();
    rig.audio.load(song(1, &path, Duration::ZERO));
    rig.audio.play();
    rig.until_heard(24_000);
    let Rig {
        audio,
        events,
        inbox,
        ..
    } = rig;
    drop(audio);
    let over = |event: &Event| matches!(event, Event::Over { key: 1, listened, finished: false } if *listened >= SECOND / 2);
    assert!(!events.iter().any(over) && inbox.try_iter().any(|event| over(&event)));
}

/// The outputs and the one in use are told at the start, not only when they change.
#[test]
fn what_is_there_before_is_told_first() {
    let tape = Tape::default();
    let desk = Device {
        id: "desk".into(),
        name: "Desk".into(),
    };
    let route = Route {
        system: Some("desk".into()),
        ears: vec!["desk".into()],
    };
    tape.set_devices(vec![desk.clone()]);
    tape.set_route(route.clone());
    let mut rig = Rig::through(tape.clone(), tape);
    let told = Event::Route(route);
    rig.until(|event| *event == told);
    rig.until(|event| *event == Event::Devices(vec![desk.clone()]));
}
