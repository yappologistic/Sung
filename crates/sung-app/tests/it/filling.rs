//! The now playing page over the whole screen, and its controls, which rest there.

use std::sync::Arc;

use rune::Key;
use sung_model::{Command, Scene, Settings, Status};
use sung_testkit::State;

use crate::rig::{NARROW, Rig, Screen, WIDE};

/// What stands on the page for the hand, one of each piece of glass.
const CONTROLS: [&str; 4] = ["close page", "playing more", "page fill", "bar play"];

/// Something that happens to the window.
type Deed = fn(&mut Rig);

fn set(rig: &mut Rig, change: impl FnOnce(&mut Settings)) {
    rig.engine
        .change(|now| change(Arc::make_mut(&mut now.settings)));
    rig.wait(0.1);
}

/// What the window was asked to be since the last time: over the whole screen, or not.
fn wanted(rig: &mut Rig) -> Option<bool> {
    let asked = rig.runtime().core_mut().take_full_screen_request()?;
    Some(format!("{asked:?}").contains("true"))
}

/// The desktop has the window fill the screen, or takes that back.
fn desktop(rig: &mut Rig, whole: bool) {
    rig.runtime().set_full_screen(whole);
    rig.wait(0.1);
}

/// A song that has what the setting shows.
pub(crate) fn screened(scene: Scene) -> State {
    if scene == Scene::Film {
        State::Video
    } else {
        State::Playing
    }
}

/// The page in this setting, open while a song plays.
fn page(scene: Scene, screen: Screen) -> Rig {
    let mut rig = Rig::new(screened(scene), screen);
    rig.runtime().window_focus(true);
    set(&mut rig, |now| now.stage.scene = scene);
    rig.key(Key::Function(11));
    rig.wait(1.5);
    rig
}

/// The same, filling the screen.
fn filled(scene: Scene, screen: Screen) -> Rig {
    let mut rig = page(scene, screen);
    rig.typed("f");
    assert_eq!(wanted(&mut rig), Some(true));
    desktop(&mut rig, true);
    rig
}

fn is_open(rig: &mut Rig) -> bool {
    rig.has("now playing")
}

/// The wheel turns a little, this far from the left.
fn turn_wheel(rig: &mut Rig, x: f32) {
    let mut turn = rune::WheelEvent::default();
    (turn.x, turn.y, turn.dy) = (x, 400.0, -30.0);
    rig.runtime().wheel_event(turn);
    rig.wait(0.05);
}

/// Whether nothing of the controls is to be seen or pressed.
fn rests(rig: &mut Rig) -> bool {
    let veiled = rig.has("resting");
    for name in CONTROLS {
        if rig.has(name) {
            assert_eq!(rig.offers(name), !veiled, "{name}");
        }
    }
    veiled
}

/// F, the button and quick actions ask the desktop for the whole screen, and F, the button and
/// Escape give it back and leave the page open. Only the next Escape closes it.
#[test]
fn it_fills_the_screen_and_gives_it_back() {
    let mut rig = filled(Scene::Records, WIDE);
    rig.key(Key::Escape);
    assert_eq!(wanted(&mut rig), Some(false));
    desktop(&mut rig, false);
    assert!(is_open(&mut rig));
    rig.key(Key::Escape);
    rig.wait(1.0);
    assert!(!is_open(&mut rig));
    assert_eq!(wanted(&mut rig), None, "it is given back once");

    let mut rig = page(Scene::Cover, WIDE);
    rig.click("page fill");
    assert_eq!(wanted(&mut rig), Some(true));
    desktop(&mut rig, true);
    rig.click("page fill");
    assert_eq!(wanted(&mut rig), Some(false));
    desktop(&mut rig, false);
    assert!(is_open(&mut rig));

    let mut rig = filled(Scene::Wide, WIDE);
    rig.typed("f");
    assert_eq!(wanted(&mut rig), Some(false));
    assert!(is_open(&mut rig));
}

/// However the page is closed, the screen is given back with it.
#[test]
fn closing_the_page_gives_the_screen_back() {
    let close: [fn(&mut Rig); 3] = [
        |rig| rig.click("close page"),
        |rig| rig.key(Key::Function(11)),
        |rig| {
            rig.engine
                .change(|now| Arc::make_mut(&mut now.player).track = None);
        },
    ];
    for close in close {
        let mut rig = filled(Scene::Cover, WIDE);
        close(&mut rig);
        rig.wait(0.2);
        assert_eq!(wanted(&mut rig), Some(false));
        desktop(&mut rig, false);
        rig.wait(1.0);
        assert!(!is_open(&mut rig));
        assert_eq!(wanted(&mut rig), None);
    }
}

