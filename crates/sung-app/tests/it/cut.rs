//! What the app itself says is never cut short: nobody can read the rest anywhere.

use std::collections::BTreeSet;

use sung_model::CollectionKind;

use crate::rig::{Rig, Screen};
use crate::scenes::SCENES;

/// The names of songs, people and lists, which may be as long as they like.
fn names(rig: &Rig) -> BTreeSet<String> {
    let now = rig.engine.now();
    let mut names = BTreeSet::from(["/home/someone".to_owned()]);
    for nth in 0..24 {
        let track = sung_testkit::track(nth);
        names.insert(track.artist_line());
        names.insert(track.title.to_string());
        names.extend(track.album.iter().map(|album| album.title.to_string()));
        // What a search finds need not be in the library.
        for kind in [CollectionKind::Playlist, CollectionKind::Album] {
            names.insert(sung_testkit::collection(kind, nth).title.to_string());
        }
    }
    let lists = now.library.playlists.iter();
    names.extend(lists.map(|list| list.title.to_string()));
    let sessions = now.library.sessions.iter();
    names.extend(sessions.map(|session| session.name.to_string()));
    names
}

#[test]
fn no_words_of_the_app_are_cut() {
    let mut faults = BTreeSet::new();
    for scene in SCENES {
        let mut rig = Rig::scene(scene, Screen::new(360.0, 640.0));
        let names = names(&rig);
        for el in rig.elements() {
            let words = el.text.filter(|_| el.text_cut).unwrap_or_default();
            if !words.is_empty() && !names.iter().any(|name| words.contains(name.as_str())) {
                faults.insert(format!("{}: {words}", scene.name));
            }
        }
    }
    assert!(faults.is_empty(), "{faults:#?}");
}
