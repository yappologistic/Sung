//! The interface larger and smaller: by the desktop, in Settings and by keys.

use rune::Key;
use sung_model::{Command, Setting, Settings};
use sung_testkit::State;

use crate::rig::{FRAME, NARROW, Rig, Screen, WIDE};
use crate::scenes::SCENES;

fn chosen(rig: &mut Rig, percent: Option<u8>) {
    rig.engine.change(|now| {
        let mut settings = (*now.settings).clone();
        settings.apply(Setting::InterfaceSize(percent));
        now.settings = settings.into();
    });
    rig.rest(0.5);
}

/// How large it is drawn, and how much room it then has.
fn size(rig: &mut Rig) -> (f32, (f32, f32)) {
    (rig.runtime().zoom(), rig.runtime().viewport())
}

/// What is where, to an eighth of a point. A piece of glass that is away is still written, at the
/// place it was last seen, and is not counted. Nor are the words of a song: they are brought to
/// their middle when the next line is sung, and not when the window changes.
fn places(rig: &mut Rig) -> Vec<(String, [i32; 4], Option<String>)> {
    let rounded = |rect: [f32; 4]| {
        #[expect(clippy::cast_possible_truncation, reason = "a place in a window")]
        rect.map(|v| (v * 8.0).round() as i32)
    };
    let all = rig.elements().into_iter().filter(|el| el.opacity > 0.0);
    // The name of a picture tells how many pixels it has, and the last one fades for a moment.
    let other = |path: &str| path.contains("page lyrics/") || path.contains("/picture ");
    all.filter(|el| !other(&el.path))
        .map(|el| (el.path, rounded(el.rect), el.text))
        .collect()
}

#[test]
fn where_nobody_asks_nothing_changes() {
    for screen in [WIDE, NARROW] {
        let mut rig = Rig::named("home", screen);
        assert_eq!(size(&mut rig), (1.0, screen.size));
    }
}

#[test]
fn the_desktop_is_followed_until_something_is_chosen() {
    let mut rig = Rig::named("settings", WIDE);
    rig.runtime().set_system_text_scale(1.25);
    rig.rest(0.5);
    assert_eq!(size(&mut rig), (1.25, (960.0, 640.0)));
    assert!(rig.says("The desktop asks for 125%"));
    chosen(&mut rig, Some(100));
    assert_eq!(size(&mut rig), (1.0, WIDE.size));
    chosen(&mut rig, None);
    assert_eq!(size(&mut rig).0, 1.25);
    // More than there is to choose is as much as there is.
    let mut rig = Rig::new(State::Playing, Screen::new(1920.0, 1080.0));
    for (asked, drawn) in [(3.0, 2.0), (0.5, 0.9), (1.0, 1.0)] {
        rig.runtime().set_system_text_scale(asked);
        rig.rest(0.5);
        assert_eq!(size(&mut rig).0, drawn);
    }
}

/// Larger is the same as a smaller window with more pixels to a point: every scene is where it
/// is there, so what holds for windows holds for sizes.
#[test]
fn a_larger_interface_is_that_of_a_smaller_window() {
    // Not Settings, where the row of the size itself says something else.
    let look = ["home", "playing", "search", "volume", "keys", "queue"];
    for (percent, window) in [
        (90, (900.0, 720.0)),
        (125, (1200.0, 800.0)),
        (150, (1260.0, 900.0)),
        (200, (1440.0, 1000.0)),
    ] {
        let k = f32::from(percent) / 100.0;
        for scene in SCENES.iter().filter(|scene| look.contains(&scene.name)) {
            let mut small = Rig::scene(scene, Screen::new(window.0, window.1));
            let mut large = Rig::scene(scene, Screen::new(window.0, window.1));
            // First as large as designed, so that what has to follow a change has to.
            chosen(&mut large, Some(percent));
            assert_eq!(size(&mut large).0, k);
            // As a window that somebody makes smaller: what is open stays open in both.
            small
                .runtime()
                .set_viewport((window.0 / k, window.1 / k), k);
            small.rest(1.0);
            let (large, small) = (places(&mut large), places(&mut small));
            let off = large.iter().zip(&small).find(|(a, b)| a != b);
            assert_eq!(off, None, "{} at {percent}", scene.name);
            assert_eq!(large.len(), small.len(), "{} at {percent}", scene.name);
        }
    }
}

/// A small window never holds less than it is made for, however large somebody wants it.
#[test]
fn a_window_without_the_room_is_as_large_as_it_can_be() {
    for (window, drawn) in [
        ((360.0, 480.0), 1.0),
        ((400.0, 900.0), 1.1),
        ((1200.0, 800.0), 1.5),
        ((1920.0, 1080.0), 2.0),
        // Smaller than the smallest: a tiling desktop does not ask.
        ((300.0, 300.0), 1.0),
    ] {
        let mut rig = Rig::sized(State::Playing, Screen::new(window.0, window.1), 200);
        assert_eq!(size(&mut rig).0, drawn, "{window:?}");
    }
    let mut rig = Rig::named("settings", WIDE);
    chosen(&mut rig, Some(200));
    assert!(rig.says("This window has room for 150%"));
    // It follows the window while that is pulled larger, and back.
    rig.runtime().set_viewport((1920.0, 1080.0), 1.0);
    rig.rest(0.5);
    assert_eq!(size(&mut rig).0, 2.0);
    assert!(!rig.says("This window has room for 150%"));
    rig.runtime().set_viewport(WIDE.size, 1.0);
    rig.rest(0.5);
    assert_eq!(size(&mut rig).0, 1.5);
}