/// A window that the desktop had over the whole screen before stays there, and one that the desktop
/// takes back or never lets grow is as any other window.
#[test]
fn the_desktop_has_the_last_word() {
    let mut rig = page(Scene::Records, WIDE);
    desktop(&mut rig, true);
    rig.wait(5.0);
    assert!(!rests(&mut rig), "nobody asked the page for it");
    rig.typed("f");
    assert_eq!(wanted(&mut rig), None, "it is there already");
    rig.wait(4.0);
    assert!(rests(&mut rig));
    rig.key(Key::Escape);
    assert_eq!(wanted(&mut rig), None, "and stays");
    assert!(is_open(&mut rig));
    rig.key(Key::Escape);
    rig.wait(1.0);
    assert!(!is_open(&mut rig));

    let mut rig = filled(Scene::Records, WIDE);
    rig.wait(4.0);
    assert!(rests(&mut rig));
    desktop(&mut rig, false);
    assert!(!rests(&mut rig));
    rig.wait(5.0);
    assert!(!rests(&mut rig));
    assert_eq!(wanted(&mut rig), None);
    rig.key(Key::Escape);
    rig.wait(1.0);
    assert!(!is_open(&mut rig), "there is nothing to give back");

    let mut rig = page(Scene::Records, WIDE);
    rig.typed("f");
    assert_eq!(wanted(&mut rig), Some(true));
    rig.wait(5.0);
    assert!(!rests(&mut rig), "it was refused");
    rig.typed("f");
    assert_eq!(wanted(&mut rig), Some(true), "it can be asked for again");
}

/// After three seconds without anybody nothing stands on the page, in every setting, and whatever a
/// person does brings all of it back at once. The page of the window never does that.
#[test]
fn the_controls_rest_and_come_back() {
    for scene in Scene::ALL {
        let mut rig = filled(*scene, WIDE);
        rig.wait(2.0);
        assert!(!rests(&mut rig), "{scene:?}: too soon");
        rig.wait(1.5);
        assert!(rests(&mut rig), "{scene:?}");
        let back: [fn(&mut Rig); 4] = [
            |rig| rig.runtime().pointer_move(610.0, 420.0),
            |rig| rig.typed("b"),
            |rig| turn_wheel(rig, 600.0),
            |rig| {
                rig.runtime().pointer_down(600.0, 400.0);
                rig.runtime().pointer_up(600.0, 400.0);
            },
        ];
        for (nth, back) in back.into_iter().enumerate() {
            rig.runtime().pointer_move(600.0, 400.0);
            rig.wait(4.0);
            assert!(rests(&mut rig), "{scene:?} {nth}");
            back(&mut rig);
            rig.wait(0.05);
            assert!(!rests(&mut rig), "{scene:?} {nth}");
        }
    }
    let mut rig = page(Scene::Records, WIDE);
    rig.wait(10.0);
    assert!(!rests(&mut rig), "in the window everything stays");
}

/// A press that finds nothing under it only brings the controls back, wherever it is.
#[test]
fn a_press_on_what_rests_does_nothing_else() {
    let mut rig = filled(Scene::Records, WIDE);
    let places = ["close page", "bar play", "bar next", "records"].map(|name| rig.place(name));
    for (x, y) in places {
        rig.runtime().pointer_move(x, y);
        rig.wait(4.0);
        assert!(rests(&mut rig));
        rig.asked();
        rig.runtime().pointer_down(x, y);
        rig.runtime().pointer_up(x, y);
        rig.wait(0.5);
        assert_eq!(rig.asked(), []);
        assert!(is_open(&mut rig) && !rests(&mut rig));
    }
    rig.click("bar play");
    assert_eq!(rig.asked(), [Command::Toggle], "and the next one counts");
}

