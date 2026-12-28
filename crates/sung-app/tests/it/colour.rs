//! Where the colour of buttons comes from.

use rune::Key;
use sung_model::{Colour, Command, OwnColours, Setting, Shades, Snapshot, Staged};
use sung_testkit::State;
use sung_theme::space;

use crate::rig::{NARROW, Rig, Screen, WIDE};

fn paint(rig: &Rig, colour: Colour, desktop: Option<u32>) {
    rig.engine.change(|now: &mut Snapshot| {
        let mut settings = (*now.settings).clone();
        settings.colour = colour;
        now.settings = settings.into();
        now.desktop_colour = desktop;
    });
}

#[test]
fn a_colour_is_chosen_by_press_and_by_the_keys() {
    let mut rig = Rig::named("settings", WIDE);
    rig.asked();
    rig.click("colour 00629d");
    let set = |colour| Command::Set(Setting::Colour(colour));
    assert_eq!(rig.asked(), [set(Colour::Own(0x00_629d))]);
    paint(&rig, Colour::Own(0x00_629d), None);
    rig.wait(0.1);
    // The arrows go on from the one that is chosen and choose, as in any group of choices.
    for _ in 0..20 {
        if rig.focus().is_some_and(|name| name.starts_with("colour ")) {
            break;
        }
        rig.key(Key::Tab);
    }
    assert_eq!(rig.focus().as_deref(), Some("colour 00629d"));
    rig.asked();
    rig.key(Key::Right);
    assert_eq!(rig.focus().as_deref(), Some("colour 633fdb"));
    assert_eq!(rig.asked(), [set(Colour::Own(0x63_3fdb))]);
}

/// A colour of the desktop is offered while there is one, as there always is on Windows and macOS,
/// and an odd one is not lost.
#[test]
fn what_is_offered_is_what_there_is() {
    let mut rig = Rig::named("settings", WIDE);
    assert!(rig.has("colour plain"));
    assert_eq!(rig.has("colour desktop"), cfg!(not(target_os = "linux")));
    paint(&rig, Colour::Own(0x12_3456), Some(0x43_a047));
    rig.wait(0.1);
    assert!(rig.has("colour desktop") && rig.has("colour 123456"));
    // It is chosen, and the desktop has none any more.
    paint(&rig, Colour::Desktop, None);
    rig.wait(0.1);
    assert!(rig.has("colour desktop") && !rig.has("colour 123456"));
}

/// Play takes the colour in every case but the plain one, a switch only what the person chose,
/// and the page behind them never.
#[test]
fn the_colour_goes_where_it_belongs() {
    let looks = |colour, desktop| {
        let mut rig = Rig::new(State::Playing, WIDE);
        paint(&rig, colour, desktop);
        rig.wait(0.5);
        let theme = rig.runtime().state.theme();
        [theme.accent, theme.primary, theme.surface]
    };
    let [play, switch, page] = looks(Colour::Plain, Some(0x43_a047));
    let cover = looks(Colour::Cover, None);
    assert!(cover[0] != play && cover[1] == switch, "{cover:?}");
    for chosen in [
        looks(Colour::Own(0xb1_2c25), None),
        looks(Colour::Desktop, Some(0x43_a047)),
    ] {
        assert!(chosen[0] != play && chosen[1] != switch, "{chosen:?}");
        assert_eq!(chosen[2], page);
    }
    // Windows and macOS always have one.
    let without = looks(Colour::Desktop, None);
    assert_eq!(
        without == [play, switch, page],
        cfg!(target_os = "linux"),
        "{without:?}"
    );
}

/// The colour of the person's own that was asked for.
#[track_caller]
fn own(rig: &mut Rig) -> u32 {
    rig.wait(0.1);
    match rig.asked().as_slice() {
        [Command::Set(Setting::Colour(Colour::Own(rgb)))] => *rgb,
        other => panic!("{other:?}"),
    }
}

