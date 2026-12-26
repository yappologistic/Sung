//! The library as the engine shows it.

use std::fs;

use sung_model::{
    CollectionId, CollectionKind, Command, Edit, Loadable, Origin, PageBody, PageRequest, Setting,
    Snapshot,
};

use crate::rig::{Rig, texts, track};

fn songs(now: &Snapshot, id: &CollectionId) -> Option<usize> {
    match now.collection(id) {
        Some(Loadable::Ready(PageBody::Playlist(playlist))) => Some(playlist.tracks.len()),
        _ => None,
    }
}

#[test]
fn an_open_playlist_follows_every_change() {
    let mut rig = Rig::new();
    rig.send(Command::Edit(Edit::CreatePlaylist {
        title: "Mine".into(),
        tracks: vec![track("tone-1")],
    }));
    let now = rig.until(|now| now.library.playlists.len() == 1);
    let id = now.library.playlists[0].id.clone();
    rig.send(Command::Open(PageRequest::Collection(id.clone())));
    rig.until(|now| songs(now, &id) == Some(1));
    rig.send(Command::Edit(Edit::AddToPlaylist {
        id: id.clone(),
        tracks: vec![track("tone-2")],
    }));
    let now = rig.until(|now| songs(now, &id) == Some(2));
    assert_eq!(texts(&now), ["Added to “Mine”"]);
    rig.send(Command::Edit(Edit::DeletePlaylist(id.clone())));
    let now = rig.until(|now| songs(now, &id).is_none());
    assert!(texts(&now).contains(&"Deleted “Mine”"));
    rig.until(|now| now.library.playlists.is_empty());
    rig.send(Command::Undo);
    rig.until(|now| songs(now, &id) == Some(2));
}

#[test]
fn liked_songs_are_a_page() {
    let mut rig = Rig::new();
    let id = CollectionId {
        kind: CollectionKind::Liked,
        id: "".into(),
    };
    rig.send(Command::Open(PageRequest::Collection(id.clone())));
    rig.until(|now| songs(now, &id) == Some(0));
    rig.send(Command::Edit(Edit::Like(track("tone-1"), true)));
    let now = rig.until(|now| songs(now, &id) == Some(1));
    assert!(now.library.likes(&track("tone-1").id));
}

#[test]
fn settings_survive_a_restart() {
    let mut rig = Rig::new();
    rig.send(Command::Set(Setting::ReduceMotion(true)));
    rig.until(|now| now.settings.reduce_motion);
    rig.close();
    rig.open();
    assert!(rig.now().settings.reduce_motion && !rig.now().settings.autoplay);
}

#[test]
fn the_old_library_is_offered_taken_in_and_offered_no_more() {
    let mut rig = Rig::new();
    rig.close();
    let old = rig.paths().data.with_file_name("Sung").join("sung");
    fs::create_dir_all(&old).unwrap();
    let library = r#"{
        "favorites": [{"id": "tone-1", "videoId": "tone-1", "title": "Tone", "artist": "Ann",
            "seconds": 3}],
        "playlists": [{"id": "p1", "title": "Mix", "tracks": [
            {"id": "tone-2", "videoId": "tone-2", "title": "Other", "artist": "Ann"}]}],
        "queue": [{"id": "tone-3", "videoId": "tone-3", "title": "Third", "artist": "Ann"}],
        "index": 0, "position": 1000, "history": [], "plays": []}"#;
    fs::write(old.join("library.json"), library).unwrap();
    rig.open();
    let offered = rig.now().library.importable.clone();
    assert_eq!(offered.as_deref(), Some(&*old));
    rig.send(Command::ImportOld(offered.unwrap().to_path_buf()));
    let now = rig.until(|now| !now.library.liked.is_empty() && !now.notices.is_empty());
    assert_eq!(now.library.importable, None);
    assert_eq!(&*now.library.playlists[0].title, "Mix");
    assert!(texts(&now)[0].contains('1'), "{:?}", texts(&now));
    // What came along plays.
    rig.send(Command::Play {
        tracks: now.library.liked.to_vec(),
        start: 0,
        origin: Origin::Collection,
    });
    rig.until_playing("tone-1");
    assert_eq!(
        fs::read_to_string(old.join("library.json")).unwrap(),
        library
    );
}

#[test]
fn outputs_that_come_and_go_are_listed() {
    let mut rig = Rig::new();
    let names = |now: &Snapshot| {
        let devices = now.player.devices.iter();
        devices
            .map(|device| device.name.to_string())
            .collect::<Vec<_>>()
    };
    let headset = sung_audio::Device {
        id: "pipewire:headset".into(),
        name: "Headset".into(),
    };
    assert_eq!(names(&rig.now()), Vec::<String>::new());
    rig.listener.tape.set_devices(vec![headset]);
    rig.until(|now| names(now) == ["Headset"]);
    rig.listener.tape.set_devices(Vec::new());
    rig.until(|now| names(now).is_empty());
}
