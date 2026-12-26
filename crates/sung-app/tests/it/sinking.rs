//! Words among covers beneath the glass at the bottom, wherever a page is stopped.

use rune::ElementInfo;

use crate::rig::{NARROW, Rig, Screen, WIDE};

/// Pages of covers and rows, where no fade for a whole list tells the words to go.
const PAGES: [&str; 5] = ["home", "artist", "statistics", "albums", "results"];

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
