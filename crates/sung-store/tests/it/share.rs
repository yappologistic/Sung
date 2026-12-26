//! Taking the library to another computer.

use std::sync::Arc;

use sung_model::{CollectionKind, Edit, Rules, Settings};
use sung_store::{Brought, Event};

use crate::edits::group;
use crate::{next, open, song, titles};

fn brought(inbox: &std::sync::mpsc::Receiver<Event>) -> Brought {
    loop {
        match next(inbox) {
            Event::Brought(brought) => return brought,
            Event::Failed(why) => panic!("{why}"),
            _ => {}
        }
    }
}

#[test]
fn a_library_is_added_to_another_and_nothing_there_is_lost() {
    let (from, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let file = from.path().join("library.sung");
    let [a, b, c, d] = ["a", "b", "c", "d"].map(|id| song(id, id, "Ann", None));
    let list = |title: &str, tracks: &[&Arc<_>]| Edit::CreatePlaylist {
        title: title.into(),
        tracks: tracks.iter().map(|&song| Arc::clone(song)).collect(),
    };
    let rule = Edit::SaveSmart {
        id: None,
        title: "Rule".into(),
        rules: Rules {
            liked: true,
            ..Rules::default()
        },
    };
    let (store, _, inbox) = open(from.path());
    store.edit(Edit::LikeAll(vec![a.clone(), b.clone()], true));
    store.edit(list("Same", &[&a, &b]));
    store.edit(list("Mine", &[&c]));
    store.edit(rule);
    store.edit(Edit::Pin(group(CollectionKind::Album, "one"), true));
    let theirs = Settings {
        speed: 125,
        crossfade: 6,
        output: Some("a device there".into()),
        ..Settings::default()
    };
    store.export(file.clone(), Arc::new(theirs));
    while !matches!(next(&inbox), Event::Exported(_)) {}
    drop(store);

    let (store, _, inbox) = open(to.path());
    store.edit(Edit::LikeAll(vec![d.clone(), b.clone()], true));
    store.edit(list("Same", &[&a, &b]));
    // The same name with other songs is another playlist.
    store.edit(list("Mine", &[&d]));
    let here = Arc::new(Settings {
        speed: 75,
        ..Settings::default()
    });
    store.import(file.clone(), here.clone());
    let got = brought(&inbox);
    assert_eq!((got.liked, got.playlists), (1, 2));
    let wanted = Settings {
        crossfade: 6,
        ..(*here).clone()
    };
    assert_eq!(got.settings, wanted);
    store.import(file, Arc::new(got.settings));
    let again = brought(&inbox);
    assert_eq!((again.liked, again.playlists), (0, 0));
    assert_eq!(again.settings, wanted);
    drop(store);
    let library = open(to.path()).1.library;
    assert_eq!(titles(&library.liked), ["d", "b", "a"]);
    let lists: Vec<_> = library.playlists.iter().map(|list| &*list.title).collect();
    assert_eq!(lists, ["Mine", "Mine", "Rule", "Same"]);
    assert_eq!(library.pins.len(), 1);
}

#[test]
fn a_file_that_is_something_else_changes_nothing() {
    let home = tempfile::tempdir().unwrap();
    let (store, saved, inbox) = open(home.path());
    let file = home.path().join("file");
    let deep = "[".repeat(100_000);
    for text in [
        "",
        "{}",
        "[1, 2]",
        "{\"sung\": 2}",
        "{\"sung\": 1, \"liked\": [{\"id\": 5}]}",
        &deep,
        "\u{0}\u{1}\u{2}",
    ] {
        std::fs::write(&file, text).unwrap();
        store.import(file.clone(), Arc::default());
        assert!(matches!(next(&inbox), Event::Failed(_)), "{text:.30}");
    }
    store.import(home.path().join("missing"), Arc::default());
    assert!(matches!(next(&inbox), Event::Failed(_)));
    store.export(home.path().join("no/such/place"), Arc::default());
    assert!(matches!(next(&inbox), Event::Failed(_)));
    drop(store);
    assert_eq!(open(home.path()).1.library, saved.library);
}
