//! Songs that work.

use std::time::Duration;

use sung_model::{Command, Loadable, PageBody, PageRequest, SearchFilter, Setting, Status};

use crate::rig::{Rig, current, position, queued, texts, track};

const SECOND: Duration = Duration::from_secs(1);

#[test]
fn a_song_that_was_searched_for_is_heard_and_remembered() {
    let mut rig = Rig::new();
    let request = PageRequest::Search {
        query: "tone-1 tone-2".into(),
        filter: SearchFilter::Songs,
    };
    rig.send(Command::Open(request.clone()));
    let now = rig.until(|now| matches!(now.page(&request), Some(Loadable::Ready(_))));
    let Some(Loadable::Ready(PageBody::Search(found))) = now.page(&request) else {
        panic!()
    };
    rig.send(Command::Play {
        tracks: vec![found.tracks[0].clone()],
        start: 0,
        origin: sung_model::Origin::Manual,
    });
    let now = rig.until_playing("tone-1");
    assert!(now.player.clock.rate > 0.0);
    assert_eq!(
        rig.statuses(),
        [Status::Idle, Status::Loading, Status::Playing]
    );
    // It ends, and as nothing follows it is ready to be played again.
    let now = rig.until(|now| now.player.status == Status::Paused);
    assert_eq!((current(&now), position(&now)), ("tone-1", Duration::ZERO));
    assert_eq!(rig.listener.sound().len(), 3 * 48_000);
    let now = rig.until(|now| !now.library.history.is_empty());
    assert_eq!(&*now.library.history[0].id.0, "tone-1");
    // The search led to something, so it is kept.
    assert_eq!(now.library.searches.len(), 1);
    assert_eq!(texts(&now), [""; 0]);
}

#[test]
fn songs_follow_each_other_without_a_gap() {
    let mut rig = Rig::new();
    rig.listener.set_speed(2);
    rig.listener.expect_joins(2);
    rig.play(&["tone-1", "tone-2", "tone-3"]);
    rig.until_playing("tone-1");
    rig.until_playing("tone-2");
    rig.until_playing("tone-3");
    // The status did not flicker at the joins.
    assert_eq!(
        rig.statuses(),
        [Status::Idle, Status::Loading, Status::Playing]
    );
    rig.until(|now| now.player.status == Status::Paused);
    let sound = rig.listener.sound();
    assert_eq!(sound.len(), 9 * 48_000);
    assert!(!sound.contains(&0.0));
    // Each once, although the last two were fetched ahead.
    let songs = ["tone-1", "tone-2", "tone-3"].map(|id| format!("/good/{id}.webm"));
    assert_eq!(rig.downloads(), songs);
    let now = rig.until(|now| now.library.history.len() == 3);
    assert_eq!(&*now.library.history[0].id.0, "tone-3");
}

#[test]
fn a_song_heard_before_is_not_fetched_again() {
    let mut rig = Rig::new();
    rig.play(&["tone-1"]);
    rig.until(|now| now.player.status == Status::Playing);
    rig.until(|now| now.player.status == Status::Paused);
    rig.close();
    rig.open();
    rig.play(&["tone-1"]);
    rig.until_playing("tone-1");
    assert_eq!(rig.downloads().len(), 1);
}

#[test]
fn pause_seek_and_previous() {
    let mut rig = Rig::new();
    rig.listener.set_speed(1);
    rig.play_from(&["tone-1", "long-1"], 1);
    rig.until_playing("long-1");
    rig.send(Command::Seek(12 * SECOND));
    let now = rig.until(|now| position(now) >= 12 * SECOND);
    assert!(position(&now) < 13 * SECOND);
    rig.send(Command::Pause);
    let now = rig.until(|now| now.player.status == Status::Paused);
    assert!(now.player.clock.rate <= 0.0 && position(&now) < 14 * SECOND);
    rig.send(Command::Toggle);
    let now = rig.until(|now| now.player.clock.rate > 0.0);
    // The pause came before the seek was done. It must not bring back the old place.
    assert!(position(&now) >= 12 * SECOND);
    // This far into the song, back is its start.
    rig.send(Command::Previous);
    let now = rig.until(|now| position(now) < SECOND);
    assert_eq!(current(&now), "long-1");
    // At its start, back is the song before.
    rig.send(Command::Previous);
    rig.until_playing("tone-1");
}

#[test]
fn the_volume_is_heard_and_muting_keeps_it() {
    let mut rig = Rig::new();
    rig.play(&["long-1"]);
    rig.until_playing("long-1");
    rig.send(Command::Volume(0.5));
    rig.send(Command::Mute(true));
    let now = rig.until(|now| now.player.muted);
    assert!((now.player.volume - 0.5).abs() < 1e-6);
    // Let what was on its way pass.
    rig.pass(Duration::from_millis(300));
    rig.listener.clear();
    rig.pass(Duration::from_millis(300));
    assert_eq!(rig.listener.sound().len(), 0);
    rig.send(Command::Mute(false));
    rig.until(|now| !now.player.muted);
    rig.pass(Duration::from_millis(300));
    assert_ne!(rig.listener.sound().len(), 0);
}

