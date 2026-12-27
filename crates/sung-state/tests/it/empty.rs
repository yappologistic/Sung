//! Play with an empty queue: something is heard, or it is told that there is nothing.

use std::fs;

use sung_model::{Command, Edit, NoticeKind, Snapshot, Status, Unwanted};

use crate::rig::{Rig, current, queued, track};

/// An engine with an empty queue and the songs that a library of the old app has.
fn with(heard: &[&str], liked: &[&str], listed: &[&str]) -> Rig {
    let mut rig = Rig::new();
    let songs = |ids: &[&str]| -> Vec<_> {
        let song = |id: &&str| serde_json::json!({"id": id, "videoId": id, "title": id, "artist": "Ann", "seconds": 30});
        ids.iter().map(song).collect()
    };
    // The first was heard last.
    let last: serde_json::Map<_, _> = (1_i64..)
        .zip(heard)
        .map(|(n, id)| ((*id).to_owned(), (1_700_000_000 - n * 1_000).into()))
        .collect();
    let library = serde_json::json!({
        "favorites": songs(liked), "history": songs(heard), "lastPlayed": last, "plays": [],
        "queue": [], "index": -1, "position": 0,
        "playlists": [
            {"id": "p0", "title": "Bare", "tracks": []},
            {"id": "p1", "title": "Mix", "tracks": songs(listed)},
        ],
    });
    let old = rig.paths().data.with_file_name("Sung").join("sung");
    fs::create_dir_all(&old).unwrap();
    fs::write(old.join("library.json"), library.to_string()).unwrap();
    rig.send(Command::ImportOld(old));
    let now = rig.until(|now| {
        now.library.playlists.len() == 2
            && now.library.history.len() == heard.len()
            && now.library.liked.len() == liked.len()
            // What was copied is told after it is there.
            && !now.notices.is_empty()
    });
    assert!(now.queue.items.is_empty() && now.player.track.is_none());
    rig
}

#[test]
fn what_was_heard_last_goes_on_and_what_was_heard_before_follows() {
    let mut rig = with(&["long-1", "long-2", "long-3"], &["long-7"], &["long-8"]);
    rig.send(Command::Toggle);
    let now = rig.until_playing("long-1");
    assert_eq!(queued(&now), ["long-1", "long-2", "long-3"]);
    // From then on it is the button it always was.
    rig.send(Command::Toggle);
    let now = rig.until(|now| now.player.status == Status::Paused);
    assert_eq!((current(&now), now.queue.items.len()), ("long-1", 3));
    // An emptied queue is an empty one.
    let keys = now.queue.items.iter().map(|item| item.key).collect();
    rig.send(Command::RemoveItems(keys));
    rig.until(|now| now.player.track.is_none());
    rig.send(Command::Toggle);
    rig.until(|now| now.queue.items.len() == 3);
    rig.until_playing("long-1");
}

#[test]
fn being_asked_to_play_is_the_same_and_twice_is_once() {
    let mut rig = with(&["long-1", "long-2"], &[], &[]);
    rig.send(Command::Resume);
    rig.send(Command::Resume);
    let now = rig.until_playing("long-1");
    assert_eq!(queued(&now), ["long-1", "long-2"]);
}

#[test]
fn without_a_history_the_liked_songs_play_in_any_order() {
    let ids: Vec<_> = (0..40).map(|n| format!("long-{n}")).collect();
    let ids: Vec<_> = ids.iter().map(String::as_str).collect();
    let mut rig = with(&[], &ids, &["long-90"]);
    rig.send(Command::Toggle);
    let now = rig.until(|now| now.player.status == Status::Playing);
    let mut order = queued(&now);
    // The chance that forty songs lie as they were is one in more than there are atoms.
    let liked = now.library.liked.iter().map(|song| &*song.id.0);
    assert!(!liked.eq(order.iter().copied()), "{order:?}");
    order.sort_unstable();
    let mut all = ids;
    all.sort_unstable();
    assert_eq!(order, all);
    assert!(now.player.shuffle);
}

#[test]
fn without_either_it_is_what_the_library_has() {
    let mut rig = with(&[], &[], &["long-8", "long-9"]);
    rig.send(Command::Toggle);
    let now = rig.until(|now| now.player.status == Status::Playing);
    let mut order = queued(&now);
    order.sort_unstable();
    assert_eq!(order, ["long-8", "long-9"]);
}

#[test]
fn with_nothing_at_all_it_says_so_and_stays_as_it_is() {
    let mut rig = with(&[], &[], &[]);
    for command in [Command::Toggle, Command::Resume] {
        let before = rig.now().notices.last().map(|notice| notice.id);
        rig.send(command);
        let told = |now: &Snapshot| now.notices.last().map(|notice| notice.id) != before;
        let now = rig.until(told);
        let notice = now.notices.last().unwrap();
        assert_eq!(&*notice.text, "There is nothing to play yet");
        assert_eq!(notice.kind, NoticeKind::Problem);
        assert!(now.queue.items.is_empty() && now.player.track.is_none());
        assert_eq!(now.player.status, Status::Idle);
    }
}

/// Nobody named the song, so one that is not to play by itself does not.
#[test]
fn what_is_unwanted_is_not_what_goes_on() {
    let mut rig = with(&["long-1", "long-2"], &["long-7", "long-8"], &["long-9"]);
    let avoid = |rig: &mut Rig, id: &str, sum: usize| {
        rig.send(Command::Edit(Edit::Avoid(Unwanted::Song(track(id)), true)));
        rig.until(|now| now.library.unwanted.list().len() == sum);
    };
    avoid(&mut rig, "long-1", 1);
    rig.send(Command::Toggle);
    let now = rig.until_playing("long-2");
    assert_eq!(queued(&now), ["long-2"]);
    let keys = now.queue.items.iter().map(|item| item.key).collect();
    avoid(&mut rig, "long-2", 2);
    avoid(&mut rig, "long-7", 3);
    rig.send(Command::RemoveItems(keys));
    rig.until(|now| now.player.track.is_none());
    rig.send(Command::Toggle);
    let now = rig.until_playing("long-8");
    assert_eq!(queued(&now), ["long-8"]);
}
