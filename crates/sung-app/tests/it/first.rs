//! The first page is whole in the first frame, and the next start is provided for.

use std::sync::Arc;
use std::time::{Duration, Instant};

use sung_app::Sight;
use sung_model::{Loadable, PageBody, PageRequest};
use sung_testkit::{State, covers, snapshot};

use crate::fake::Fake;
use crate::rig::{NARROW, Rig, Screen, WIDE};

const LARGE: Screen = Screen::new(1600.0, 1000.0);

fn sight(screen: Screen, scale: f32) -> Sight {
    Sight {
        width: screen.size.0,
        height: screen.size.1,
        scale,
    }
}

/// Waits until nobody has loaded anything for that long.
fn quiet(engine: &Fake, time: Duration) {
    let begin = Instant::now();
    let mut last = (usize::MAX, Instant::now());
    while last.1.elapsed() < time || engine.drawing() > 0 {
        assert!(begin.elapsed() < Duration::from_secs(60));
        let now = engine.fetched().len();
        if now != last.0 {
            last = (now, Instant::now());
        }
        std::thread::park_timeout(Duration::from_millis(5));
    }
}

/// Waits until something is so.
fn until(mut is_so: impl FnMut() -> bool) {
    let begin = Instant::now();
    while !is_so() {
        assert!(begin.elapsed() < Duration::from_secs(60));
        std::thread::park_timeout(Duration::from_millis(5));
    }
}

const MOMENT: Duration = Duration::from_millis(200);

/// How many covers in the window are there in its very first frame, and how many are not.
fn first_frame(screen: Screen, known: Option<Sight>, time: Duration) -> (usize, usize) {
    let engine = Fake::new(snapshot(State::Playing));
    engine.saw(known);
    let mut rig = Rig::over(engine, screen);
    quiet(&rig.engine, time);
    // What is only asked for now comes after the frame, however long that takes.
    let closed = rig.engine.closed();
    let hold = closed.write();
    rig.runtime().frame(0.0);
    drop(hold);
    let (wide, high) = screen.size;
    let pictures = rig.elements().into_iter().filter(|el| {
        let is_picture = el
            .key
            .as_deref()
            .is_some_and(|key| key.starts_with("picture "));
        let [x, y, w, h] = el.rect;
        is_picture && x < wide && y < high && x + w > 0.0 && y + h > 0.0
    });
    let (here, late): (Vec<_>, Vec<_>) = pictures.partition(|el| el.opacity >= 1.0);
    (here.len(), late.len())
}

/// Whether all covers are there in the first frame, if there is time enough before it. How much that
/// is depends on what else the computer does.
fn is_whole(screen: Screen, scale: f32) -> bool {
    [150, 1000, 5000].into_iter().any(|time| {
        let time = Duration::from_millis(time);
        let (here, late) = first_frame(screen, Some(sight(screen, scale)), time);
        here > 8 && late == 0
    })
}

#[test]
fn every_cover_is_there_in_the_first_frame() {
    for screen in [WIDE, NARROW, LARGE] {
        assert!(is_whole(screen, screen.scale), "{screen:?}");
    }
    // The window says its scale after it has shown a picture.
    assert!(is_whole(WIDE, 1.5));
    // Nobody knows the size of the first window ever. It has its covers a moment later.
    let (here, late) = first_frame(WIDE, None, MOMENT);
    assert!(late > 8, "{here} and {late}");
}

/// Whether a cover on a shelf was fetched in this size, in pixels.
fn has_size(rig: &Rig, pixels: u32) -> bool {
    rig.engine.fetched().iter().any(|(_, size)| *size == pixels)
}

/// No cover is fetched and decoded in the size of a scale that lasts for one frame.
#[test]
fn covers_wait_for_the_scale_the_last_window_had() {
    let engine = Fake::new(snapshot(State::Playing));
    engine.saw(Some(sight(WIDE, 1.5)));
    let mut rig = Rig::over(engine, WIDE);
    rig.runtime().frame(0.0);
    rig.wait(0.05);
    rig.runtime().set_viewport(WIDE.size, 1.5);
    rig.wait(3.0);
    until(|| has_size(&rig, 300));
    quiet(&rig.engine, MOMENT);
    assert!(!has_size(&rig, 200));
    assert_eq!(rig.engine.kept_sights(), [], "it is as it was");
    // It is not held to it.
    rig.runtime().set_viewport(WIDE.size, 1.0);
    rig.wait(0.1);
    until(|| has_size(&rig, 200));
}

