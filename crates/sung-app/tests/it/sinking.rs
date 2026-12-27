//! Words among covers beneath the glass at the bottom, wherever a page is stopped.

use rune::{ElementInfo, Key};
use sung_model::{CollectionKind, SearchResults};
use sung_testkit::State;

use crate::rig::{FRAME, NARROW, Rig, Screen, WIDE};
use crate::scenes::SCENES;
use crate::search::{answer, searching};

/// Pages of covers and rows, where no fade for a whole list tells the words to go.
const PAGES: [&str; 7] = [
    "home",
    "artist",
    "statistics",
    "albums",
    "results",
    "podcasts",
    "discover",
];

/// A number from 0 to 1, another one each time.
fn next(seed: &mut u32) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    f32::from(u16::try_from(*seed >> 16).unwrap()) / f32::from(u16::MAX)
}

/// The words of the page, not those on the glass.
fn words(rig: &mut Rig) -> Vec<ElementInfo> {
    let mut all = rig.elements();
    all.retain(|el| {
        let of_page = el.path.split('/').any(|part| part.starts_with("page "));
        of_page && el.text.is_some() && el.visible[3] > 0.0
    });
    all
}

/// The top of what floats over the page.
fn glass(rig: &mut Rig) -> f32 {
    rig.find("player").rect[1]
}

/// Every stop Tab makes in the page, in order.
fn stops(page: &str, high: f32) -> Vec<String> {
    let mut rig = Rig::named(page, Screen::new(1200.0, high));
    let mut stops = Vec::new();
    for _ in 0..80 {
        rig.key(Key::Tab);
        rig.rest(0.4);
        let at = rig.elements().into_iter().find(|el| el.focused).unwrap();
        if stops.contains(&at.path) {
            return stops;
        }
        if at.path.contains("/page ") {
            assert!(at.opacity > 0.99, "{page}: {:?}", at.accessible_name);
        }
        stops.push(at.path);
    }
    panic!("{page} never comes round");
}

#[test]
fn tab_reaches_what_waits_below_the_window() {
    for page in PAGES {
        assert_eq!(stops(page, 700.0), stops(page, 2600.0), "{page}");
    }
}

#[test]
fn no_words_stand_beneath_the_glass_wherever_a_page_stops() {
    let mut seed = 2_463_534_242;
    let mut beneath = 0;
    for page in PAGES {
        for screen in [WIDE, NARROW, Screen::new(900.0, 640.0)] {
            let mut rig = Rig::named(page, screen);
            for _ in 0..12 {
                let by = (next(&mut seed) - 0.35) * 700.0;
                let (x, y) = (screen.size.0 * 0.6, screen.size.1 * 0.4);
                rig.runtime().wheel(x, y, -by);
                rig.rest(1.5);
                let line = glass(&mut rig);
                for el in words(&mut rig) {
                    let [_, top, _, high] = el.rect;
                    let said = el.text.as_deref().unwrap_or_default();
                    let place = format!("{page} {screen:?}: {said} at {top} by {line}");
                    if top > line {
                        beneath += 1;
                        assert!(el.opacity < 0.01, "{place} stands beneath the glass");
                    } else if top + 60.0 + high < line {
                        assert!(el.opacity > 0.99, "{place} has not come back");
                    }
                }
            }
        }
    }
    assert!(beneath > 100, "only {beneath} looked at");
}

/// What a page left behind is of no use to the next one.
#[test]
fn a_page_begins_with_all_its_words() {
    let mut rig = Rig::named("home", WIDE);
    rig.runtime().wheel(700.0, 300.0, -260.0);
    rig.rest(1.0);
    rig.click("rail Search");
    rig.rest(1.0);
    rig.click("rail Home");
    rig.rest(1.0);
    let line = glass(&mut rig);
    for el in words(&mut rig) {
        let [_, top, _, high] = el.rect;
        assert!(
            top + 60.0 + high > line || el.opacity > 0.99,
            "{:?} is gone",
            el.text
        );
    }
}

/// An answer to a search with some of the kinds, as many as `seed` says.
fn found(seed: &mut u32) -> SearchResults {
    let mut some = |most: usize| (0..most).filter(|_| next(seed) < 0.5).count();
    let row = |kind, count| {
        (0..count)
            .map(|n| sung_testkit::collection(kind, n))
            .collect()
    };
    SearchResults {
        top: (some(1) == 1).then(|| sung_testkit::collection(CollectionKind::Artist, 3)),
        tracks: (40..40 + some(6)).map(sung_testkit::track).collect(),
        albums: row(CollectionKind::Album, some(2) * 6),
        artists: row(CollectionKind::Artist, some(2) * 6),
        playlists: row(CollectionKind::Playlist, some(2) * 6),
        ..SearchResults::default()
    }
}