#[test]
fn keys_go_a_step_up_and_down_and_back() {
    let to = |percent| Command::Set(Setting::InterfaceSize(percent));
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.asked();
    let mut now = 100;
    for (key, percent) in [('=', 110), ('+', 125), ('-', 110), ('_', 100), ('-', 90)] {
        rig.ctrl(Key::Command(key));
        assert_eq!(rig.asked(), [to(Some(percent))], "{key} from {now}");
        chosen(&mut rig, Some(percent));
        now = percent;
    }
    // There is nothing smaller.
    rig.ctrl(Key::Command('-'));
    assert_eq!(rig.asked(), []);
    rig.ctrl(Key::Command('0'));
    assert_eq!(rig.asked(), [to(None)]);
    // At the largest this window has room for, a key that would change nothing asks nothing.
    chosen(&mut rig, Some(200));
    rig.ctrl(Key::Command('+'));
    assert_eq!(rig.asked(), []);
    // From there down it goes from what is seen, and not from what was asked for.
    rig.ctrl(Key::Command('-'));
    assert_eq!(rig.asked(), [to(Some(125))]);
}

/// Who cannot read a dialog, a menu or a field can make it larger there.
#[test]
fn the_keys_work_over_everything() {
    for scene in [
        "keys",
        "song-menu-playing",
        "search",
        "actions",
        "playing",
        "welcome",
    ] {
        let mut rig = Rig::named(scene, WIDE);
        rig.asked();
        rig.ctrl(Key::Command('+'));
        let larger = Command::Set(Setting::InterfaceSize(Some(110)));
        assert_eq!(rig.asked(), [larger], "{scene}");
    }
}

/// A desktop that asks for a size between two steps: the keys go to the next one from there.
#[test]
fn the_keys_go_on_from_what_the_desktop_asks_for() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.runtime().set_system_text_scale(1.2);
    rig.rest(0.5);
    rig.asked();
    for (key, percent) in [('+', 125), ('-', 110)] {
        rig.ctrl(Key::Command(key));
        let asked = Command::Set(Setting::InterfaceSize(Some(percent)));
        assert_eq!(rig.asked(), [asked]);
    }
}

#[test]
fn a_size_is_chosen_in_settings_and_in_quick_actions() {
    let mut rig = Rig::named("settings", WIDE);
    rig.asked();
    rig.click("set Interface size");
    rig.wait(0.5);
    for percent in Settings::SIZES {
        assert!(rig.has(&format!("size {percent}")), "{percent}");
    }
    assert_eq!(rig.is_on("size system"), Some(true));
    rig.click("size 125");
    assert_eq!(
        rig.asked(),
        [Command::Set(Setting::InterfaceSize(Some(125)))]
    );
    let mut rig = Rig::named("actions", WIDE);
    rig.asked();
    rig.typed("larger inter");
    rig.key(Key::Enter);
    assert_eq!(
        rig.asked(),
        [Command::Set(Setting::InterfaceSize(Some(110)))]
    );
}

/// A menu that opened at the pointer stays at the place in the window it opened at.
#[test]
fn a_menu_at_the_pointer_stays_there() {
    let mut rig = Rig::new(State::Playing, WIDE);
    let (x, y) = rig.place("tile");
    rig.runtime().secondary_down(x, y);
    rig.runtime().secondary_up(x, y);
    rig.wait(0.6);
    let corner = |rig: &mut Rig, k: f32| {
        let [left, top, ..] = rig.find("menu").rect;
        [left * k, top * k]
    };
    let before = corner(&mut rig, 1.0);
    for percent in [125, 110, 100] {
        chosen(&mut rig, Some(percent));
        let after = corner(&mut rig, f32::from(percent) / 100.0);
        for (a, b) in before.iter().zip(after) {
            assert!((a - b).abs() < 1.0, "{before:?} {after:?} at {percent}");
        }
    }
}

/// While the window is pulled from one size to another it never turns back and forth.
#[test]
fn a_size_stands_still_on_every_edge() {
    let mut rig = Rig::sized(State::Playing, WIDE, 200);
    for high in 470..970_u16 {
        rig.runtime().set_viewport((1200.0, f32::from(high)), 1.0);
        rig.wait(FRAME);
        let first = size(&mut rig).0;
        rig.wait(2.0 * FRAME);
        assert_eq!(size(&mut rig).0, first, "{high}");
    }
}

/// The mini player has the size too, and its window with it.
#[test]
fn the_mini_player_is_as_large() {
    let small = places(&mut Rig::mini(State::Playing, false));
    let set = |now: &mut Settings| now.interface_size = Some(150);
    let mut rig = Rig::mini_with(set, (660.0, 330.0));
    assert_eq!(size(&mut rig), (1.5, (440.0, 220.0)));
    assert_eq!(places(&mut rig), small);
}
