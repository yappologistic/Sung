//! Integration tests for `sung-store`, all against real files in a temporary directory.

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "helpers here are only called by tests, where a failure should stop the test"
)]

mod counting;
mod damage;
#[cfg(unix)]
mod disk;
mod edits;
mod files;
mod following;
mod import;
mod killed;
mod large;
mod library;
mod queue;
mod sessions;
mod settings;
mod share;
mod smart;
mod soak;
mod table;
mod taste;
mod tidy;

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use sung_model::{AlbumRef, ArtistRef, Library, Source, Track, TrackId};
use sung_store::{Dirs, Event, Saved, Store, StoreError};

/// A store in `home`, and what it reports.
fn open(home: &Path) -> (Store, Saved, Receiver<Event>) {
    try_open(home).unwrap()
}

/// The same where it may not open.
fn try_open(home: &Path) -> Result<(Store, Saved, Receiver<Event>), StoreError> {
    let dirs = Dirs {
        config: home.join("config"),
        data: home.join("data"),
        old: Some(home.join("old")),
    };
    let (events, inbox) = channel();
    let (store, saved) = Store::open(&dirs, move |event| {
        let _ = events.send(event);
    })?;
    Ok((store, saved, inbox))
}

/// The next event that says something of its own.
fn next(inbox: &Receiver<Event>) -> Event {
    loop {
        match inbox.recv_timeout(Duration::from_secs(5)).unwrap() {
            Event::Counted => {}
            event => return event,
        }
    }
}

/// The next library, past other events.
fn next_library(inbox: &Receiver<Event>) -> Arc<Library> {
    loop {
        match next(inbox) {
            Event::Library(library, _) => return library,
            Event::Failed(why) => panic!("{why}"),
            _ => {}
        }
    }
}

fn song(id: &str, title: &str, artist: &str, album: Option<&str>) -> Arc<Track> {
    Arc::new(Track {
        id: TrackId(id.into()),
        source: Source::YouTube,
        remote: id.into(),
        title: title.into(),
        artists: vec![ArtistRef {
            name: artist.into(),
            id: None,
        }],
        album: album.map(|title| AlbumRef {
            title: title.into(),
            id: None,
        }),
        duration: Some(Duration::from_secs(200)),
        art: None,
        explicit: false,
    })
}

fn titles(tracks: &[Arc<Track>]) -> Vec<&str> {
    tracks.iter().map(|track| &*track.title).collect()
}
