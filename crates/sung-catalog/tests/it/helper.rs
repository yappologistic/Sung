//! The program behind the answers: starting, dying, being withdrawn from, and ending.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use sung_catalog::{Catalog, Config, Error, IDLE, Want};
use sung_model::SearchFilter;
use sung_net::Client;
use sung_testkit::{alone, children, runs, stop};

use crate::{PATIENCE, begin, helpers, modules, open, wait};

#[test]
fn what_is_missing_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let config = Config {
        client: Client::new("test"),
        sound_site: None,
        python: "/no/such/python3".into(),
        directory: dir.path().to_owned(),
        modules: None,
        renewed: None,
        idle: IDLE,
        site: None,
    };
    let catalog = Catalog::new(config).unwrap();
    let error = wait(|done| catalog.home(done)).unwrap_err();
    assert_eq!(error, Error::Missing("python3".to_owned()));
    // Python is there, the library is not: only a stand-in for one of the two.
    let half = tempfile::tempdir().unwrap();
    fs::create_dir(half.path().join("requests")).unwrap();
    let text = "class Session:\n    def request(self): pass\n";
    fs::write(half.path().join("requests/__init__.py"), text).unwrap();
    let blocked = "raise ImportError('blocked', name='ytmusicapi')\n";
    fs::write(half.path().join("ytmusicapi.py"), blocked).unwrap();
    let catalog = open(dir.path(), half.path().to_owned());
    let error = wait(|done| catalog.home(done)).unwrap_err();
    assert_eq!(error, Error::Missing("ytmusicapi".to_owned()));
    // It is there, and does not fit the Python or the other libraries.
    for text in [
        "raise ImportError('You are using an unsupported version of Python.')\n",
        "from requests import Something\n",
    ] {
        fs::write(half.path().join("ytmusicapi.py"), text).unwrap();
        let catalog = open(dir.path(), half.path().to_owned());
        let error = wait(|done| catalog.home(done)).unwrap_err();
        assert_eq!(error, Error::Old("ytmusicapi".to_owned()));
    }
    // What `requests` says when it is sent through such a proxy without the library for it.
    let text = "def YTMusic(**_): raise ValueError('Missing dependencies for SOCKS support.')\n";
    fs::write(half.path().join("ytmusicapi.py"), text).unwrap();
    let catalog = open(dir.path(), half.path().to_owned());
    let error = wait(|done| catalog.home(done)).unwrap_err();
    assert_eq!(error, Error::Missing("PySocks".to_owned()));
}

#[test]
fn a_new_question_does_not_wait_for_a_withdrawn_one() {
    let dir = tempfile::tempdir().unwrap();
    let catalog = open(dir.path(), modules());
    wait(|done| catalog.home(done)).unwrap();
    let start = Instant::now();
    let slow: Vec<_> = (0..3)
        .map(|_| begin(|done| catalog.search("slow", SearchFilter::Songs, None, done)))
        .collect();
    wait(|done| catalog.search("miles", SearchFilter::Songs, None, done)).unwrap();
    assert!(start.elapsed() < Duration::from_secs(5));
    for (ticket, inbox) in slow {
        drop(ticket);
        // Withdrawn: the closure goes without having been called.
        assert!(inbox.recv_timeout(PATIENCE).is_err());
    }
    assert!(start.elapsed() < Duration::from_secs(5));
}

#[test]
fn the_sound_helper_can_be_ready_before_the_first_song() {
    let dir = tempfile::tempdir().unwrap();
    let catalog = open(dir.path(), modules());
    assert_eq!(helpers().len(), 0);
    let begin = Instant::now();
    catalog.expect_songs();
    catalog.expect_songs();
    while helpers().is_empty() {
        assert!(begin.elapsed() < PATIENCE, "never started");
        std::thread::yield_now();
    }
    wait(|done| catalog.resolve("song0000001", Want::default(), done)).unwrap();
    assert_eq!(helpers().len(), 1, "one program, started once");
}

