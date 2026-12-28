//! The real site. Run by hand: `cargo test -p sung-catalog -- --ignored --nocapture`.

use std::time::{Duration, Instant};

use sung_catalog::{Catalog, Config, IDLE, SITE};
use sung_model::{More, SearchFilter};
use sung_net::Client;

use crate::{PATIENCE, all, begin, wait};

const VISITORS: usize = 12;

/// Without a helper, so whatever is not understood fails.
fn real(directory: &std::path::Path) -> Catalog {
    Catalog::new(Config {
        client: Client::new("test"),
        sound_site: None,
        python: "/no/such/python3".into(),
        directory: directory.to_owned(),
        modules: None,
        renewed: None,
        idle: IDLE,
        site: Some(SITE.to_owned()),
    })
    .unwrap()
}

#[test]
#[ignore = "needs the network"]
fn the_site_is_still_understood() {
    // It tries other forms of its pages on some of its visitors, and each catalogue is a new one.
    std::thread::scope(|scope| {
        for _ in 0..VISITORS {
            scope.spawn(look_at_everything);
        }
    });
}

fn look_at_everything() {
    let dir = tempfile::tempdir().unwrap();
    let catalog = real(dir.path());
    let parts = all(|each| catalog.search("miles davis", SearchFilter::All, None, each));
    let found = &parts.last().unwrap().what;
    let artist = found.top.clone().unwrap().id.id;
    assert!(found.tracks.len() > 25 && found.albums.len() > 25);
    for list in [&found.artists, &found.playlists] {
        assert!(!list.is_empty());
    }
    let videos = wait(|done| catalog.search("miles davis", SearchFilter::Videos, None, done));
    assert!(videos.unwrap().what.tracks.len() > 10);
    let album = &found.albums[0].id.id;
    let album = wait(|done| catalog.album(album, done)).unwrap();
    assert!(!album.tracks.is_empty() && album.year.is_some());
    let artist = all(|each| catalog.artist(&artist, each));
    assert!(artist[1].what.popular.len() > 20 && artist[1].what.shelves.len() == 3);
    let mut lists = 0;
    for list in found.playlists.iter().take(4) {
        let mut part = wait(|done| catalog.playlist(&list.id.id, None, done)).unwrap();
        assert!(!part.what.tracks.is_empty());
        lists += 1;
        if part.next.is_some() {
            let next = part.next.as_deref();
            part = wait(|done| catalog.playlist(&list.id.id, next, done)).unwrap();
            assert!(!part.what.tracks.is_empty() && part.next.is_none());
        }
    }
    assert_eq!(lists, 4);
    assert!(wait(|done| catalog.home(done)).unwrap().len() >= 5);
    let song = &found.tracks[0].id.0;
    assert_eq!(wait(|done| catalog.song(song, done)).unwrap().id.0, *song);
    assert!(wait(|done| catalog.radio(song, done)).unwrap().len() >= 29);
    let words = wait(|done| catalog.lyrics("J7p4bzqLvCw", done)).unwrap();
    assert!(words.unwrap().iter().all(|line| line.start.is_some()));
}

/// How long a search takes for somebody who types a letter every 100 ms, from the last one on.
#[test]
#[ignore = "needs the network"]
fn how_long_a_search_takes() {
    let words = [
        "tears for fears",
        "gunna",
        "massive attack",
        "so what",
        "random access memories",
        "jazz for work",
        "nirvana smells",
        "abbey road",
    ];
    println!(
        "{:24} {:>6} {:>6} {:>6} {:>6}",
        "", "best", "songs", "whole", "all"
    );
    for words in words {
        // Each is somebody who has just opened the app.
        let dir = tempfile::tempdir().unwrap();
        let catalog = real(dir.path());
        let mut held = None;
        for end in 1..=words.len() {
            held = Some((
                Instant::now(),
                begin(|each| catalog.search(&words[..end], SearchFilter::All, None, each)),
            ));
            if end < words.len() {
                std::thread::park_timeout(Duration::from_millis(100));
            }
        }
        let (typed, (_ticket, inbox)) = held.unwrap();
        let mut times = [Duration::ZERO; 4];
        while let Ok(part) = inbox.recv_timeout(PATIENCE) {
            let part = part.unwrap();
            let is = [
                true,
                !part.what.tracks.is_empty(),
                part.what.more != More::Coming,
                part.is_last,
            ];
            for (time, is) in times.iter_mut().zip(is) {
                if is && time.is_zero() {
                    *time = typed.elapsed();
                }
            }
            if part.is_last {
                break;
            }
        }
        let [best, songs, whole, all] = times.map(|time| time.as_millis());
        println!("{words:24} {best:6} {songs:6} {whole:6} {all:6}");
    }
}
