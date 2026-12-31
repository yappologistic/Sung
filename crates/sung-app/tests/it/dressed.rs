//! The glass on the now playing page has the colour of the cover, as play has.

use std::sync::Arc;

use sung_model::{Backdrop, Colour, Scene, Setting, Staged};
use sung_testkit::State;

use crate::filling::screened;
use crate::rig::{NARROW, Rig, Screen, WIDE};

fn set(rig: &mut Rig, setting: Setting) {
    rig.engine
        .change(|now| Arc::make_mut(&mut now.settings).apply(setting));
    rig.wait(1.5);
}

/// Glass over the panes, which the page covers.
const BENEATH: [&str; 4] = ["back", "top title", "page actions", "library choice"];

/// What is there of glass, and what it is made of, as red, green and blue.
fn glass(rig: &mut Rig) -> Vec<(String, [f32; 3])> {
    let tones = rig.runtime().state.glass().tones();
    let rgb = |c: rune::Color| [c.r, c.g, c.b];
    tones
        .into_iter()
        // The stage also knows what the page covers.
        .filter(|(key, _)| rig.has(key) && !BENEATH.contains(&&**key))
        .map(|(key, c)| (key, rgb(c)))
        .collect()
}

/// Whether a colour is more than a grey.
fn is_coloured(colour: [f32; 3]) -> bool {
    let most = colour.into_iter().fold(0.0, f32::max);
    let least = colour.into_iter().fold(1.0, f32::min);
    most > 1.15 * least
}

/// Every setting of the page, at every face it has, with its menus and choices open.
fn everywhere(screen: Screen, mut look: impl FnMut(&mut Rig, &str)) {
    for &scene in Scene::ALL {
        for (face, key) in [
            ("cover", None),
            ("words", Some("faces/1")),
            ("other", Some("faces/0")),
        ] {
            let mut rig = Rig::new(screened(scene), screen);
            set(&mut rig, Setting::Stage(Staged::Scene(scene)));
            rig.key(rune::Key::Function(11));
            rig.wait(1.5);
            if let Some(key) = key {
                rig.click(key);
                rig.wait(1.0);
            }
            look(&mut rig, &format!("{} {face} {screen:?}", scene.name()));
            rig.click("playing more");
            rig.wait(1.0);
            look(
                &mut rig,
                &format!("{} {face} {screen:?}, the menu", scene.name()),
            );
        }
    }
}

#[test]
fn all_glass_on_the_page_has_the_colour_of_the_cover() {
    for screen in [WIDE, NARROW, Screen { dark: true, ..WIDE }] {
        everywhere(screen, |rig, name| {
            set(rig, Setting::Colour(Colour::Own(0xc6_2828)));
            let red = glass(rig);
            set(rig, Setting::Colour(Colour::Own(0x15_65c0)));
            let blue = glass(rig);
            assert!(red.len() >= 4, "{name}: {red:?}");
            assert_eq!(red.len(), blue.len(), "{name}");
            for ((key, red), (_, blue)) in red.iter().zip(&blue) {
                assert!(red[0] > 1.1 * red[2], "{name}: {key} is {red:?} for red");
                assert!(
                    blue[2] > 1.1 * blue[0],
                    "{name}: {key} is {blue:?} for blue"
                );
            }
        });
    }
}

/// The colour is that of the song which is on, also for those who chose none for the rest.
#[test]
fn the_glass_goes_along_with_the_song() {
    for colour in [Colour::Plain, Colour::Cover] {
        let mut rig = Rig::named("playing", WIDE);
        set(&mut rig, Setting::Colour(colour));
        let mut seen = Vec::new();
        for _ in 0..3 {
            // The covers are drawn on threads of their own.
            while rig.engine.drawing() > 0 {
                rig.wait(0.1);
            }
            rig.wait(1.0);
            let all = glass(&mut rig);
            let faces = all.iter().find(|(key, _)| key == "page faces");
            seen.push(faces.unwrap().1);
            rig.engine.change(|now| {
                let queue = Arc::make_mut(&mut now.queue);
                queue.current = queue.current.map(|at| at + 1);
                let track = queue.current.and_then(|at| queue.items.get(at));
                let track = track.map(|item| Arc::clone(&item.track));
                Arc::make_mut(&mut now.player).track = track;
            });
            rig.wait(0.1);
        }
        let [one, two, three] = seen.try_into().unwrap();
        let apart = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).any(|(a, b)| (a - b).abs() > 0.02);
        assert!(
            apart(one, two) && apart(two, three),
            "{colour:?}: {one:?} {two:?} {three:?}"
        );
        assert!([one, two, three].into_iter().any(is_coloured), "{colour:?}");
    }
}

/// Without a cover there is no colour to go along with.
#[test]
fn the_glass_is_grey_where_there_is_no_cover() {
    let mut rig = Rig::named("playing", WIDE);
    rig.engine.change(|now| {
        let player = Arc::make_mut(&mut now.player);
        if let Some(track) = &mut player.track {
            Arc::make_mut(track).art = None;
        }
    });
    rig.wait(2.0);
    let all = glass(&mut rig);
    assert!(
        all.iter().all(|(_, colour)| !is_coloured(*colour)),
        "{all:?}"
    );
}

/// Behind the page everything stays neutral, and high contrast knows no colours.
#[test]
fn only_the_page_is_dressed() {
    let mut rig = Rig::new(State::Playing, WIDE);
    set(&mut rig, Setting::Colour(Colour::Own(0xc6_2828)));
    let plain = |rig: &mut Rig| glass(rig).iter().all(|(_, colour)| !is_coloured(*colour));
    assert!(plain(&mut rig));
    rig.key(rune::Key::Function(11));
    rig.wait(1.5);
    assert!(!plain(&mut rig));
    set(&mut rig, Setting::Stage(Staged::Backdrop(Backdrop::Black)));
    assert!(!plain(&mut rig), "nor does a dark page take it away");
    set(&mut rig, Setting::HighContrast(true));
    let all = glass(&mut rig);
    let play = |key: &str| key == "page play";
    assert!(
        all.iter()
            .all(|(key, colour)| play(key) || !is_coloured(*colour))
    );
}