#[test]
fn similar_songs_follow_when_the_queue_ends() {
    let mut rig = Rig::new();
    rig.send(Command::Set(Setting::Autoplay(true)));
    rig.play(&["tone-1"]);
    let now = rig.until(|now| now.queue.items.len() == 3);
    assert_eq!(queued(&now), ["tone-1", "like-1", "like-2"]);
    assert_eq!(now.queue.items[1].origin, sung_model::Origin::Autoplay);
    rig.until_playing("like-1");
    // The last one is like nothing new, and then it is over.
    rig.until_playing("like-2");
    let now = rig.until(|now| now.player.status == Status::Paused);
    assert_eq!(queued(&now).len(), 3);
    let sound = rig.listener.sound();
    assert!(sound.len() == 9 * 48_000 && !sound.contains(&0.0));
}

#[test]
fn radio_starts_from_one_song_whatever_the_setting() {
    let mut rig = Rig::new();
    rig.send(Command::PlayRadio(track("tone-1")));
    rig.until_playing("tone-1");
    let now = rig.until(|now| now.queue.items.len() == 3);
    assert_eq!(queued(&now), ["tone-1", "like-1", "like-2"]);
}

#[test]
fn an_output_can_be_chosen_and_lost() {
    let mut rig = Rig::new();
    let device = |id: &str| sung_audio::Device {
        id: id.into(),
        name: id.to_uppercase().into(),
    };
    rig.listener.tape.set_devices(vec![device("desk")]);
    rig.close();
    rig.open();
    let now = rig.until(|now| now.player.devices.len() == 1);
    assert_eq!(&*now.player.devices[0].name, "DESK");
    rig.send(Command::Set(Setting::Output(Some("desk".into()))));
    rig.play(&["long-1"]);
    rig.until_playing("long-1");
    rig.listener.tape.set_devices(vec![]);
    rig.listener.tape.unplug();
    // It goes on through the system's choice.
    let now = rig.until(|now| now.player.devices.is_empty());
    assert_eq!(now.player.status, Status::Playing);
    rig.listener.clear();
    rig.pass(Duration::from_millis(300));
    assert_ne!(rig.listener.sound().len(), 0);
}

/// What every test here relies on: a machine that is busy between two lines of a test does not
/// take the song further.
#[test]
fn no_time_passes_between_two_waits() {
    let mut rig = Rig::new();
    rig.play(&["long-1"]);
    rig.until_playing("long-1");
    let before = rig.listener.sound().len();
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(rig.listener.sound().len(), before);
    // 100 ms at four times the speed, and a piece may be under way.
    rig.pass(Duration::from_millis(100));
    assert_ne!(rig.listener.sound().len(), before);
}

/// What is not wanted is left out of the radio and skipped there, and still played by hand.
#[test]
fn what_is_not_for_me_does_not_play_by_itself() {
    use sung_model::{Edit, Unwanted};
    let mut rig = Rig::new();
    rig.listener.set_speed(1);
    rig.send(Command::Set(Setting::Autoplay(true)));
    rig.send(Command::PlayRadio(track("long-1")));
    let now = rig.until(|now| now.queue.items.len() == 3);
    assert_eq!(queued(&now), ["long-1", "like-1", "like-2"]);
    let unwanted = |n: usize| Unwanted::Song(now.queue.items[n].track.clone());
    // One that waits goes, and the one that was asked for by hand stays whatever is said of it.
    rig.send(Command::Edit(Edit::Avoid(unwanted(1), true)));
    let left = rig.until(|now| now.queue.items.len() == 2);
    assert_eq!(queued(&left), ["long-1", "like-2"]);
    rig.send(Command::Edit(Edit::Avoid(unwanted(0), true)));
    let left = rig.until(|now| now.library.unwanted.list().len() == 2);
    assert_eq!(queued(&left), ["long-1", "like-2"]);
    rig.until_playing("long-1");
    rig.send(Command::Edit(Edit::Avoid(unwanted(1), false)));
    rig.until(|now| now.library.unwanted.list().len() == 1);
    // One that plays by itself is skipped the moment it begins, and others follow it, although the
    // radio has asked about the song before it already.
    rig.send(Command::Next);
    rig.at_once(
        |now| current(now) == "like-2",
        Command::Edit(Edit::Avoid(unwanted(2), true)),
    );
    let now = rig.until_playing("like-1");
    assert_eq!(queued(&now), ["long-1", "like-1"]);
    // Taken back, it may come again.
    rig.send(Command::Undo);
    rig.until(|now| now.library.unwanted.list().len() == 1);
}

/// All the radio knows is by somebody who is not wanted, so there is no radio.
#[test]
fn an_artist_who_is_not_for_me_is_in_no_radio() {
    use sung_model::{Edit, Unwanted};
    let mut rig = Rig::new();
    let by = track("tone-1").artists[0].clone();
    rig.send(Command::Edit(Edit::Avoid(Unwanted::Artist(by), true)));
    rig.until(|now| now.library.unwanted.list().len() == 1);
    rig.send(Command::PlayRadio(track("tone-1")));
    rig.until_playing("tone-1");
    let now = rig.until(|now| now.player.status == Status::Paused);
    assert_eq!(queued(&now), ["tone-1"]);
}
