//! Following a podcast: what is new comes by itself, once, and is there at the next start.

use std::fs;
use std::time::Duration;

use sung_model::{Collection, CollectionId, CollectionKind, Command, Snapshot};

use crate::rig::{Rig, texts};

fn talk() -> Collection {
    Collection {
        id: CollectionId {
            kind: CollectionKind::OnlinePlaylist,
            id: "MPSPtalk".into(),
        },
        title: "Talk".into(),
        detail: "Tester".into(),
        art: None,
    }
}

/// Who was looked at until now.
fn looked(rig: &Rig) -> Vec<String> {
    let looked = fs::read_to_string(rig.home.join("modules/looked")).unwrap_or_default();
    looked.lines().map(str::to_owned).collect()
}

fn episodes(now: &Snapshot) -> Vec<&str> {
    let episodes = now.follows.episodes.iter();
    episodes.map(|episode| &*episode.title).collect()
}

#[test]
fn a_podcast_that_is_followed_shows_its_new_episode() {
    let mut rig = Rig::new();
    rig.send(Command::Follow(talk(), true));
    let now = rig.until(|now| !now.follows.episodes.is_empty());
    assert_eq!(episodes(&now), ["Tone-New"]);
    assert!(now.follows.has(&talk().id));
    // The card leads to the podcast.
    assert_eq!(now.follows.episodes[0].id, talk().id);
    rig.close();
    rig.open();
    // It is in the first snapshot, and nobody was asked again.
    assert_eq!(episodes(&rig.now()), ["Tone-New"]);
    assert!(rig.now().follows.has(&talk().id));
    rig.pass(Duration::from_millis(100));
    assert_eq!(looked(&rig), ["MPSPtalk"]);

    rig.send(Command::Follow(talk(), false));
    rig.until(|now| now.follows.groups.is_empty());
    assert!(rig.now().follows.episodes.is_empty());
    rig.close();
    rig.open();
    assert!(rig.now().follows.groups.is_empty());
}

/// Whom somebody follows goes along to another computer, once.
#[test]
fn whom_somebody_follows_moves_with_the_library() {
    let mut old = Rig::new();
    old.send(Command::Follow(talk(), true));
    old.until(|now| now.follows.has(&talk().id));
    let file = old.home.join("library.json");
    old.send(Command::Export(file.clone()));
    old.until(|now| texts(now) == ["Library saved as “library.json”"]);
    let mut new = Rig::new();
    for said in ["Added whom you follow", "Everything in it was here already"] {
        new.send(Command::Import(file.clone()));
        let now = new.until(|now| texts(now).last() == Some(&said));
        assert_eq!(*now.follows.groups, [talk()]);
    }
    new.close();
    new.open();
    assert!(new.now().follows.has(&talk().id));
}

/// Whoever follows nobody has nothing asked.
#[test]
fn nobody_is_looked_at_unasked() {
    let mut rig = Rig::new();
    rig.play(&["tone-1"]);
    rig.until_playing("tone-1");
    rig.pass(Duration::from_millis(100));
    assert_eq!(looked(&rig), [""; 0]);
}
