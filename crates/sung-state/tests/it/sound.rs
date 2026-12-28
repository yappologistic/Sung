//! What is chosen about the sound is heard, for the output it was chosen for.

use std::time::Duration;

use sung_audio::{Device, Route};
use sung_model::{Command, Crossfeed, Loudness, Setting, Shape, TONES};

use crate::manner::heard;
use crate::rig::{Rig, texts};

const LOWEST: [i8; TONES] = [-24; TONES];

fn choose(rig: &Rig, shape: Shape) {
    rig.send(Command::Set(Setting::Sound(shape)));
}

/// A rig with two outputs, of which the system uses the first.
fn with_outputs() -> Rig {
    let mut rig = Rig::new();
    plug(&mut rig);
    rig
}

fn plug(rig: &mut Rig) {
    let device = |id: &str| Device {
        id: id.into(),
        name: id.to_uppercase().into(),
    };
    let tape = &rig.listener.tape;
    tape.set_devices(vec![device("desk"), device("headset")]);
    route(rig, "desk", &[]);
    rig.until(|now| &*now.player.outlet.key == "desk");
}

fn route(rig: &Rig, system: &str, ears: &[&str]) {
    rig.listener.tape.set_route(Route {
        system: Some(system.into()),
        ears: ears.iter().map(|id| (*id).into()).collect(),
    });
}

/// The song is noise, so two parts of it are only about equally loud.
fn is_plain(ratio: f32) {
    assert!((ratio - 1.0).abs() < 0.2, "{ratio} and not 1");
}

/// Lowered as far as the tone goes, which leaves what is under the lowest band: about half, as that
/// of noise is not the same everywhere in it.
fn is_lowest(ratio: f32) {
    assert!((0.2..0.6).contains(&ratio), "{ratio}");
}

#[test]
fn each_output_sounds_as_it_was_chosen_for_it() {
    let mut rig = with_outputs();
    rig.play(&["long-1"]);
    rig.until_playing("long-1");
    let plain = heard(&rig);
    choose(&rig, Shape::Tone("desk".into(), LOWEST));
    rig.until(|now| now.settings.sound.fitted("desk").tone == LOWEST);
    is_lowest(heard(&rig) / plain);
    // The same computer's headphones are another thing to listen with than its loudspeakers.
    route(&rig, "desk", &["desk"]);
    let now = rig.until(|now| now.player.outlet.ears);
    assert_eq!(&*now.player.outlet.name, "DESK");
    is_plain(heard(&rig) / plain);
    route(&rig, "desk", &[]);
    rig.until(|now| !now.player.outlet.ears);
    is_lowest(heard(&rig) / plain);
    // One that is chosen by hand counts, whatever the system uses.
    rig.send(Command::Set(Setting::Output(Some("headset".into()))));
    rig.until(|now| &*now.player.outlet.key == "headset");
    is_plain(heard(&rig) / plain);
    rig.send(Command::Set(Setting::Output(None)));
    rig.close();
    rig.open();
    plug(&mut rig);
    rig.play(&["long-1"]);
    rig.until_playing("long-1");
    is_lowest(heard(&rig) / plain);
}

#[test]
fn the_original_is_heard_while_it_is_asked_for() {
    let mut rig = with_outputs();
    rig.play(&["long-1"]);
    rig.until_playing("long-1");
    let plain = heard(&rig);
    choose(&rig, Shape::Tone("desk".into(), LOWEST));
    is_lowest(heard(&rig) / plain);
    rig.send(Command::Original(true));
    is_plain(heard(&rig) / plain);
    rig.send(Command::Original(false));
    is_lowest(heard(&rig) / plain);
}

#[test]
fn a_quieter_singer_says_when_there_is_no_middle_to_lower() {
    let mut rig = with_outputs();
    rig.play(&["long-1"]);
    rig.until_playing("long-1");
    let plain = heard(&rig);
    choose(&rig, Shape::SingerDepth(100));
    choose(&rig, Shape::Singer(true));
    // Both sides of this song are the same.
    for _ in 0..8 {
        heard(&rig);
    }
    rig.until(|now| now.player.mono);
    is_plain(heard(&rig) / plain);
    choose(&rig, Shape::Singer(false));
    rig.until(|now| !now.player.mono);
}

#[test]
fn the_volume_goes_no_higher_than_allowed() {
    let mut rig = Rig::new();
    let volume = |now: &sung_model::Snapshot| format!("{:.0}", now.player.volume * 100.0);
    rig.send(Command::Volume(1.0));
    rig.until(|now| volume(now) == "100");
    rig.play(&["long-1"]);
    rig.until_playing("long-1");
    let plain = heard(&rig);
    // It comes down with the limit, at once.
    choose(&rig, Shape::Highest(50));
    rig.until(|now| volume(now) == "50");
    let half = heard(&rig) / plain;
    assert!(half < 0.6, "{half}");
    rig.send(Command::Volume(0.9));
    rig.send(Command::Volume(0.3));
    rig.until(|now| volume(now) == "30");
    rig.send(Command::Volume(0.9));
    rig.until(|now| volume(now) == "50");
    is_plain(heard(&rig) / plain / half);
}

/// Everything at once while songs are left and come, for as long as it takes to hear a click.
#[test]
fn everything_on_plays_on() {
    let mut rig = with_outputs();
    for shape in [
        Shape::Tone("desk".into(), [12, 9, 6, 0, -6, 0, 3, 6, 9, 12]),
        Shape::Crossfeed("desk".into(), Crossfeed::Wide),
        Shape::Room(sung_model::Room::Hall),
        Shape::Singer(true),
        Shape::Loudness(Loudness::Loud),
    ] {
        choose(&rig, shape);
    }
    rig.send(Command::Set(Setting::EvenLoudness(true)));
    rig.play(&["long-1", "tone-1"]);
    rig.until_playing("long-1");
    let whole = heard(&rig);
    assert!(whole > 0.005, "{whole}");
    rig.send(Command::Next);
    rig.until_playing("tone-1");
    assert!(heard(&rig) > 0.005);
    rig.pass(Duration::from_millis(100));
    let sound = rig.listener.sound();
    let highest = sound
        .iter()
        .fold(0.0_f32, |high, sample| high.max(sample.abs()));
    assert!(highest <= 0.9, "{highest} is over what the limiter allows");
}

#[test]
fn a_curve_that_was_deleted_comes_back() {
    let mut rig = Rig::new();
    let mine = [3, 0, 0, 0, -2, 0, 0, 0, 0, 5];
    choose(&rig, Shape::Keep("Attic".into(), mine));
    choose(&rig, Shape::Forget("Cellar".into()));
    choose(&rig, Shape::Forget("Attic".into()));
    let now = rig.until(|now| now.settings.sound.own.is_empty());
    assert_eq!(
        texts(&now),
        ["Curve deleted"],
        "and nothing about one that is not there"
    );
    rig.send(Command::Undo);
    let now = rig.until(|now| !now.settings.sound.own.is_empty());
    let own = &now.settings.sound.own[0];
    assert_eq!((&*own.name, own.tone), ("Attic", mine));
    assert_eq!(texts(&now), [""; 0]);
}
