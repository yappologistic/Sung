//! How songs are played: speed, trim, overlaps, the sleep timer, long recordings.

use std::time::Duration;

use sung_model::{Clock, Command, Setting, Sleep, SleepAfter, Status};

use crate::rig::{Rig, current, position, texts, track, track_of};

const SECOND: Duration = Duration::from_secs(1);

/// How loud a stretch of sound is.
fn power(sound: &[f32]) -> f32 {
    let sum: f32 = sound.iter().map(|sample| sample * sample).sum();
    (sum / f32::from(u16::try_from(sound.len()).unwrap())).sqrt()
}

/// How loud what is heard next is.
fn heard(rig: &Rig) -> f32 {
    // What was on its way passes first.
    rig.pass(Duration::from_millis(100));
    rig.listener.clear();
    loop {
        rig.pass(Duration::from_millis(20));
        let sound = rig.listener.sound();
        if let Some(sound) = sound.get(..24_000) {
            return power(sound);
        }
    }
}

#[test]
fn another_speed_is_heard_at_once_and_stays() {
    let mut rig = Rig::new();
    rig.listener.set_speed(1);
    rig.play(&["long-1", "tone-2"]);
    rig.until_playing("long-1");
    rig.send(Command::Set(Setting::Speed(200)));
    let now = rig.until(|now| now.player.clock.rate > 1.5);
    let Clock { at, .. } = now.player.clock;
    let before = rig.listener.sound().len();
    // It goes on where it was, twice as fast.
    assert!(at < 5 * SECOND);
    rig.listener.set_speed(4);
    let now = rig.until(|now| current(now) == "tone-2" && now.player.clock.rate > 0.0);
    assert!((now.player.clock.rate - 2.0).abs() < 1e-3);
    // 30 seconds of song came out in 15 of sound.
    let samples = rig.listener.sound().len() - before;
    let took = Duration::from_millis(samples as u64 / 48);
    let wanted = (30 * SECOND).saturating_sub(at) / 2;
    assert!(
        took + 2 * SECOND > wanted && took < wanted + 4 * SECOND,
        "{took:?}"
    );
    rig.close();
    rig.open();
    rig.play(&["long-1"]);
    let now = rig.until(|now| now.player.clock.rate > 0.0);
    assert!((now.player.clock.rate - 2.0).abs() < 1e-3);
}

#[test]
fn a_trim_is_heard_at_once_kept_and_only_for_its_song() {
    let mut rig = Rig::new();
    rig.play(&["long-1", "long-2"]);
    rig.until_playing("long-1");
    let before = heard(&rig);
    rig.send(Command::Trim(track("long-1").id.clone(), -6.2));
    let now = rig.until(|now| now.player.trim < 0.0);
    assert!(
        (now.player.trim + 6.0).abs() < 1e-6,
        "in halves: {}",
        now.player.trim
    );
    let ratio = heard(&rig) / before;
    assert!((ratio - 0.501).abs() < 0.05, "{ratio}");
    rig.send(Command::Next);
    let now = rig.until_playing("long-2");
    assert!(now.player.trim.abs() < 1e-6);
    let ratio = heard(&rig) / before;
    assert!((ratio - 1.0).abs() < 0.1, "{ratio}");
    rig.close();
    rig.open();
    rig.play(&["long-1"]);
    let now = rig.until_playing("long-1");
    assert!((now.player.trim + 6.0).abs() < 1e-6);
    let ratio = heard(&rig) / before;
    assert!((ratio - 0.501).abs() < 0.05, "{ratio}");
    rig.send(Command::Trim(track("long-1").id.clone(), f32::NAN));
    rig.send(Command::Trim(track("long-1").id.clone(), 0.0));
    rig.until(|now| now.player.trim.abs() < 1e-6);
}

#[test]
fn songs_overlap_unless_they_belong_together() {
    let mut rig = Rig::new();
    // In less time than the songs take the next one may not be ready, and overlaps less.
    rig.listener.set_speed(1);
    rig.send(Command::Set(Setting::Crossfade(1)));
    let other = |id: &str| track_of(id, "Another album");
    rig.play_tracks(vec![track("tone-1"), other("tone-2"), other("tone-3")]);
    rig.until_playing("tone-1");
    rig.until_playing("tone-2");
    rig.until_playing("tone-3");
    // The next song is shown as soon as it can be heard, and nothing flickers.
    assert_eq!(
        rig.statuses(),
        [Status::Idle, Status::Loading, Status::Playing]
    );
    let now = rig.until(|now| now.player.status == Status::Paused);
    assert_eq!(current(&now), "tone-3");
    // One second is heard twice between the albums, and none within the second one.
    assert_eq!(rig.listener.sound().len(), 8 * 48_000);
    let now = rig.until(|now| now.library.history.len() == 3);
    assert_eq!(&*now.library.history[0].id.0, "tone-3");
    assert_eq!(texts(&now), [""; 0]);
}

