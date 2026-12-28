//! The library as the engine shows it.

use sung_model::{
    CollectionId, CollectionKind, Command, Edit, Loadable, PageBody, PageRequest, Setting, Snapshot,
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
