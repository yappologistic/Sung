//! Speed, the volume of one song, the sleep timer, outputs, and the finer ways to seek: what a
//! person does and what the engine is asked for.

use rune::{Key, Mods, WheelEvent};
use sung_model::{Command, Player, Repeat, Setting, Settings, Sleep, SleepAfter, TrackId};
use sung_testkit::State;

use crate::rig::{NARROW, Rig, TALL, WIDE};

const NONE: Mods = Mods::NONE;
const SHIFT: Mods = Mods {
    shift: true,
    ..NONE
};

fn player(rig: &Rig, with: impl FnOnce(&mut Player)) {
    rig.engine.change(|now| {
        let mut player = (*now.player).clone();
        with(&mut player);
        now.player = player.into();
    });
}

fn settings(rig: &Rig, with: impl FnOnce(&mut Settings)) {
    rig.engine.change(|now| {
        let mut settings = (*now.settings).clone();
        with(&mut settings);
        now.settings = settings.into();
    });
}

/// The song that plays.
fn track(rig: &Rig) -> TrackId {
    let mut id = None;
    rig.engine
        .change(|now| id = now.player.track.as_ref().map(|track| track.id.clone()));
    id.unwrap()
}

/// Turns the wheel over a control by so many notches.
fn turn(rig: &mut Rig, name: &str, notches: f32, mods: Mods) {
    let (x, y) = rig.place(name);
    let mut event = WheelEvent::default();
    (event.x, event.y) = (x, y);
    event.ticks = Some(notches);
    event.dy = notches * 120.0;
    event.mods = mods;
    rig.runtime().pointer_move(x, y);
    rig.runtime().wheel_event(event);
    rig.wait(0.05);
}

/// Opens the menu of the song that plays with the other button on the bar, and a line of it.
fn open(rig: &mut Rig, line: &str) {
    let (x, y) = rig.place("player");
    rig.runtime().pointer_move(x, y);
    rig.runtime().secondary_down(x, y);
    rig.runtime().secondary_up(x, y);
    rig.wait(0.6);
    // In a small window the menu is a sheet that scrolls.
    rig.runtime().wheel(x, y - 100.0, -600.0);
    rig.wait(0.5);
    if line != "menu sleep" {
        rig.click("menu sound");
        rig.wait(0.6);
    }
    rig.click(line);
    rig.wait(0.6);
}

/// What the words of a control are for a screen reader.
fn label(rig: &mut Rig, key: &str) -> String {
    let all = rig.elements();
    let found = all.into_iter().find(|e| e.key.as_deref() == Some(key));
    found.and_then(|e| e.label).unwrap_or_default()
}

