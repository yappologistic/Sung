//! The library of the C++ version, which was for Linux.

use std::fs;

use sung_model::{Command, Origin};

use crate::rig::{Rig, texts};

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
