//! A cover flies from its tile to the page it opens and home again, or, where it cannot, the
//! pages slide.

use std::sync::Arc;

use rune::Key;
use sung_model::{PageRequest, Snapshot};
use sung_testkit::{State, snapshot};

use crate::rig::{FRAME, NARROW, Rig, WIDE};

/// Where the covers in the air are.
fn aloft(rig: &mut Rig) -> Vec<[f32; 4]> {
    let mut all = rig.elements();
    all.retain(|element| element.flying);
    all.into_iter().map(|element| element.rect).collect()
}

/// The flight of the only cover in the air, a rectangle a frame, until it lands.
fn flight(rig: &mut Rig) -> Vec<[f32; 4]> {
    let mut film = Vec::new();
    for _ in 0..60 {
        match aloft(rig).as_slice() {
            [] => break,
            [one] => film.push(*one),
            many => panic!("{} covers in the air: {many:?}", many.len()),
        }
        rig.wait(FRAME);
    }
    film
}

/// How far two rectangles are apart, at the edge where it is most.
fn apart(a: [f32; 4], b: [f32; 4]) -> f32 {
    let far = a.iter().zip(b).map(|(a, b)| (a - b).abs());
    far.fold(0.0, f32::max)
}

/// The place of the pages along their row, over 20 frames.
fn deck(rig: &mut Rig) -> Vec<f32> {
    let mut film = Vec::new();
    for _ in 0..20 {
        film.push(rig.find("deck Home").rect[0]);
        rig.wait(FRAME);
    }
    film
}

fn slides(film: &[f32]) -> bool {
    let (first, last) = (film[0], film[film.len() - 1]);
    (first - last).abs() > 10.0
}

/// The square cover in a tile or card.
fn cover_of(rig: &mut Rig, key: &str, size: f32) -> [f32; 4] {
    let [x, y, ..] = rig.find(key).rect;
    [x, y, size, size]
}

fn unload(now: &mut Snapshot) {
    let mut pages = (*now.pages).clone();
    pages.retain(|request, _| *request == PageRequest::Home);
    now.pages = Arc::new(pages);
}

const TILE: &str = "tile Album album5";
const CARD: &str = "home New in your library Album album3";

#[test]
fn a_cover_flies_into_its_page_and_home() {
    for (key, size) in [(TILE, 56.0), (CARD, 160.0)] {
        let mut rig = Rig::new(State::Playing, WIDE);
        let tile = cover_of(&mut rig, key, size);
        let rest = rig.find("deck Home").rect[0];
        rig.click(key);
        let there = flight(&mut rig);
        rig.wait(1.0);
        let page = rig.find("page picture").rect;
        assert!(there.len() > 8, "{key} lands after {} frames", there.len());
        let way = apart(tile, page);
        assert!(apart(there[0], tile) < way * 0.4, "{key}: {:?}", there[0]);
        assert!(apart(there[there.len() - 1], page) < 2.0);
        // One movement is enough: the pages keep their place.
        assert!((rig.find("deck Home").rect[0] - rest).abs() < 0.5);

        rig.key(Key::Escape);
        let home = flight(&mut rig);
        assert!(home.len() > 8, "{key} is home after {} frames", home.len());
        assert!(apart(home[0], page) < way * 0.4, "{key}: {:?}", home[0]);
        assert!(apart(home[home.len() - 1], tile) < 2.0);
        assert!((rig.find("deck Home").rect[0] - rest).abs() < 0.5);
        assert_eq!(cover_of(&mut rig, key, size), tile);
    }
}

#[test]
fn a_cover_turned_round_halfway_does_not_jump() {
    let mut rig = Rig::new(State::Playing, WIDE);
    let tile = cover_of(&mut rig, TILE, 56.0);
    rig.click(TILE);
    let mut film = Vec::new();
    for _ in 0..5 {
        film.extend(aloft(&mut rig));
        rig.wait(FRAME);
    }
    let most = film.windows(2).map(|two| apart(two[0], two[1]));
    let most = most.fold(0.0, f32::max);
    film.extend(aloft(&mut rig));
    rig.key(Key::Escape);
    film.extend(flight(&mut rig));
    for two in film.windows(2) {
        let step = apart(two[0], two[1]);
        assert!(step <= most * 1.5, "{step} in one frame, after {most}");
    }
    assert!(apart(film[film.len() - 1], tile) < 2.0);
}

