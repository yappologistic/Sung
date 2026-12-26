//! Data that is late, short or no sound at all, and decoders that die.

use std::fs;
use std::process::Command;
use std::time::Duration;

use sung_audio::{Error, Event, Feed, Input, Song};

use crate::rig::{Rig, decoded, frame_of, mark, noise, over, ruler, song, sounding};

const SECOND: Duration = Duration::from_secs(1);

fn feed_song(key: u64, feed: &Feed, start: Duration) -> Song {
    Song {
        start,
        ..Song::new(key, Input::Feed(feed.clone()))
    }
}

/// The processes this test started, by name.
pub(crate) fn children(name: &str) -> Vec<String> {
    let me = std::process::id().to_string();
    let output = Command::new("pgrep")
        .args(["-P", &me, "-x", name])
        .output()
        .unwrap();
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect()
}

#[test]
fn a_song_begins_before_it_is_whole_waits_for_the_rest_and_loses_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let song = noise(dir.path(), 3);
    let expected = decoded(&song);
    let whole = fs::read(song).unwrap();
    let half = whole.len() / 2;
    let path = dir.path().join("part");
    fs::write(&path, &whole[..half]).unwrap();
    let feed = Feed::new(path.clone());
    let mut rig = Rig::new();
    rig.goes_on = true;
    rig.audio.load(feed_song(1, &feed, Duration::ZERO));
    rig.audio.play();
    rig.pull(SECOND / 5);
    assert_eq!(rig.sound(), Vec::<f32>::new());
    feed.grow(half as u64);
    rig.until(sounding(1));
    // At the end of what there is, or before that if the decoder is slow.
    let Event::Waiting { at, .. } = rig.until(|event| matches!(event, Event::Waiting { .. }))
    else {
        panic!()
    };
    assert!(at < 2 * SECOND, "{at:?}");
    rig.pull(SECOND);
    let done = dir.path().join("whole");
    fs::write(&path, &whole).unwrap();
    feed.finish(|| {
        fs::rename(&path, &done).unwrap();
        done
    });
    rig.goes_on = false;
    rig.until(over(1));
    // Each time it goes on where it waited.
    let places = |event: &Event| match event {
        Event::Waiting { at, .. } => Some((true, *at)),
        Event::Sounding { at, .. } => Some((false, *at)),
        _ => None,
    };
    let places: Vec<_> = rig.events.iter().filter_map(places).collect();
    assert_eq!(places[0], (false, Duration::ZERO));
    assert!(places.len() >= 3 && places.len() % 2 == 1, "{places:?}");
    for two in places[1..].chunks(2) {
        assert_eq!((two[0].0, two[1].0), (true, false), "{places:?}");
        assert_eq!(two[0].1, two[1].1, "{places:?}");
    }
    // Silence was put in while it waited; nothing else is different.
    let loud = |sound: &[f32]| -> Vec<f32> {
        sound
            .iter()
            .copied()
            .filter(|sample| *sample != 0.0)
            .collect()
    };
    assert_eq!(loud(&rig.heard), loud(&expected));
}

#[test]
fn a_next_song_that_is_late_is_waited_for_and_says_so_once() {
    let dir = tempfile::tempdir().unwrap();
    let first = ruler(dir.path(), "a.wav", 24_000);
    let path = ruler(dir.path(), "b.wav", 48_000);
    let feed = Feed::new(path.clone());
    let mut rig = Rig::new();
    rig.audio.load(song(1, &first, Duration::ZERO));
    rig.audio.prepare(Some(feed_song(2, &feed, Duration::ZERO)));
    rig.audio.play();
    rig.goes_on = true;
    let waiting = |event: &Event| matches!(event, Event::Waiting { key: 2, .. });
    let Event::Waiting { at, .. } = rig.until(waiting) else {
        panic!()
    };
    assert_eq!(at, Duration::ZERO);
    rig.pull(SECOND);
    feed.finish(|| path);
    rig.goes_on = false;
    rig.until(over(2));
    assert_eq!(rig.events.iter().filter(|event| waiting(event)).count(), 1);
    assert_eq!(rig.overs()[1], (2, SECOND, true));
}

#[test]
fn a_start_in_the_middle_waits_until_the_file_is_whole() {
    let dir = tempfile::tempdir().unwrap();
    let path = ruler(dir.path(), "a.wav", 144_000);
    let feed = Feed::new(path.clone());
    let mut rig = Rig::new();
    rig.goes_on = true;
    rig.audio.load(feed_song(1, &feed, 2 * SECOND));
    rig.audio.play();
    feed.grow(500_000);
    rig.pull(SECOND / 5);
    assert_eq!(rig.sound(), Vec::<f32>::new());
    feed.finish(|| path);
    rig.goes_on = false;
    rig.until_heard(1_000);
    assert_eq!(frame_of(rig.sound()[700]), 96_700);
}