/// They stay while nothing plays and while any of them is in use.
#[test]
fn the_controls_stay_while_they_are_needed() {
    let needs: [(&str, Deed); 7] = [
        ("paused", |rig| {
            rig.engine
                .change(|now| Arc::make_mut(&mut now.player).status = Status::Paused);
        }),
        ("the stages", |rig| rig.click("page stages")),
        ("a menu", |rig| rig.click("playing more")),
        ("the volume", |rig| rig.click("bar volume")),
        ("a slider", |rig| {
            let (x, y) = rig.place("bar seek");
            rig.runtime().pointer_down(x, y);
            rig.runtime().pointer_move(x + 9.0, y);
        }),
        ("the keyboard on one", |rig| {
            rig.key(Key::Tab);
            while rig.focus().as_deref() != Some("bar play") {
                rig.key(Key::Tab);
            }
        }),
        ("the focus always shown", |rig| {
            set(rig, |now| now.stage.focus_ring = true);
        }),
    ];
    for (name, need) in needs {
        let mut rig = filled(Scene::Records, WIDE);
        need(&mut rig);
        rig.wait(8.0);
        assert!(!rig.has("resting"), "{name}");
    }
    // They do not flash up between two songs either.
    let mut rig = filled(Scene::Records, WIDE);
    rig.wait(4.0);
    rig.engine
        .change(|now| Arc::make_mut(&mut now.player).status = Status::Loading);
    rig.wait(1.0);
    assert!(rests(&mut rig));
}

/// Whoever leafs through the words has the controls for as long as that lasts.
#[test]
fn the_controls_stay_while_the_words_are_leafed_through() {
    let mut rig = filled(Scene::Cover, WIDE);
    for _ in 0..6 {
        rig.wait(1.0);
        turn_wheel(&mut rig, 1000.0);
        assert!(!rests(&mut rig));
    }
    rig.wait(4.0);
    assert!(rests(&mut rig));
}

/// Where the page does not say what plays, a new song says its name for four seconds and the
/// controls stay away.
#[test]
fn a_new_song_says_its_name() {
    let told = |rig: &mut Rig| rig.keys().iter().any(|key| key.starts_with("told "));
    let mut rig = filled(Scene::Cover, NARROW);
    rig.ctrl(Key::Command('y'));
    rig.wait(5.0);
    assert!(rests(&mut rig) && !told(&mut rig));
    let next = |rig: &mut Rig, nth: usize| {
        rig.engine
            .change(|now| Arc::make_mut(&mut now.player).track = Some(sung_testkit::track(nth)));
        rig.wait(0.5);
    };
    next(&mut rig, 5);
    assert!(rests(&mut rig) && told(&mut rig));
    assert!(rig.says(&sung_testkit::track(5).title));
    rig.wait(3.0);
    assert!(told(&mut rig));
    rig.wait(1.0);
    assert!(rests(&mut rig) && !told(&mut rig));
    // The page with the cover has the name on it.
    let mut rig = filled(Scene::Records, WIDE);
    rig.wait(4.0);
    next(&mut rig, 5);
    assert!(rests(&mut rig) && !told(&mut rig));
}

/// Once they rest nothing is waited for, but for what the song itself asks for on the page.
#[test]
fn a_page_at_rest_costs_nothing() {
    let wakes = |rig: &mut Rig| {
        let mut count = 0;
        for _ in 0..120 {
            let wake = rig.runtime().next_wake();
            count += usize::from(wake.is_some_and(|wake| wake.as_millis() <= 17));
            rig.wait(1.0 / 60.0);
        }
        count
    };
    let mut rig = page(Scene::Cover, WIDE);
    rig.wait(6.0);
    let before = wakes(&mut rig);
    let mut rig = filled(Scene::Cover, WIDE);
    rig.wait(6.0);
    assert!(rests(&mut rig));
    let after = wakes(&mut rig);
    assert!(after <= before, "{after} wakes in place of {before}");
}

/// For who chose it, the page fills the screen as it opens, and leaves it as ever.
#[test]
fn it_can_open_like_that() {
    let mut rig = Rig::new(State::Playing, WIDE);
    set(&mut rig, |now| now.stage.fill = true);
    assert_eq!(wanted(&mut rig), None);
    rig.key(Key::Function(11));
    rig.wait(0.2);
    assert_eq!(wanted(&mut rig), Some(true));
    desktop(&mut rig, true);
    rig.key(Key::Escape);
    assert_eq!(wanted(&mut rig), Some(false));
    desktop(&mut rig, false);
    rig.wait(2.0);
    assert!(is_open(&mut rig));
    assert_eq!(wanted(&mut rig), None, "it is not taken again");
    rig.key(Key::Escape);
    rig.wait(1.0);
    rig.key(Key::Function(11));
    rig.wait(0.2);
    assert_eq!(
        wanted(&mut rig),
        Some(true),
        "but with the next time it opens"
    );
}
