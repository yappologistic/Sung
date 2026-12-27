//! What is left out of what plays by itself, and stars.

use std::sync::Arc;

use rusqlite::{Connection, params};
use sung_model::{ArtistRef, Edit, Library, PageBody, Track, Unwanted};
use sung_store::Event;

use crate::{next, next_library, open, song, titles};

fn artist(name: &str) -> Unwanted {
    Unwanted::Artist(ArtistRef {
        name: name.into(),
        id: None,
    })
}

fn left_out(library: &Library) -> Vec<String> {
    let list = library.unwanted.list().iter();
    list.map(|one| one.name().to_string()).collect()
}

#[test]
fn no_mix_has_what_is_not_wanted_and_the_library_keeps_it() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    let songs: Vec<Arc<Track>> = [("a", "Ann"), ("b", "Björk"), ("c", "Ann"), ("d", "Bjork ")]
        .map(|(id, by)| song(id, id, by, None))
        .into();
    store.edit(Edit::LikeAll(songs.clone(), true));
    let library = next_library(&inbox);
    let mix = |library: &Library| {
        library.mixes.first().map(|mix| {
            let Some(PageBody::Playlist(page)) = store.collection(&mix.id).unwrap() else {
                panic!("no mix");
            };
            // The tile and the page agree.
            assert_eq!(page.summary, *mix);
            titles(&page.tracks).concat()
        })
    };
    assert_eq!(mix(&library).unwrap(), "abcd");
    store.edit(Edit::Avoid(Unwanted::Song(songs[0].clone()), true));
    assert_eq!(mix(&next_library(&inbox)).unwrap(), "bcd");
    // An artist is one however the name is written.
    store.edit(Edit::Avoid(artist("BJORK"), true));
    let library = next_library(&inbox);
    assert_eq!(mix(&library).unwrap(), "c");
    assert_eq!(left_out(&library), ["BJORK", "a"]);
    assert_eq!(library.liked.len(), 4);
    let out = |library: &Library, n: usize| library.unwanted.leaves_out(&songs[n]);
    assert_eq!(
        [0, 1, 2, 3].map(|n| out(&library, n)),
        [true, true, false, true]
    );
    // Twice is once, and one without a name is nobody.
    store.edit(Edit::Avoid(artist("Björk"), true));
    store.edit(Edit::Avoid(artist("  "), true));
    store.edit(Edit::Avoid(Unwanted::Song(songs[2].clone()), true));
    let library = next_library(&inbox);
    assert_eq!(left_out(&library), ["c", "BJORK", "a"]);
    assert_eq!(library.mixes.len(), 0);
    drop(store);

    let (store, saved, inbox) = open(home.path());
    assert_eq!(left_out(&saved.library), ["c", "BJORK", "a"]);
    store.edit(Edit::Avoid(artist("björk"), false));
    let library = next_library(&inbox);
    assert_eq!(left_out(&library), ["c", "a"]);
    assert!(!library.unwanted.leaves_out(&songs[1]));
}

#[test]
fn there_is_an_end_to_what_is_left_out() {
    let home = tempfile::tempdir().unwrap();
    drop(open(home.path()));
    let mut connection = Connection::open(home.path().join("data/library.db")).unwrap();
    let change = connection.transaction().unwrap();
    for n in 0..Unwanted::MOST {
        let one = artist(&format!("Artist {n}"));
        let body = serde_json::to_string(&one).unwrap();
        change
            .prepare_cached("INSERT INTO avoided VALUES (?1, ?2, ?3)")
            .unwrap()
            .execute(params![one.key(), i64::try_from(n).unwrap(), body])
            .unwrap();
    }
    change.commit().unwrap();
    drop(connection);
    let (store, saved, inbox) = open(home.path());
    assert_eq!(saved.library.unwanted.list().len(), Unwanted::MOST);
    store.edit(Edit::Avoid(artist("One more"), true));
    assert!(matches!(next(&inbox), Event::Failed(why) if why.contains("5,000")));
    // One that is there already is no more, and with one less there is room again.
    store.edit(Edit::Avoid(artist("artist 7"), true));
    store.edit(Edit::Avoid(artist("Artist 8"), false));
    assert_eq!(
        next_library(&inbox).unwanted.list().len(),
        Unwanted::MOST - 1
    );
    store.edit(Edit::Avoid(artist("One more"), true));
    assert_eq!(left_out(&next_library(&inbox))[0], "One more");
}

/// Stars stay with a song that is in no list, and through a start.
#[test]
fn stars_are_kept_and_taken_back() {
    let home = tempfile::tempdir().unwrap();
    let (store, _, inbox) = open(home.path());
    let [a, b] = ["a", "b"].map(|id| song(id, id, "Ann", None));
    store.edit(Edit::Rate(a.clone(), 3));
    store.edit(Edit::Rate(b.clone(), 200));
    while next_library(&inbox).stars.len() < 2 {}
    drop(store);
    for _ in 0..2 {
        // What is not needed is thrown away at the start.
        let (store, saved, _inbox) = open(home.path());
        assert_eq!(saved.library.stars.get(&a.id), Some(&3));
        assert_eq!(saved.library.stars.get(&b.id), Some(&5));
        assert_eq!(store.table().unwrap().of(&a.id).unwrap().stars, 3);
        assert!(store.about(&a.id).unwrap().is_some());
    }
    let (store, _, inbox) = open(home.path());
    store.edit(Edit::Rate(a.clone(), 0));
    assert_eq!(next_library(&inbox).stars.get(&a.id), None);
}