#[test]
fn a_download_that_stops_is_said_where_it_stops() {
    let dir = tempfile::tempdir().unwrap();
    let whole = fs::read(noise(dir.path(), 3)).unwrap();
    let path = dir.path().join("part");
    fs::write(&path, &whole[..whole.len() / 2]).unwrap();
    let feed = Feed::new(path);
    feed.grow(whole.len() as u64 / 2);
    let mut rig = Rig::new();
    rig.audio.load(feed_song(1, &feed, Duration::ZERO));
    rig.audio.play();
    rig.until_heard(24_000);
    feed.fail();
    let Event::Broken { at, error, .. } = rig.until(|event| matches!(event, Event::Broken { .. }))
    else {
        panic!()
    };
    assert_eq!(error, Error::Cut);
    assert!(at > SECOND && at < 2 * SECOND);
    rig.until(over(1));
    assert_eq!(rig.overs().len(), 1);
    assert!(!rig.overs()[0].2);
}

#[test]
fn a_decoder_that_is_killed_breaks_the_song_after_what_it_made() {
    // In one process with the other tests it would find their decoders too.
    if !alone("faults::a_decoder_that_is_killed_breaks_the_song_after_what_it_made") {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = ruler(dir.path(), "a.wav", 60 * 48_000);
    let mut rig = Rig::new();
    rig.audio.load(song(1, &path, Duration::ZERO));
    rig.audio.play();
    rig.until_heard(96_000);
    for child in children("ffmpeg") {
        Command::new("kill")
            .args(["-KILL", &child])
            .status()
            .unwrap();
    }
    let Event::Broken { at, error, .. } = rig.until(|event| matches!(event, Event::Broken { .. }))
    else {
        panic!()
    };
    assert!(matches!(error, Error::Decode(_)), "{error:?}");
    assert!(at > SECOND && at < 50 * SECOND, "{at:?}");
    // All of what was decoded was heard.
    let last = rig.sound().iter().rfind(|sample| **sample != 0.0).unwrap();
    assert_eq!(
        frame_of(*last) + 1,
        (at.as_secs_f64() * 48_000.0).round() as usize
    );
    rig.until(over(1));
    assert!(!rig.overs()[0].2);
}

/// Runs the test in a process of its own. Returns whether this is that process.
#[expect(
    clippy::disallowed_methods,
    reason = "how the child is told that it is the child"
)]
pub(crate) fn alone(name: &str) -> bool {
    if std::env::var_os("MALLOC_ARENA_MAX").is_some_and(|most| most == "1") {
        return true;
    }
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        // glibc gives a thread that finds the heap busy one of its own and keeps it, so memory
        // measured on a busy machine would grow without a leak. Here there is one.
        .env("MALLOC_ARENA_MAX", "1")
        // Without this it raises the size from which on memory is given back at once, and the
        // rings of songs, 3 MB each, stay with the process, as many as there ever were.
        .env("MALLOC_MMAP_THRESHOLD_", "131072")
        .status()
        .unwrap();
    assert!(status.success());
    false
}

#[test]
fn what_is_no_sound_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("page.html");
    fs::write(&path, "<html>sign in first</html>".repeat(100)).unwrap();
    let mut rig = Rig::new();
    for (key, path) in [(1, path), (2, dir.path().join("not there"))] {
        rig.audio.load(song(key, &path, Duration::ZERO));
        rig.audio.play();
        let event = rig.until(|event| matches!(event, Event::Broken { .. }));
        assert!(
            matches!(&event, Event::Broken { error: Error::Decode(why), .. } if !why.is_empty()),
            "{event:?}"
        );
    }
    rig.pull(SECOND / 10);
    assert_eq!(rig.overs().len(), 2);
}

#[test]
fn a_prepared_song_that_is_no_sound_does_not_disturb_the_current_one() {
    let dir = tempfile::tempdir().unwrap();
    let good = ruler(dir.path(), "a.wav", 96_000);
    let bad = dir.path().join("bad");
    fs::write(&bad, "nothing").unwrap();
    let mut rig = Rig::new();
    rig.audio.load(song(1, &good, Duration::ZERO));
    rig.audio.prepare(Some(song(2, &bad, Duration::ZERO)));
    rig.audio.play();
    rig.until(|event| matches!(event, Event::Broken { key: 2, .. }));
    rig.until(over(1));
    assert_eq!(
        rig.sound()[..96_000],
        (0..96_000).map(mark).collect::<Vec<_>>()
    );
    assert_eq!(rig.overs(), [(1, 2 * SECOND, true)]);
}