/// The answer of a server lands in the middle of the flight more often than not.
#[test]
fn a_page_that_loads_on_the_way_does_not_end_the_flight() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.engine.change(unload);
    rig.wait(0.1);
    rig.click(CARD);
    // What was pressed is known, and is there from the first frame.
    let title = |rig: &mut Rig| {
        let all = rig.elements();
        all.into_iter()
            .any(|e| e.role == "heading" && e.text.is_some())
    };
    assert!(title(&mut rig) && rig.has("play page"));
    let before = aloft(&mut rig);
    rig.wait(2.0 * FRAME);
    rig.engine
        .change(|now| now.pages = snapshot(State::Playing).pages);
    rig.wait(FRAME);
    let after = aloft(&mut rig);
    assert_eq!((before.len(), after.len()), (1, 1));
    assert!(rig.has("song"), "the songs are not there");
    assert!(flight(&mut rig).len() > 5);
}

#[test]
fn a_row_of_covers_is_found_where_it_was_left() {
    let mut rig = Rig::new(State::Playing, WIDE);
    let along = "home New in your library Album album9";
    rig.runtime().update(|_, tx| {
        tx.scroll_to_instant("home New in your library strip", 700.0, 0.0);
    });
    rig.wait(0.2);
    let tile = cover_of(&mut rig, along, 160.0);
    rig.click(along);
    rig.wait(1.0);
    rig.key(Key::Escape);
    let home = flight(&mut rig);
    assert!(home.len() > 8, "it did not fly home");
    assert_eq!(cover_of(&mut rig, along, 160.0), tile);
}

/// A cover flies over everything, so one that ends under the glass would lie on it.
#[test]
fn a_cover_whose_tile_is_under_the_glass_stays_and_the_pages_slide() {
    let mut rig = Rig::new(State::Playing, NARROW);
    let under = "home Because you played Rill Album album5";
    // What is pinned stands over it.
    let shelf =
        rig.find("home New in your library strip").rect[1] - rig.find("home Pinned strip").rect[1];
    let (x, y) = rig.place("main");
    rig.runtime().wheel(x, y, -shelf);
    rig.wait(0.5);
    for _ in 0..2 {
        rig.click(under);
        assert_eq!(aloft(&mut rig).len(), 1, "it flies in");
        rig.wait(1.0);
        rig.key(Key::Escape);
        assert_eq!(aloft(&mut rig), Vec::<[f32; 4]>::new());
        assert!(slides(&deck(&mut rig)));
        rig.wait(1.0);
    }
}

#[test]
fn a_cover_whose_tile_is_gone_stays_and_the_pages_slide() {
    let gone = |now: &mut Snapshot| {
        let mut library = (*now.library).clone();
        library.recent = library.recent.iter().skip(6).cloned().collect();
        now.library = Arc::new(library);
    };
    let leave: [&dyn Fn(&mut Rig); 2] = [
        &|rig| rig.engine.change(gone),
        // With the queue beside it the page is narrower, and its tiles are laid out anew.
        &|rig| rig.click("bar queue"),
    ];
    for (way, leave) in leave.into_iter().enumerate() {
        let mut rig = Rig::new(State::Playing, WIDE);
        rig.click(TILE);
        rig.wait(1.0);
        leave(&mut rig);
        rig.wait(1.0);
        rig.click("back");
        assert_eq!(aloft(&mut rig), Vec::<[f32; 4]>::new());
        let film = deck(&mut rig);
        assert!(slides(&film), "way {way}: {film:?}");
    }
}

/// Nothing points at a tile that a key opens, and with reduced motion nothing may move.
#[test]
fn a_cover_only_flies_from_a_pointer_and_where_things_may_move() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.hold("tile Album album1");
    rig.key(Key::Enter);
    assert_eq!(aloft(&mut rig), Vec::<[f32; 4]>::new());
    assert!(slides(&deck(&mut rig)));

    let mut rig = Rig::new(State::Playing, WIDE);
    rig.engine.change(|now| {
        let mut settings = (*now.settings).clone();
        settings.reduce_motion = true;
        now.settings = Arc::new(settings);
    });
    rig.wait(0.1);
    for _ in 0..2 {
        rig.click(TILE);
        assert_eq!(aloft(&mut rig), Vec::<[f32; 4]>::new());
        assert!(!slides(&deck(&mut rig)));
        rig.wait(1.0);
        rig.key(Key::Escape);
        assert_eq!(aloft(&mut rig), Vec::<[f32; 4]>::new());
        assert!(!slides(&deck(&mut rig)));
        rig.wait(1.0);
    }
}

#[test]
fn a_tile_pressed_twice_opens_one_page() {
    let mut rig = Rig::new(State::Playing, WIDE);
    let (x, y) = rig.place(TILE);
    for _ in 0..2 {
        rig.runtime().pointer_move(x, y);
        rig.runtime().pointer_down(x, y);
        rig.runtime().pointer_up(x, y);
    }
    rig.wait(FRAME);
    assert_eq!(aloft(&mut rig).len(), 1);
    rig.wait(1.0);
    rig.key(Key::Escape);
    rig.wait(1.0);
    assert!(rig.has(TILE) && !rig.has("page picture"));
}
