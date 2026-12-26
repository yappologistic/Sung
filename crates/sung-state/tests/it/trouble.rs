//! Songs that do not work.

use std::sync::Arc;
use std::time::Duration;

use sung_model::{Command, Origin, Problem, Source, Status, Track};
use sung_state::{Engine, Parts};

use crate::rig::{Rig, current, texts, track};
use crate::server::song;

#[test]
fn an_address_that_ran_out_is_replaced_silently_once() {
    let mut rig = Rig::new();
    rig.play(&["expires-1"]);
    rig.until_playing("expires-1");
    assert_eq!(
        rig.statuses(),
        [Status::Idle, Status::Loading, Status::Playing]
    );
    assert_eq!(
        rig.downloads(),
        ["/old/expires-1.webm", "/good/expires-1.webm"]
    );
    assert!(rig.now().notices.is_empty());
    rig.play(&["never-1"]);
    let now = rig.until(|now| matches!(now.player.status, Status::Failed(_)));
    assert_eq!(now.player.status, Status::Failed(Problem::Unavailable));
    assert_eq!(rig.downloads().len(), 4);
}

#[test]
fn a_format_that_cannot_be_read_is_replaced_by_the_other() {
    let mut rig = Rig::new();
    rig.play(&["noise-1"]);
    rig.until_playing("noise-1");
    assert_eq!(rig.downloads(), ["/good/noise-1.webm", "/good/noise-1.m4a"]);
}

#[test]
fn a_kept_file_that_was_damaged_is_fetched_again() {
    let mut rig = Rig::new();
    rig.play(&["tone-1"]);
    rig.until_playing("tone-1");
    rig.until(|now| now.player.status == Status::Paused);
    let songs = rig.paths().cache.join("songs");
    for file in std::fs::read_dir(songs).unwrap() {
        std::fs::write(file.unwrap().path(), "nothing").unwrap();
    }
    rig.play(&["tone-1"]);
    rig.until_playing("tone-1");
    assert_eq!(rig.downloads().len(), 2);
}

#[test]
fn a_song_picked_by_hand_says_that_it_failed_and_stays() {
    let mut rig = Rig::new();
    rig.play(&["gone-1", "tone-1"]);
    let now = rig.until(|now| matches!(now.player.status, Status::Failed(_)));
    assert_eq!(now.player.status, Status::Failed(Problem::Unavailable));
    rig.pass(Duration::from_millis(300));
    assert_eq!(current(&rig.now()), "gone-1");
}

#[test]
fn a_song_that_is_only_reached_is_skipped_and_named() {
    let mut rig = Rig::new();
    rig.play(&["tone-1", "gone-1", "tone-2"]);
    rig.until_playing("tone-1");
    let now = rig.until_playing("tone-2");
    assert_eq!(texts(&now), ["Skipped “Gone-1”: it is not available"]);
}

#[test]
fn three_failures_in_a_row_end_the_attempt() {
    let mut rig = Rig::new();
    rig.play(&["tone-1", "gone-1", "gone-2", "gone-3", "tone-2"]);
    rig.until_playing("tone-1");
    let now =
        rig.until(|now| current(now) == "gone-3" && matches!(now.player.status, Status::Failed(_)));
    assert_eq!(now.notices.len(), 2);
    rig.pass(Duration::from_millis(300));
    assert_eq!(current(&rig.now()), "gone-3");
    // The person may go on by hand.
    rig.send(Command::Next);
    rig.until_playing("tone-2");
}

fn from(source: Source, remote: &str) -> Arc<Track> {
    Arc::new(Track {
        source,
        remote: remote.into(),
        ..(*track(remote)).clone()
    })
}

#[test]
fn a_file_on_this_computer_plays_and_a_server_is_explained() {
    let mut rig = Rig::new();
    let path = rig.home.join("mine.webm");
    std::fs::write(&path, song(3)).unwrap();
    let path = path.to_str().unwrap();
    let play = |track| Command::Play {
        tracks: vec![track],
        start: 0,
        origin: Origin::Manual,
    };
    rig.send(play(from(Source::Local, path)));
    rig.until_playing(path);
    assert_eq!(rig.downloads().len(), 0);
    rig.send(play(from(Source::Local, "/no/such/file.flac")));
    rig.until(|now| matches!(now.player.status, Status::Failed(_)));
    // Our own cache may not be cleared for a file that is not ours, and the file stays.
    assert!(std::fs::metadata(path).is_ok());
    rig.send(play(from(Source::Jellyfin, "jf_1")));
    rig.until(|now| match &now.player.status {
        Status::Failed(Problem::Other(text)) => text.contains("music server"),
        _ => false,
    });
}

#[test]
fn without_python_the_program_is_named() {
    let mut rig = Rig::new();
    rig.close();
    let parts = Parts {
        python: "/no/such/python3".into(),
        ..rig.parts()
    };
    let engine = Engine::start_with(rig.paths(), parts, |_| {}).unwrap();
    engine.send(Command::Play {
        tracks: vec![track("tone-1"), track("tone-2")],
        start: 0,
        origin: Origin::Collection,
    });
    let begin = std::time::Instant::now();
    while !matches!(engine.snapshot().player.status, Status::Failed(_)) {
        assert!(begin.elapsed() < crate::rig::PATIENCE);
        std::thread::sleep(Duration::from_millis(5));
    }
    let failed = Status::Failed(Problem::Missing("python3".into()));
    assert_eq!(engine.snapshot().player.status, failed);
}
