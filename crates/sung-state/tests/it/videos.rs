//! The video of a song beside its sound.

use std::thread;
use std::time::{Duration, Instant};

use sung_model::{Art, Command, Scene, Setting, Showing, Staged, Track, Video};
use sung_testkit::{Film, number_in_film};

use crate::rig::{PATIENCE, Rig, position, track};

/// An engine that asks the site itself, with the page set up to show videos.
fn rig() -> Rig {
    let mut rig = Rig::new();
    let server = rig.server.clone();
    rig.open_with(|parts| {
        parts.site = Some(server.clone());
        parts.sound_site = Some(server);
    });
    rig.listener.set_speed(1);
    rig.send(set(Scene::Film));
    rig
}

fn set(scene: Scene) -> Command {
    Command::Set(Setting::Stage(Staged::Scene(scene)))
}

/// Looks as the interface does.
fn watch(rig: &Rig) -> Option<Showing> {
    let now = rig.now();
    let at = position(&now);
    let showing = rig.engine().watch(at, now.player.clock.rate)?;
    assert_eq!(showing.at, moment(&showing));
    Some(showing)
}

/// The moment that a picture is of.
fn moment(showing: &Showing) -> Duration {
    Duration::from_secs(1) / Film::RATE * number_in_film(&showing.frame.pixels)
}

/// Looks until the picture is that of the moment, and returns how far it is off.
fn caught_up(rig: &Rig) -> Duration {
    let begun = Instant::now();
    loop {
        if let Some(showing) = watch(rig)
            && showing.is_right
        {
            return position(&rig.now()).abs_diff(moment(&showing));
        }
        assert!(begun.elapsed() < PATIENCE, "{:?}", rig.requests);
        thread::sleep(Duration::from_millis(5));
    }
}

/// Looks until the engine says this about the video.
fn until(rig: &Rig, wanted: Video) {
    let begun = Instant::now();
    while rig.now().player.video != wanted {
        assert!(begun.elapsed() < PATIENCE, "{:?}", rig.requests);
        watch(rig);
        thread::sleep(Duration::from_millis(5));
    }
}

fn asked(rig: &Rig, of: &str) -> usize {
    let requests = rig.requests.lock();
    requests.iter().filter(|path| path.contains(of)).count()
}

/// Half a second at a time, until the pictures were in step for all of one but for a few. A machine
/// that does ten other things makes them late, and one that is always late is found out.
fn assert_in_step(rig: &Rig, what: &str) {
    const TRIES: usize = 12;
    let mut off = Vec::new();
    for _ in 0..TRIES {
        caught_up(rig);
        off = (0..100)
            .map(|_| {
                thread::sleep(Duration::from_millis(5));
                let showing = watch(rig).unwrap();
                // It is on until the next one is due.
                let shown = moment(&showing);
                let now = position(&rig.now());
                now.saturating_sub(shown + Duration::from_millis(40))
                    .max(shown.saturating_sub(now))
            })
            .collect();
        off.sort();
        if off[95] <= Duration::from_millis(80) {
            return;
        }
    }
    panic!("{what}: {off:?}");
}

#[test]
fn the_pictures_go_with_the_sound() {
    let mut rig = rig();
    rig.play(&["longsong"]);
    rig.until_playing("longsong");
    rig.listener.let_run();
    // It may have one, and nobody is asked about it before somebody watches.
    assert_eq!(rig.now().player.video, Video::Maybe);
    assert_eq!(
        (asked(&rig, "/youtubei/v1/search"), asked(&rig, "film")),
        (0, 0)
    );
    until(&rig, Video::There);
    assert_in_step(&rig, "from the beginning");
    rig.send(Command::Seek(Duration::from_secs(12)));
    rig.engine().catch_up();
    assert_in_step(&rig, "after a jump");
    rig.send(Command::Seek(Duration::from_secs(2)));
    rig.send(Command::Set(Setting::Speed(150)));
    rig.engine().catch_up();
    assert_in_step(&rig, "faster");
    rig.send(Command::Pause);
    rig.until(|now| now.player.clock.rate == 0.0);
    rig.send(Command::Seek(Duration::from_secs(3)));
    rig.engine().catch_up();
    assert!(caught_up(&rig) <= Duration::from_millis(80), "while paused");
    // The sound is the song's own, and that of the video is not asked for.
    assert_eq!(asked(&rig, "longsong.webm"), 1);
    assert_eq!(asked(&rig, "longfilm.webm"), 0);
}

#[test]
fn a_song_without_one_has_none_and_nobody_is_asked_twice() {
    let mut rig = rig();
    for (song, why) in [
        ("longnone", "nothing is found"),
        ("longcut", "the one that is found is longer"),
        ("longother", "it turns out to be longer"),
        ("longgone", "it has no pictures"),
    ] {
        rig.play(&[song]);
        rig.until_playing(song);
        assert_eq!(rig.now().player.video, Video::Maybe, "{why}");
        until(&rig, Video::None);
        assert!(watch(&rig).is_none(), "{why}");
        assert!(
            rig.now().notices.is_empty(),
            "{why}: nobody is bothered with that"
        );
    }
    let before = asked(&rig, "/youtubei/v1/search");
    assert_eq!(before, 4);
    rig.play(&["longnone"]);
    rig.until_playing("longnone");
    assert_eq!(rig.now().player.video, Video::None, "that is known by now");
    // The next one that has one is shown again.
    rig.play(&["longsong"]);
    rig.until_playing("longsong");
    until(&rig, Video::There);
    caught_up(&rig);
    assert_eq!(asked(&rig, "/youtubei/v1/search"), before + 1);
}

#[test]
fn a_song_that_is_a_video_is_its_own() {
    let mut rig = rig();
    let song = Track {
        art: Some(Art("https://i.ytimg.com/vi/longfilm-own/hq.jpg".into())),
        ..(*track("longfilm-own")).clone()
    };
    rig.play_tracks(vec![song.into()]);
    rig.until_playing("longfilm-own");
    until(&rig, Video::There);
    caught_up(&rig);
    assert_eq!(asked(&rig, "/youtubei/v1/search"), 0);
}

#[test]
fn an_address_that_stopped_working_is_asked_for_once_more() {
    let mut rig = rig();
    rig.play(&["longworn"]);
    rig.until_playing("longworn");
    caught_up(&rig);
    assert_eq!(asked(&rig, "/watch?v=longfilm-worn"), 2);
    assert_eq!(asked(&rig, "/youtubei/v1/search"), 1);
}

#[test]
fn nothing_of_it_is_left_once_nobody_wants_it() {
    let mut rig = rig();
    rig.play(&["longsong", "longworn"]);
    rig.until_playing("longsong");
    caught_up(&rig);
    // Another song has another one, and not the last picture of this.
    rig.send(Command::Next);
    rig.until_playing("longworn");
    assert_ne!(rig.now().player.video, Video::There);
    assert!(watch(&rig).is_none());
    caught_up(&rig);
    rig.send(set(Scene::Cover));
    let now = rig.until(|now| now.settings.stage.scene == Scene::Cover);
    assert_eq!(now.player.video, Video::Maybe);
    assert!(rig.engine().watch(Duration::ZERO, 1.0).is_none());
}