fn position(command: &Command) -> f64 {
    match command {
        Command::Seek(to) => to.as_secs_f64(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_wheel_seeks_and_shift_makes_it_fine() {
    // The song is 228 seconds long and at 85.
    let mut rig = Rig::new(State::Paused, WIDE);
    for (notches, mods, at) in [
        (1.0, NONE, 90.0),
        (-2.0, NONE, 80.0),
        (1.0, SHIFT, 80.1),
        (-1.0, SHIFT, 80.0),
        (0.5, NONE, 80.0),
        (0.5, NONE, 85.0),
    ] {
        turn(&mut rig, "bar seek", notches, mods);
        let asked = rig.asked();
        if let Some(last) = asked.last() {
            assert!((position(last) - at).abs() < 0.01, "{notches}: {last:?}");
        } else {
            assert!((notches - 0.5_f32).abs() < 0.01, "{notches} did nothing");
        }
    }
}

#[test]
fn shift_seeks_finely_from_the_slider_too_and_a_number_goes_to_its_tenth() {
    let mut rig = Rig::new(State::Paused, WIDE);
    for _ in 0..80 {
        if rig.focus().as_deref() == Some("bar seek") {
            break;
        }
        rig.key(Key::Tab);
    }
    assert_eq!(rig.focus().as_deref(), Some("bar seek"));
    for (key, mods, at) in [
        (Key::Right, SHIFT, 85.1),
        (Key::Left, SHIFT, 85.0),
        (Key::Right, NONE, 95.0),
        (Key::Text("0".into()), NONE, 0.0),
        (Key::Text("9".into()), NONE, 205.2),
    ] {
        rig.chord(key.clone(), mods);
        let asked = rig.asked();
        assert_eq!(asked.len(), 1, "{key:?}");
        assert!((position(&asked[0]) - at).abs() < 0.01, "{key:?} {asked:?}");
    }
}

#[test]
fn the_volume_goes_in_the_steps_that_were_chosen() {
    let mut rig = Rig::new(State::Tuned, WIDE);
    let volume = |rig: &Rig| match rig.asked().last() {
        Some(Command::Volume(volume)) => *volume,
        other => panic!("{other:?}"),
    };
    // It is at 0.7 and the steps are 2 percent.
    turn(&mut rig, "bar volume", 1.0, NONE);
    assert!((volume(&rig) - 0.72).abs() < 0.001);
    rig.ctrl(Key::Down);
    assert!((volume(&rig) - 0.70).abs() < 0.001);
    // The one of the bar comes out of glass, which needs a window that is drawn. The one on the
    // page is always there.
    rig.key(Key::Function(11));
    rig.wait(1.0);
    turn(&mut rig, "page volume level", -3.0, NONE);
    assert!((volume(&rig) - 0.64).abs() < 0.001);
    turn(&mut rig, "page volume level", 90.0, NONE);
    assert!((volume(&rig) - 1.0).abs() < 0.001);
}

#[test]
fn the_speed_is_heard_while_the_slider_moves_and_set_in_steps() {
    let mut rig = Rig::new(State::Playing, WIDE);
    open(&mut rig, "menu speed");
    assert_eq!(rig.focus().as_deref(), Some("tune"));
    rig.key(Key::Right);
    assert_eq!(rig.asked(), [Command::Set(Setting::Speed(105))]);
    settings(&rig, |now| now.speed = 105);
    rig.wait(0.05);
    rig.key(Key::Left);
    rig.key(Key::Left);
    assert_eq!(
        rig.asked(),
        [100, 95].map(|speed| Command::Set(Setting::Speed(speed)))
    );
    settings(&rig, |now| now.speed = 95);
    rig.wait(0.05);
    // Under the hand it asks for every step it comes to, and for none twice.
    let [x, y, w, h] = rig.find("tune").rect;
    let y = y + h * 0.5;
    rig.runtime().pointer_down(x + w * 0.5, y);
    for part in 50..=100_u8 {
        rig.runtime()
            .pointer_move(x + w * f32::from(part) / 100.0, y);
        rig.wait(0.02);
    }
    rig.runtime().pointer_up(x + w, y);
    rig.wait(0.05);
    let speeds: Vec<u16> = rig
        .asked()
        .iter()
        .map(|command| match command {
            Command::Set(Setting::Speed(speed)) => *speed,
            other => panic!("{other:?}"),
        })
        .collect();
    let steps: Vec<u16> = (125..=200).step_by(5).collect();
    assert_eq!(speeds, steps);
    settings(&rig, |now| now.speed = 200);
    rig.wait(0.05);
    rig.click("speeds/0");
    assert_eq!(rig.asked(), [Command::Set(Setting::Speed(75))]);
    rig.click("keep pitch");
    assert_eq!(rig.asked(), [Command::Set(Setting::KeepPitch(false))]);
    rig.click("done");
    rig.wait(0.5);
    assert!(!rig.has("tune"));
}

#[test]
fn one_song_is_made_louder_and_put_back() {
    let mut rig = Rig::new(State::Playing, WIDE);
    let id = track(&rig);
    open(&mut rig, "menu trim");
    rig.key(Key::Right);
    assert_eq!(rig.asked(), [Command::Trim(id.clone(), 0.5)]);
    player(&rig, |player| player.trim = 0.5);
    rig.wait(0.05);
    rig.key(Key::Home);
    assert_eq!(rig.asked(), [Command::Trim(id.clone(), -12.0)]);
    player(&rig, |player| player.trim = -12.0);
    rig.wait(0.05);
    rig.click("reset");
    assert_eq!(rig.asked(), [Command::Trim(id, 0.0)]);
    player(&rig, |player| player.trim = 0.0);
    rig.wait(0.05);
    // There is nothing left to put back.
    assert!(rig.find("reset").disabled);
}

#[test]
fn the_volume_of_a_song_goes_when_another_song_comes() {
    let mut rig = Rig::new(State::Playing, WIDE);
    open(&mut rig, "menu trim");
    let [x, y, w, h] = rig.find("tune").rect;
    // Even under the hand.
    rig.runtime().pointer_down(x + w * 0.9, y + h * 0.5);
    rig.wait(0.05);
    rig.engine.change(|now| {
        let next = now.queue.items[1].track.clone();
        let mut player = (*now.player).clone();
        player.track = Some(next);
        player.trim = -3.0;
        now.player = player.into();
    });
    rig.wait(0.5);
    assert!(!rig.has("tune"));
    rig.runtime().pointer_up(x, y);
    rig.wait(0.1);
    rig.asked();
    open(&mut rig, "menu trim");
    rig.key(Key::Right);
    let asked = rig.asked();
    assert!(
        matches!(asked.as_slice(), [Command::Trim(_, trim)] if (trim + 2.5).abs() < 0.01),
        "{asked:?}"
    );
}

#[test]
fn songs_of_cider_have_no_speed_and_no_volume_of_their_own() {
    let mut rig = Rig::new(State::Cider, WIDE);
    let (x, y) = rig.place("player");
    rig.runtime().secondary_down(x, y);
    rig.runtime().secondary_up(x, y);
    rig.wait(0.3);
    assert!(rig.find("menu sound").disabled);
    assert!(!rig.find("menu sleep").disabled);
}

#[test]
fn the_sleep_timer_is_set_shown_and_taken_back() {
    for screen in [WIDE, NARROW] {
        let mut rig = Rig::new(State::Playing, screen);
        for (line, after) in [
            ("sleep 15", SleepAfter::Minutes(15)),
            ("sleep 90", SleepAfter::Minutes(90)),
            ("sleep song", SleepAfter::Song),
            ("sleep queue", SleepAfter::Queue),
            ("sleep off", SleepAfter::Off),
        ] {
            open(&mut rig, "menu sleep");
            rig.click(line);
            assert_eq!(rig.asked(), [Command::Sleep(after)], "{line}");
            rig.wait(0.5);
            assert!(!rig.has("sleep off"), "it closes");
        }
    }
    let mut rig = Rig::new(State::Tuned, WIDE);
    open(&mut rig, "menu sleep");
    assert_eq!(label(&mut rig, "sleep off"), "Turn off, 23 min");
}

/// Minutes of one's own, or a time of day.
#[test]
fn the_sleep_timer_takes_any_time() {
    for (screen, typed, after) in [
        (WIDE, "37", SleepAfter::Minutes(37)),
        (NARROW, "11:30 pm", SleepAfter::Clock(23 * 60 + 30)),
    ] {
        let mut rig = Rig::new(State::Playing, screen);
        open(&mut rig, "menu sleep");
        rig.click("sleep other");
        rig.wait(0.5);
        assert_eq!(rig.focus().as_deref(), Some("sleep at"));
        assert!(rig.find("set sleep").disabled);
        rig.asked();
        // What is no time leaves the dialog open.
        rig.typed("soon");
        rig.key(Key::Enter);
        rig.wait(0.5);
        assert!(rig.has("dialog") && rig.asked().is_empty());
        for _ in 0..4 {
            rig.key(Key::Backspace);
        }
        rig.typed(typed);
        rig.key(Key::Enter);
        assert_eq!(rig.asked(), [Command::Sleep(after)], "{typed}");
        rig.wait(0.5);
        assert!(!rig.has("dialog"));
    }
}

#[test]
fn a_queue_that_repeats_has_no_end_to_sleep_at() {
    let mut rig = Rig::new(State::Playing, WIDE);
    player(&rig, |player| {
        player.repeat = Repeat::All;
        player.sleep = Sleep::Song;
    });
    rig.wait(0.05);
    open(&mut rig, "menu sleep");
    assert!(rig.find("sleep queue").disabled);
    assert!(!rig.find("sleep song").disabled);
}

#[test]
fn the_keys_go_from_the_menu_into_the_times() {
    let mut rig = Rig::new(State::Playing, WIDE);
    open(&mut rig, "menu sleep");
    rig.key(Key::Down);
    rig.key(Key::Down);
    rig.key(Key::Enter);
    let asked = rig.asked();
    assert!(matches!(asked.as_slice(), [Command::Sleep(_)]), "{asked:?}");
}

#[test]
fn an_output_is_chosen_from_the_volume() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.key(Key::Function(11));
    rig.wait(1.0);
    rig.click("page outputs");
    rig.wait(0.3);
    rig.click("output Headphones");
    assert_eq!(
        rig.asked(),
        [Command::Set(Setting::Output(Some("Headphones".into())))]
    );
}

#[test]
fn settings_open_the_speed_and_send_the_rest() {
    let mut rig = Rig::named("settings", TALL);
    rig.click("set Volume step/3");
    rig.click("set Fade out before sleep");
    rig.click("set Pause when the output disconnects");
    assert_eq!(
        rig.asked(),
        [
            Command::Set(Setting::VolumeStep(10)),
            Command::Set(Setting::SleepFade(false)),
            Command::Set(Setting::PauseOnDisconnect(true)),
        ]
    );
    rig.click("set Speed");
    rig.wait(0.5);
    assert!(rig.has("tune"));
}

/// An exact volume is typed where the number stands.
#[test]
fn a_volume_is_typed() {
    let mut rig = Rig::named("volume", WIDE);
    let number = "bar volume number";
    let typing = |rig: &mut Rig, words: &str| {
        rig.click(number);
        assert_eq!(rig.focus().as_deref(), Some("bar volume words"));
        rig.asked();
        // The old number is typed over.
        rig.typed(words);
    };
    typing(&mut rig, "37");
    rig.key(Key::Enter);
    assert_eq!(rig.asked(), [Command::Volume(0.37)]);
    assert!(rig.says("37%"));
    assert_eq!(rig.focus().as_deref(), Some(number));
    // It is let be, and the volume stays open.
    typing(&mut rig, "90");
    rig.key(Key::Escape);
    assert_eq!(rig.asked(), []);
    assert!(rig.says("37%"));
    // What is no volume changes nothing.
    typing(&mut rig, "loud");
    rig.key(Key::Enter);
    assert_eq!(rig.asked(), []);
    // A press elsewhere takes what was typed.
    typing(&mut rig, "64%");
    rig.click("bar mute");
    assert!(rig.asked().contains(&Command::Volume(0.64)));
    assert!(rig.says("64%"));
    // And it goes with the volume.
    typing(&mut rig, "5");
    rig.click("bar volume");
    rig.wait(0.5);
    assert!(!rig.has("bar volume words"));
}

/// The number follows the wheel, the keys and the engine without the view being built again.
#[test]
fn the_number_of_the_volume_follows_it() {
    let mut rig = Rig::named("volume", WIDE);
    player(&rig, |now| now.volume = 0.5);
    rig.wait(0.1);
    assert!(rig.says("50%"));
    rig.ctrl(Key::Up);
    assert!(rig.says("55%"));
    turn(&mut rig, "bar volume level", -2.0, NONE);
    assert!(rig.says("45%"));
}