#[test]
fn a_program_that_dies_is_started_again_and_asked_again_once() {
    let dir = tempfile::tempdir().unwrap();
    // A copy, because it leaves a mark there.
    let copy = dir.path().join("modules");
    for module in ["requests", "ytmusicapi"] {
        fs::create_dir_all(copy.join(module)).unwrap();
        let file = Path::new(module).join("__init__.py");
        fs::copy(modules().join(&file), copy.join(&file)).unwrap();
    }
    let catalog = open(&dir.path().join("cache"), copy);
    let found = wait(|done| catalog.search("die once", SearchFilter::Songs, None, done)).unwrap();
    assert_eq!(found.what.tracks.len(), 1);
    let error = wait(|done| catalog.search("die", SearchFilter::Songs, None, done)).unwrap_err();
    assert!(matches!(error, Error::Other(_)));
    wait(|done| catalog.search("miles", SearchFilter::Songs, None, done)).unwrap();
}

#[test]
fn what_a_library_prints_is_no_answer() {
    let dir = tempfile::tempdir().unwrap();
    let catalog = open(dir.path(), modules());
    wait(|done| catalog.search("print", SearchFilter::Songs, None, done)).unwrap();
}

/// The helper goes, and so does the program that it had started in turn.
#[test]
fn dropping_the_catalogue_leaves_nothing_running() {
    if !alone() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let catalog = open(dir.path(), modules());
    let (_ticket, _inbox) = begin(|done| catalog.resolve("script", Want::default(), done));
    let start = Instant::now();
    let sleeper = loop {
        assert!(start.elapsed() < PATIENCE);
        let started = |helper: u32| children(helper, None).unwrap_or_default();
        if let Some(sleeper) = helpers().into_iter().flat_map(started).next() {
            break sleeper;
        }
        std::thread::park_timeout(Duration::from_millis(20));
    };
    let start = Instant::now();
    drop(catalog);
    assert!(start.elapsed() < Duration::from_secs(1));
    assert_eq!(helpers(), Vec::<u32>::new());
    // The system ends it and does not wait until it has.
    while runs(sleeper) {
        assert!(start.elapsed() < Duration::from_secs(1), "it still runs");
        std::thread::park_timeout(Duration::from_millis(5));
    }
}

#[test]
fn an_idle_program_ends_and_the_next_question_starts_another() {
    if !alone() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let idle = Duration::from_millis(700);
    let catalog = Catalog::new(Config {
        client: Client::new("test"),
        sound_site: None,
        python: sung_process::python(),
        directory: dir.path().to_owned(),
        modules: Some(modules()),
        renewed: None,
        idle,
        site: None,
    })
    .unwrap();
    wait(|done| catalog.home(done)).unwrap();
    let answered = Instant::now();
    let first = helpers();
    assert_eq!(first.len(), 1);
    while !helpers().is_empty() {
        assert!(answered.elapsed() < PATIENCE);
        std::thread::park_timeout(Duration::from_millis(20));
    }
    let lived = answered.elapsed();
    assert!(lived >= idle && lived < idle * 2, "{lived:?}");
    wait(|done| catalog.home(done)).unwrap();
    let second = helpers();
    assert_eq!(second.len(), 1);
    assert_ne!(first, second);
    // Being asked keeps it, also past the time.
    for _ in 0..6 {
        std::thread::park_timeout(idle / 3);
        wait(|done| catalog.home(done)).unwrap();
    }
    assert_eq!(helpers(), second);
}

#[test]
fn a_program_that_hangs_does_not_hold_up_the_end() {
    if !alone() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let catalog = open(dir.path(), modules());
    wait(|done| catalog.home(done)).unwrap();
    wait(|done| catalog.resolve("song", Want::default(), done)).ok();
    let both = helpers();
    assert_eq!(both.len(), 2);
    // Stopped, they neither read nor end by themselves.
    for helper in both {
        stop(helper).unwrap();
    }
    let (_ticket, _inbox) = begin(|done| catalog.home(done));
    let start = Instant::now();
    drop(catalog);
    assert!(start.elapsed() < Duration::from_millis(500));
    assert_eq!(helpers(), Vec::<u32>::new());
}