/// On another screen than the last time the covers are as sharp as it can show them, a moment
/// after the window has opened.
#[test]
fn covers_follow_the_scale_of_another_screen() {
    let engine = Fake::new(snapshot(State::Playing));
    engine.saw(Some(sight(WIDE, 1.5)));
    let mut rig = Rig::over(engine, WIDE);
    rig.wait(0.5);
    quiet(&rig.engine, MOMENT);
    assert!(!has_size(&rig, 200));
    rig.wait(1.0);
    until(|| has_size(&rig, 200));
    assert_eq!(rig.engine.kept_sights(), [sight(WIDE, 1.0)]);
}

/// What the window is like is kept once it has stayed so, not each size on the way.
#[test]
fn how_the_window_is_drawn_is_kept_when_it_rests() {
    let engine = Fake::new(snapshot(State::Playing));
    engine.saw(Some(sight(WIDE, 1.0)));
    let mut rig = Rig::over(engine, WIDE);
    rig.wait(2.0);
    assert_eq!(rig.engine.kept_sights(), [], "it is as it was");
    for step in 0..40_u8 {
        let size = (WIDE.size.0 + 5.0 * f32::from(step), WIDE.size.1);
        rig.runtime().set_viewport(size, 1.0);
        rig.wait(0.05);
    }
    assert_eq!(rig.engine.kept_sights(), []);
    rig.wait(1.2);
    let last = Sight {
        width: WIDE.size.0 + 195.0,
        ..sight(WIDE, 1.0)
    };
    assert_eq!(rig.engine.kept_sights(), [last]);
    rig.wait(3.0);
    assert_eq!(rig.engine.kept_sights(), [last]);
}

/// A new Home is not seen by somebody who is elsewhere, and the next start begins with it.
#[test]
fn the_covers_of_a_new_home_are_fetched_for_the_next_start() {
    let engine = Fake::new(snapshot(State::Playing));
    let mut rig = Rig::over(engine, WIDE);
    rig.wait(1.5);
    rig.click("rail Library");
    rig.wait(1.0);
    quiet(&rig.engine, MOMENT);
    let mut next = 1000;
    // What two shelves begin with.
    let mut wanted = Vec::new();
    rig.engine.change(|now| {
        let pages = Arc::make_mut(&mut now.pages);
        let page = pages.get(&PageRequest::Home).cloned();
        let Some(Loadable::Ready(PageBody::Home(shelves))) = page.as_deref() else {
            panic!("Home is there");
        };
        let mut shelves = shelves.to_vec();
        for (at, shelf) in shelves.iter_mut().enumerate() {
            shelf.title = format!("New {}", shelf.title).into();
            let mut items = shelf.items.to_vec();
            for (place, item) in items.iter_mut().enumerate() {
                next += 1;
                if at < 2 && place < 4 {
                    // In the size the next window will ask for.
                    wanted.push((format!("cover:{next}"), 200));
                }
                item.art = Some(covers::art(next));
            }
            shelf.items = items.into();
        }
        pages.insert(
            PageRequest::Home,
            Loadable::Ready(PageBody::Home(shelves.into())).into(),
        );
    });
    let are_there = |rig: &Rig| {
        let fetched = rig.engine.fetched();
        wanted.iter().all(|one| fetched.contains(one))
    };
    rig.wait(0.5);
    quiet(&rig.engine, MOMENT);
    assert!(!are_there(&rig), "it has time");
    rig.wait(1.0);
    assert_eq!(wanted.len(), 8);
    until(|| are_there(&rig));
    quiet(&rig.engine, MOMENT);
    let all = rig.engine.fetched().len();
    rig.wait(3.0);
    quiet(&rig.engine, MOMENT);
    assert_eq!(rig.engine.fetched().len(), all, "once is enough");
}
