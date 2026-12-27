//! The sound around the cover.

use std::sync::Arc;

use sung_model::{BANDS, Command, DeskChoice, Setting, Status};
use sung_testkit::State;

use crate::rig::{NARROW, Rig, WIDE};

/// The engine keeps what was chosen.
fn keep(rig: &Rig, on: bool) {
    rig.engine
        .change(|now| Arc::make_mut(&mut now.settings).visualiser = on);
}

/// Presses the key for it, and the engine does what it is told.
fn press(rig: &mut Rig, on: bool) {
    rig.asked();
    rig.typed("v");
    assert_eq!(rig.asked(), [Command::Set(Setting::Visualiser(on))]);
    keep(rig, on);
}

/// How often the sound is asked for in a second.
fn asked(rig: &mut Rig) -> usize {
    let before = rig.engine.heard();
    rig.wait(1.0);
    rig.engine.heard() - before
}

/// Measuring the sound costs something, so nobody asks for it who does not show it.
#[test]
fn it_listens_only_while_it_is_seen() {
    let mut rig = Rig::named("playing", NARROW);
    assert_eq!(asked(&mut rig), 0, "it is off at first");
    press(&mut rig, true);
    let often = asked(&mut rig);
    assert!((25..=70).contains(&often), "{often} times in a second");
    // The words are over the cover on a narrow window.
    rig.click("faces/1");
    rig.wait(1.0);
    assert_eq!(asked(&mut rig), 0, "the cover is not there");
    rig.click("faces/0");
    rig.wait(0.5);
    assert!(asked(&mut rig) > 20);
    rig.engine
        .change(|now| Arc::make_mut(&mut now.player).status = Status::Paused);
    rig.wait(1.0);
    // Previous and next go back after three seconds.
    rig.wait(4.0);
    assert_eq!(asked(&mut rig), 0, "nothing plays");
    assert_eq!(rig.runtime().next_wake(), None, "and nothing is drawn");
    rig.engine
        .change(|now| Arc::make_mut(&mut now.player).status = Status::Playing);
    rig.wait(0.5);
    rig.click("close page");
    rig.wait(1.0);
    assert_eq!(asked(&mut rig), 0, "the page is closed");
}

/// Its line, behind one of the menu that is open.
fn line(rig: &mut Rig) -> String {
    rig.click("menu view");
    rig.wait(0.5);
    rig.find("menu visualiser").label.unwrap()
}

#[test]
fn it_is_in_the_menu_of_the_page_and_nowhere_else() {
    let mut rig = Rig::named("playing-menu", WIDE);
    assert_eq!(line(&mut rig), "Visualiser, Off");
    rig.asked();
    rig.click("menu visualiser");
    assert_eq!(rig.asked(), [Command::Set(Setting::Visualiser(true))]);
    keep(&rig, true);
    rig.wait(0.5);
    assert!(asked(&mut rig) > 20);
    rig.click("playing more");
    rig.wait(0.5);
    assert_eq!(line(&mut rig), "Visualiser, On");
    let mut rig = Rig::named("song-menu-playing", WIDE);
    rig.click("menu view");
    rig.wait(0.5);
    assert!(rig.has("menu mini") && !rig.has("menu visualiser"));
}

/// Who left it on finds it on the next time, and until the page opens it costs nothing.
#[test]
fn it_is_there_again_the_next_time() {
    let mut rig = Rig::new(State::Playing, WIDE);
    keep(&rig, true);
    assert_eq!(asked(&mut rig), 0);
    rig.click("player song");
    rig.wait(1.0);
    assert!(asked(&mut rig) > 20);
    let ringed = rig.find("page cover").rect[2];
    keep(&rig, false);
    rig.wait(1.0);
    assert!(rig.find("page cover").rect[2] > 1.4 * ringed);
}

/// Whoever wants no movement gets the shape and a ring that rests, and the sound is not measured.
#[test]
fn without_movement_it_rests() {
    let mut rig = Rig::named("ring", WIDE);
    rig.engine.change(|now| {
        let mut settings = (*now.settings).clone();
        settings.reduce_motion = true;
        now.settings = settings.into();
    });
    rig.wait(0.5);
    assert_eq!(asked(&mut rig), 0);
}

/// So does whoever saves power, for as long as the computer runs on its battery.
#[test]
fn on_a_battery_that_is_to_be_spared_it_rests() {
    let mut rig = Rig::named("ring", WIDE);
    for (saves, battery) in [(true, false), (false, true), (true, true), (true, false)] {
        rig.engine.change(|now| {
            let mut settings = (*now.settings).clone();
            settings.apply(Setting::Desk(DeskChoice::SavePower(saves)));
            now.settings = settings.into();
            now.on_battery = battery;
        });
        rig.wait(0.5);
        asked(&mut rig);
        rig.wait(0.5);
        let rests = asked(&mut rig) == 0;
        assert_eq!(rests, saves && battery, "{saves} {battery}");
    }
}

/// Whatever comes out of a broken file, the ring is drawn.
#[test]
fn odd_sound_does_no_harm() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.click("player song");
    rig.wait(1.0);
    press(&mut rig, true);
    for odd in [f32::NAN, f32::INFINITY, -1e30, 1e30] {
        rig.engine.sounds([odd; BANDS]);
        rig.wait(0.5);
    }
    assert!(asked(&mut rig) > 20);
}

/// The cover goes to its place in the ring and back, and lies where it lay before.
#[test]
fn the_cover_comes_back_as_it_was() {
    let mut rig = Rig::named("playing-paused", WIDE);
    rig.wait(4.0);
    let whole = rig.find("page cover").rect;
    for _ in 0..3 {
        press(&mut rig, true);
        rig.wait(4.0);
        let within = rig.find("page cover").rect;
        assert!(within[2] < 0.7 * whole[2], "{within:?} in {whole:?}");
        assert_eq!(rig.runtime().next_wake(), None, "in the ring");
        press(&mut rig, false);
        rig.wait(4.0);
        assert_eq!(rig.find("page cover").rect, whole);
        assert_eq!(rig.runtime().next_wake(), None, "back");
    }
}