/// The wheel, the strip, the digits and the last ones each say one colour, and it is remembered
/// when the choice is done and not before.
#[test]
fn any_colour_is_chosen_with_the_hand_and_the_keys() {
    let mut rig = Rig::named("settings", WIDE);
    rig.asked();
    rig.click("colour any");
    rig.wait(0.5);
    // The right of the wheel is a quarter round from the top, where it is red: green and yellow.
    let [x, y, w, h] = rig.find("hue").rect;
    rig.runtime().pointer_move(x + w - 10.0, y + h * 0.5);
    rig.runtime().pointer_down(x + w - 10.0, y + h * 0.5);
    assert_eq!(rig.asked(), [], "the window waits until the hand lets go");
    rig.runtime().pointer_up(x + w - 10.0, y + h * 0.5);
    let [_, red, green, blue] = own(&mut rig).to_be_bytes();
    assert!(blue < red.min(green), "{red} {green} {blue}");
    // The arrows go on from there, and the strip makes it darker.
    let sum = |rgb: u32| rgb.to_be_bytes().map(u32::from).iter().sum::<u32>();
    for _ in 0..12 {
        if rig.focus().as_deref() != Some("tone") {
            rig.key(Key::Tab);
        }
    }
    rig.key(Key::Left);
    let first = own(&mut rig);
    rig.key(Key::Left);
    assert!(sum(own(&mut rig)) < sum(first));
    // The digits are taken as they are.
    rig.click("hex");
    rig.ctrl(Key::Command('a'));
    rig.typed("#12ab34");
    rig.wait(0.1);
    assert_eq!(own(&mut rig), 0x12_ab34);
    rig.key(Key::Escape);
    rig.wait(0.5);
    let remembered = Command::Set(Setting::Stage(Staged::Recent(0x12_ab34)));
    assert_eq!(rig.asked(), [remembered]);
    assert!(!rig.has("hue"));
}

/// All six digits can be read, however narrow the window is.
#[test]
fn the_digits_of_a_colour_are_never_cut() {
    for screen in [
        Screen::new(360.0, 480.0),
        Screen::new(360.0, 640.0),
        NARROW,
        WIDE,
    ] {
        let mut rig = Rig::named("settings", screen);
        rig.reach("colour any");
        rig.click("colour any");
        rig.wait(0.5);
        let [_, y, _, h] = rig.find("dialog").rect;
        assert!(y >= 0.0 && y + h <= screen.size.1, "{y} and {h}");
        rig.reach("hex");
        rig.click("hex");
        rig.ctrl(Key::Command('a'));
        rig.typed("#DDDDDD");
        rig.wait(0.5);
        let field = rig.find("hex");
        let [words, _] = field.text_size.unwrap();
        let room = field.rect[2] - 2.0 * space::L;
        assert!(words > 40.0 && words <= room, "{words} in {room}");
    }
}

/// Looking at the wheel and going away changes nothing.
#[test]
fn a_look_at_the_wheel_chooses_nothing() {
    let mut rig = Rig::named("settings", WIDE);
    rig.asked();
    rig.click("colour any");
    rig.wait(0.5);
    rig.click("done");
    rig.wait(0.5);
    assert_eq!(rig.asked(), []);
    assert!(!rig.has("hue"));
}

/// What is written down is offered once there is the file, and colours the panes as well.
#[test]
fn colours_of_ones_own_dress_the_window() {
    let mut rig = Rig::new(State::Playing, WIDE);
    let own = OwnColours {
        light: Shades {
            accent: Some(0x8a_4b08),
            surface: Some(0xfb_f4e8),
            text: None,
        },
        ..OwnColours::default()
    };
    let plain = rig.runtime().state.theme();
    rig.engine.change(|now| now.own_colours = Some(own));
    rig.wait(0.2);
    assert_eq!(rig.runtime().state.theme(), plain, "it is not chosen yet");
    paint(&rig, Colour::File, None);
    rig.wait(0.2);
    let dressed = rig.runtime().state.theme();
    assert_ne!(dressed.surface, plain.surface);
    assert_ne!(dressed.accent, plain.accent);
    rig.engine.change(|now| now.own_colours = None);
    rig.wait(0.2);
    assert_eq!(
        rig.runtime().state.theme(),
        plain,
        "without the file it is plain"
    );
}
