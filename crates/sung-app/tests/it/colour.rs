//! Where the colour of buttons comes from.

use rune::Key;
use sung_model::{Colour, Command, Setting, Snapshot};
use sung_testkit::State;

use crate::rig::{Rig, WIDE};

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

/// A colour of the desktop is offered while there is one, and an odd one is not lost.
#[test]
fn what_is_offered_is_what_there_is() {
    let mut rig = Rig::named("settings", WIDE);
    assert!(rig.has("colour plain") && !rig.has("colour desktop"));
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
    assert_eq!(looks(Colour::Desktop, None), [play, switch, page]);
}
