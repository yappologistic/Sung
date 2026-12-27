//! Songs come out equally loud, and nothing moves while one plays.

use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::Duration;

use sung_audio::{Gauge, Loudness};
use sung_model::{Command, Origin, Setting, Shape, Track, TrackId};

use crate::rig::{PATIENCE, Rig, track};
use crate::server::song;

/// A tenth of a second, in samples.
const MOMENT: usize = 9_600;

/// Plays songs from start to end and returns what was heard, a list for each.
fn heard(rig: &mut Rig, songs: &[&str]) -> Vec<Vec<f32>> {
    rig.listener.clear();
    rig.play(songs);
    let last = songs.last().unwrap();
    rig.until_playing(last);
    rig.until(|now| now.player.status == sung_model::Status::Paused);
    let sound = rig.listener.sound();
    assert!(sound.len() % songs.len() < songs.len());
    let length = sound.len() / songs.len();
    sound.chunks(length).map(<[f32]>::to_vec).collect()
}

/// The factor between two playings, in dB, which has to be the same from start to end.
fn difference(loud: &[f32], plain: &[f32]) -> f32 {
    let pairs = loud
        .iter()
        .zip(plain)
        .filter(|(_, plain)| plain.abs() > 0.01);
    let ratios: Vec<f32> = pairs.map(|(loud, plain)| loud / plain).collect();
    assert!(ratios.len() > 10_000);
    let (low, high) = ratios
        .iter()
        .fold((f32::MAX, 0.0_f32), |(low, high), ratio| {
            (low.min(*ratio), high.max(*ratio))
        });
    assert!(high - low < 0.001 * high, "it moved from {low} to {high}");
    20.0 * high.log10()
}

fn near(value: f32, wanted: f32) {
    assert!((value - wanted).abs() < 0.02, "{value} and not {wanted}");
}

/// What a song of the server measures, and the gain that follows from it.
fn wanted() -> f32 {
    let (integrated, peak) = measured();
    (-14.0 - integrated).min(-1.0 - peak).min(12.0)
}

/// How loud a song of the server is, and its peak.
fn measured() -> (f32, f32) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("song.webm");
    std::fs::write(&path, song(3)).unwrap();
    let (sender, inbox) = channel();
    let _gauge = Gauge::start(&path, move |answer| sender.send(answer).unwrap()).unwrap();
    let Loudness { integrated, peak } = inbox.recv_timeout(PATIENCE).unwrap().unwrap();
    (integrated, peak)
}

#[test]
fn a_song_plays_as_said_the_first_time_and_as_measured_from_then_on() {
    let mut rig = Rig::new();
    let plain = heard(&mut rig, &["tone-1"]).remove(0);
    rig.send(Command::Set(Setting::EvenLoudness(true)));
    // -10 LUFS by the catalogue's word.
    near(difference(&heard(&mut rig, &["said-1"])[0], &plain), -4.0);
    // Nothing is known of this one.
    near(difference(&heard(&mut rig, &["tone-2"])[0], &plain), -5.0);
    // Both were measured meanwhile, and that outlives the app.
    until_measured(&rig, "said-1");
    until_measured(&rig, "tone-2");
    rig.close();
    rig.open();
    let wanted = wanted();
    assert!((wanted + 4.0).abs() > 1.0, "the test would not see it");
    near(difference(&heard(&mut rig, &["said-1"])[0], &plain), wanted);
    near(difference(&heard(&mut rig, &["tone-2"])[0], &plain), wanted);
}

#[test]
fn songs_of_an_album_change_their_level_together() {
    let mut rig = Rig::new();
    let plain = heard(&mut rig, &["tone-1"]).remove(0);
    rig.send(Command::Set(Setting::EvenLoudness(true)));
    // The first is taken for -9 LUFS. The second was measured by the time it follows and could
    // be louder, but not on the same album.
    let wanted = wanted();
    assert!(wanted > -4.0);
    let [first, second] = &heard(&mut rig, &["tone-2", "tone-3"])[..] else {
        panic!("two songs");
    };
    near(difference(first, &plain), -5.0);
    near(difference(second, &plain), -5.0);
    // The whole album is known now.
    let again = heard(&mut rig, &["tone-2", "tone-3"]);
    near(difference(&again[0], &plain), wanted);
    near(difference(&again[1], &plain), wanted);
}

/// Waits until the engine has measured a song. No sound goes on meanwhile, however long it takes.
fn until_measured(rig: &Rig, id: &str) {
    rig.until_kept(|store| store.loudness(&TrackId(id.into())));
}