#[test]
fn the_timer_stops_at_the_end_of_the_song_and_makes_the_next_ready() {
    let mut rig = Rig::new();
    rig.play(&["tone-1"]);
    rig.until_playing("tone-1");
    rig.until(|now| now.player.status == Status::Paused);
    let as_it_is = rig.listener.sound();
    rig.listener.clear();
    // Every song here has the same sound.
    let level = |sound: &[f32], second: usize| {
        let range = second * 48_000..second * 48_000 + 24_000;
        power(&sound[range.clone()]) / power(&as_it_is[range])
    };
    rig.play(&["tone-1", "tone-2"]);
    rig.until_playing("tone-1");
    rig.send(Command::Sleep(SleepAfter::Song));
    rig.until(|now| now.player.sleep == Sleep::Song);
    let now = rig.until(|now| now.player.status == Status::Paused);
    assert_eq!((current(&now), position(&now)), ("tone-2", Duration::ZERO));
    assert_eq!(texts(&now), ["Sleep timer ended"]);
    assert_eq!(now.player.sleep, Sleep::Off);
    let sound = rig.listener.sound();
    assert!(sound.len() <= 3 * 48_000, "only the first song");
    // It fell from the start on, because the song is shorter than the fade.
    assert!(level(&sound, 2) < 0.4 && level(&sound, 1) > level(&sound, 2));
    // The volume is what it was.
    rig.listener.clear();
    rig.send(Command::Toggle);
    rig.until_playing("tone-2");
    rig.until(|now| now.player.status == Status::Paused);
    let sound = rig.listener.sound();
    assert!((level(&sound, 1) - 1.0).abs() < 0.01 && (level(&sound, 2) - 1.0).abs() < 0.01);
}

#[test]
fn choosing_another_song_ends_a_timer_for_this_one() {
    let mut rig = Rig::new();
    rig.play(&["long-1", "tone-2", "tone-3"]);
    rig.until_playing("long-1");
    rig.send(Command::Sleep(SleepAfter::Song));
    rig.until(|now| now.player.sleep == Sleep::Song);
    rig.send(Command::Next);
    let now = rig.until_playing("tone-2");
    assert_eq!(now.player.sleep, Sleep::Off);
    rig.until_playing("tone-3");
}

#[test]
fn the_timer_stops_at_the_end_of_the_queue_and_nothing_is_added() {
    let mut rig = Rig::new();
    rig.send(Command::Set(Setting::Autoplay(true)));
    rig.send(Command::Set(Setting::SleepFade(false)));
    rig.send(Command::Sleep(SleepAfter::Queue));
    rig.play(&["tone-1", "tone-2"]);
    rig.until_playing("tone-2");
    let now = rig.until(|now| now.player.status == Status::Paused);
    assert_eq!(now.queue.items.len(), 2);
    assert_eq!(texts(&now), ["Sleep timer ended"]);
    let sound = rig.listener.sound();
    assert_eq!(sound.len(), 6 * 48_000);
    assert!(power(&sound[264_000..]) > power(&sound[..24_000]) * 0.8);
}

/// Pausing in the last moments of a song, over and over: whatever the sound engine has done by
/// then, it stays quiet.
#[test]
fn a_pause_at_the_end_of_a_song_is_a_pause() {
    let mut rig = Rig::new();
    for attempt in 0..12_u64 {
        rig.play(&["tone-0", "tone-1"]);
        rig.until_playing("tone-0");
        rig.send(Command::Seek(Duration::from_millis(2600)));
        rig.until(|now| current(now) == "tone-1" || position(now) >= Duration::from_millis(2800));
        rig.pass(Duration::from_micros(attempt * 9000));
        rig.send(Command::Pause);
        rig.until(|now| now.player.status == Status::Paused);
        rig.pass(Duration::from_millis(60));
        let now = rig.now();
        assert_eq!(now.player.status, Status::Paused, "attempt {attempt}");
        assert!(now.player.clock.rate <= 0.0);
    }
}