/// With each letter other things are found, and what stood beneath the glass stands above it.
#[test]
fn words_come_back_when_what_is_above_them_changes() {
    let mut seed = 88_172_645;
    let mut read = 0;
    for screen in [WIDE, NARROW, Screen::new(1524.0, 976.0)] {
        let mut rig = searching(State::Playing, screen, "a");
        let mut query = String::from("a");
        for turn in 0..30 {
            answer(&rig, &query, found(&mut seed));
            rig.wait(f64::from(next(&mut seed)) * 0.3);
            if turn % 6 == 5 {
                rig.ctrl(Key::Command('a'));
                query.clear();
            }
            query.push('a');
            rig.typed("a");
            rig.wait(0.1);
            answer(&rig, &query, found(&mut seed));
            rig.rest(1.5);
            let line = glass(&mut rig);
            for el in words(&mut rig) {
                let [_, top, _, high] = el.rect;
                if top + 60.0 + high < line {
                    read += 1;
                    let said = el.text.as_deref().unwrap_or_default();
                    assert!(
                        el.opacity > 0.99,
                        "{screen:?} {turn}: {said} at {top} is gone"
                    );
                }
            }
        }
    }
    assert!(read > 1_000, "only {read} looked at");
}

/// How much there is of each piece of writing that is seen, by where it stands in the tree.
fn shown(rig: &mut Rig) -> Vec<(String, f32, f32)> {
    let mut all = words(rig);
    all.retain(|el| el.visible[2] > 0.0);
    let name = |el: &ElementInfo| format!("{} {}", el.path, el.text.as_deref().unwrap_or(""));
    all.iter()
        .map(|el| (name(el), el.rect[1], el.opacity))
        .collect()
}

/// On the way down and on the way back no words come or go from one picture to the next.
#[test]
fn words_fade_on_every_page() {
    for page in PAGES {
        let mut rig = Rig::named(page, WIDE);
        rig.rest(2.0);
        let mut fades = [0, 0];
        for (way, by) in [(0, 240.0), (1, -240.0)] {
            rig.runtime().wheel(700.0, 300.0, -by);
            let mut last = shown(&mut rig);
            for _ in 0..60 {
                rig.wait(FRAME);
                let now = shown(&mut rig);
                for (name, _, there) in &now {
                    let before = last.iter().find(|(other, ..)| other == name);
                    let Some((_, _, before)) = before else {
                        continue;
                    };
                    let step = (there - before).abs();
                    assert!(step < 0.6, "{page}: {name} goes from {before} to {there}");
                    fades[way] += usize::from(step > 0.01);
                }
                last = now;
            }
        }
        // On the way back the next row of albums is out of the window before it is under the glass.
        let back = page == "albums" || fades[1] > 3;
        assert!(fades[0] > 3 && back, "{page}: {fades:?}");
    }
}

/// What stands beneath the glass when a page opens was never seen, and does not go out before one's
/// eyes: it is gone with the second picture, as soon as it is known where it stands.
#[test]
fn a_page_opens_with_its_words_in_place() {
    let mut beneath = 0;
    let mut look = |rig: &mut Rig, page: &str| {
        let mut there_before = Vec::new();
        for _ in 0..40 {
            rig.wait(FRAME);
            if !rig.has("player") {
                continue;
            }
            let line = glass(rig);
            let mut now = Vec::new();
            for (name, top, there) in shown(rig) {
                beneath += usize::from(top > line);
                let is_new = !there_before.contains(&name);
                assert!(
                    top <= line || there < 0.01 || is_new,
                    "{page}: {name} at {top}"
                );
                now.push(name);
            }
            there_before = now;
        }
    };
    for page in PAGES {
        let scene = SCENES.iter().find(|scene| scene.name == page);
        look(&mut Rig::opening(scene.unwrap(), WIDE), page);
    }
    let mut rig = Rig::named("home", WIDE);
    rig.click("rail Search");
    rig.rest(1.0);
    rig.click("rail Home");
    look(&mut rig, "home again");
    assert!(beneath > 1000, "only {beneath} looked at");
}

/// With nothing on, only the navigation of a narrow window floats over a page.
#[test]
fn words_come_back_when_the_glass_goes() {
    for page in ["home", "artist"] {
        let mut rig = Rig::named(page, NARROW);
        rig.engine.change(|now| {
            let mut player = (*now.player).clone();
            player.track = None;
            now.player = player.into();
        });
        rig.rest(1.0);
        let gone = |rig: &mut Rig| {
            let all = words(rig);
            all.iter().filter(|el| el.opacity < 0.01).count()
        };
        assert!(
            gone(&mut rig) > 0,
            "{page}: nothing stands beneath the glass"
        );
        for size in [(900.0, 700.0), (420.0, 760.0), (1500.0, 900.0)] {
            rig.runtime().set_viewport(size, 1.0);
            rig.rest(1.0);
            let floats = rig.keys().iter().any(|key| key == "navigation");
            assert_eq!(gone(&mut rig) > 0, floats, "{page} at {size:?}");
        }
    }
}