#[test]
fn songs_that_only_follow_each_other_have_their_own() {
    let mut rig = Rig::new();
    let plain = heard(&mut rig, &["tone-1"]).remove(0);
    rig.send(Command::Set(Setting::EvenLoudness(true)));
    let single = |id| {
        let mut track = Track::clone(&track(id));
        track.album = None;
        Arc::new(track)
    };
    rig.listener.clear();
    rig.send(Command::Play {
        tracks: vec![single("tone-4"), single("tone-5")],
        start: 0,
        origin: Origin::Collection,
    });
    rig.until_playing("tone-4");
    // So short a song has the next one ready long before that is measured. What was measured counts
    // all the same, as long as nobody has heard it.
    until_measured(&rig, "tone-5");
    rig.until_playing("tone-5");
    rig.until(|now| now.player.status == sung_model::Status::Paused);
    let sound = rig.listener.sound();
    let second = &sound[sound.len() - plain.len()..];
    near(difference(second, &plain), wanted());
}

/// Plays a song until it was measured.
fn measure(rig: &mut Rig, id: &str) {
    rig.play(&[id]);
    rig.until(|now| now.player.status == sung_model::Status::Paused);
    until_measured(rig, id);
}

/// How much louder the last song was than it is, once all is played. Its first moments do not count:
/// the end of a song that was cut off sounds in them.
fn last(rig: &mut Rig, plain: &[f32]) -> f32 {
    rig.until(|now| now.player.status == sung_model::Status::Paused);
    let sound = rig.listener.sound();
    let song = &sound[sound.len() - plain.len()..];
    difference(&song[MOMENT..], &plain[MOMENT..])
}

/// It was made ready before anybody knew what it would come after.
#[test]
fn a_song_that_was_ready_keeps_to_its_album() {
    let mut rig = Rig::new();
    let plain = heard(&mut rig, &["tone-1"]).remove(0);
    rig.send(Command::Set(Setting::EvenLoudness(true)));
    assert!(wanted() > -4.0, "the test would not see it");
    measure(&mut rig, "tone-4");
    rig.listener.clear();
    rig.listener.set_speed(1);
    // The first is taken for -9 LUFS, and nothing after it is to be louder than that makes it.
    rig.play(&["tone-2", "tone-3", "tone-4"]);
    rig.until_playing("tone-2");
    rig.pass(Duration::from_millis(500));
    rig.send(Command::Next);
    rig.until_playing("tone-3");
    rig.send(Command::Next);
    rig.until_playing("tone-4");
    near(last(&mut rig, &plain), -5.0);
}

/// Somebody goes back to a song that has to be fetched, and the one after it is here.
#[test]
fn a_song_that_was_ready_first_waits_for_the_level_of_the_one_before() {
    let mut rig = Rig::new();
    let plain = heard(&mut rig, &["tone-1"]).remove(0);
    rig.send(Command::Set(Setting::EvenLoudness(true)));
    assert!(wanted() > -4.0, "the test would not see it");
    measure(&mut rig, "tone-3");
    rig.listener.clear();
    rig.listener.set_speed(1);
    rig.play_from(&["tone-2", "tone-3", "tone-4"], 2);
    let now = rig.until_playing("tone-4");
    let rows: Vec<u64> = now.queue.items.iter().map(|item| item.key).collect();
    rig.pass(Duration::from_millis(500));
    rig.send(Command::PlayItem(rows[0]));
    rig.send(Command::RemoveItem(rows[2]));
    rig.until_playing("tone-3");
    near(last(&mut rig, &plain), -5.0);
}

#[test]
fn a_louder_and_a_quieter_choice_are_heard() {
    let mut rig = Rig::new();
    let plain = heard(&mut rig, &["tone-1"]).remove(0);
    rig.send(Command::Set(Setting::EvenLoudness(true)));
    let choose = |rig: &Rig, loudness| {
        rig.send(Command::Set(Setting::Sound(Shape::Loudness(loudness))));
    };
    choose(&rig, sung_model::Loudness::Quiet);
    near(difference(&heard(&mut rig, &["said-1"])[0], &plain), -8.0);
    let (integrated, peak) = measured();
    choose(&rig, sung_model::Loudness::Usual);
    let usual = (-14.0 - integrated).min(-1.0 - peak).min(12.0);
    near(difference(&heard(&mut rig, &["said-1"])[0], &plain), usual);
    // The limiter lets through what stays under its ceiling, and takes the rest away.
    choose(&rig, sung_model::Loudness::Loud);
    let loud = (-11.0 - integrated).min(5.0 - peak).min(12.0);
    assert!(loud > usual + 1.0, "the test would not see it");
    let sound = heard(&mut rig, &["said-1"]).remove(0);
    let highest = sound
        .iter()
        .fold(0.0_f32, |high, sample| high.max(sample.abs()));
    assert!(highest <= 0.9, "{highest}");
}