/// The same without luck: the engine is held up while the pause waits in its inbox, and the
/// sound goes on into the next song.
#[test]
fn a_pause_counts_when_the_next_song_has_begun_meanwhile() {
    let mut rig = Rig::new();
    rig.play(&["tone-0", "tone-1"]);
    rig.until_playing("tone-0");
    let hold = std::sync::Arc::clone(&rig.hold);
    let held = hold.lock();
    // It stops at the snapshot that this makes.
    rig.send(Command::Volume(0.5));
    std::thread::sleep(Duration::from_millis(50));
    rig.send(Command::Pause);
    // At four times the speed the second one began a while ago.
    rig.listener.let_run();
    std::thread::sleep(Duration::from_millis(1000));
    drop(held);
    rig.until(|now| current(now) == "tone-1");
    rig.pass(Duration::from_millis(100));
    let now = rig.now();
    assert_eq!(now.player.status, Status::Paused);
    assert_eq!(position(&now), Duration::ZERO);
}

#[test]
fn a_long_recording_goes_on_where_it_was_left() {
    let mut rig = Rig::new();
    let long = |id: &str| {
        let mut track = (*track(id)).clone();
        track.duration = Some(Duration::from_mins(25));
        std::sync::Arc::new(track)
    };
    // The file is 30 seconds long, whatever the catalogue says. So the place is only looked at.
    rig.play_tracks(vec![long("long-1"), track("tone-2")]);
    rig.until_playing("long-1");
    rig.send(Command::Pause);
    rig.until(|now| now.player.status == Status::Paused);
    rig.send(Command::Seek(Duration::from_mins(12)));
    rig.until(|now| position(now) == Duration::from_mins(12));
    rig.send(Command::Next);
    rig.until(|now| current(now) == "tone-2");
    rig.send(Command::Pause);
    rig.close();
    rig.open();
    rig.play_tracks(vec![long("long-1")]);
    let now = rig.until(|now| current(now) == "long-1");
    assert_eq!(now.player.clock.at, Duration::from_mins(12));
    // Turned off it begins at the beginning, and what was remembered stays.
    rig.send(Command::Set(Setting::ResumeLong(false)));
    rig.play_tracks(vec![long("long-1"), track("tone-2")]);
    rig.until(|now| now.queue.items.len() == 2 && position(now) < SECOND);
    rig.send(Command::Set(Setting::ResumeLong(true)));
    rig.play_tracks(vec![track("tone-3")]);
    rig.until(|now| current(now) == "tone-3");
}

#[test]
fn the_music_pauses_when_its_output_goes_if_that_is_wanted() {
    let device = |id: &str| sung_audio::Device {
        id: id.into(),
        name: id.into(),
    };
    for wanted in [false, true] {
        let mut rig = Rig::new();
        rig.listener
            .tape
            .set_devices(vec![device("desk"), device("headset")]);
        rig.send(Command::Set(Setting::PauseOnDisconnect(wanted)));
        rig.send(Command::Set(Setting::Output(Some("headset".into()))));
        rig.play(&["long-1"]);
        rig.until_playing("long-1");
        // Another output is nobody's business.
        rig.listener.tape.pull_headphones("desk", true);
        rig.pass(Duration::from_millis(50));
        assert_eq!(rig.now().player.status, Status::Playing);
        rig.listener.tape.set_devices(vec![device("desk")]);
        rig.listener.tape.unplug();
        if wanted {
            let now = rig.until(|now| now.player.status == Status::Paused);
            assert_eq!(texts(&now), ["Output disconnected. The music is paused."]);
            // It is back, and stays quiet.
            rig.listener
                .tape
                .set_devices(vec![device("desk"), device("headset")]);
        }
        rig.until(|now| now.player.devices.len() == if wanted { 2 } else { 1 });
        rig.pass(Duration::from_millis(50));
        let playing = rig.now().player.status == Status::Playing;
        assert_eq!(playing, !wanted);
    }
}

#[test]
fn a_private_session_leaves_nothing() {
    let mut rig = Rig::new();
    rig.play(&["tone-1"]);
    rig.until(|now| now.player.status == Status::Playing);
    // Also of the song that plays already.
    rig.send(Command::Private(true));
    rig.until(|now| now.player.private && now.player.status == Status::Paused);
    let search = sung_model::PageRequest::Search {
        query: "tone-2".into(),
        filter: sung_model::SearchFilter::Songs,
    };
    rig.send(Command::Open(search.clone()));
    rig.until(|now| {
        now.page(&search)
            .is_some_and(|page| *page != sung_model::Loadable::Loading)
    });
    rig.play(&["tone-2"]);
    rig.until_playing("tone-2");
    rig.until(|now| now.player.status == Status::Paused);
    rig.send(Command::Private(false));
    rig.play(&["tone-3"]);
    let now = rig.until(|now| !now.library.history.is_empty());
    let history: Vec<_> = now
        .library
        .history
        .iter()
        .map(|track| &*track.id.0)
        .collect();
    assert_eq!(history, ["tone-3"]);
    assert!(now.library.searches.is_empty() && !now.player.private);
}
