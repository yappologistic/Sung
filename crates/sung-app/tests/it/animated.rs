//! Covers that move.

use std::sync::Arc;

use sung_model::{Command, Frame, Moving, MovingChoice, Setting, Settings, Status};
use sung_testkit::State;

use crate::rig::{NARROW, Rig, WIDE};

/// How often the film is asked for its picture in a second.
fn asked(rig: &mut Rig) -> u64 {
    let before = rig.engine.filmed();
    rig.wait(1.0);
    rig.engine.filmed() - before
}

fn moving(rig: &Rig, moving: Moving) {
    rig.engine
        .change(|now| Arc::make_mut(&mut now.player).moving = moving);
}

/// Reading a film costs something, so it is asked for only where it is seen.
#[test]
fn it_moves_only_while_it_is_seen() {
    let mut rig = Rig::new(State::Moving, NARROW);
    assert_eq!(asked(&mut rig), 0, "the page is not open");
    rig.click("player song");
    rig.wait(1.0);
    assert!(rig.has("moving cover"));
    assert!((50..=70).contains(&asked(&mut rig)));
    // A screenful of words is over it.
    rig.click("faces/1");
    rig.wait(1.0);
    assert_eq!(asked(&mut rig), 0, "the cover is not there");
    rig.click("faces/0");
    rig.wait(1.0);
    rig.engine
        .change(|now| Arc::make_mut(&mut now.player).status = Status::Paused);
    rig.wait(0.5);
    assert_eq!(asked(&mut rig), 0, "nothing plays");
    assert!(rig.has("moving cover"), "it stops where it is");
}

/// The cover that stands still is there in every case but one, and is never taken away for a film
/// that is not there.
#[test]
fn it_goes_when_there_is_none() {
    for none in [
        Moving::None,
        Moving::Looking,
        Moving::Declined,
        Moving::Broken,
    ] {
        let mut rig = Rig::named("film", WIDE);
        assert!(rig.has("moving cover") && rig.has("page cover"));
        moving(&rig, none);
        rig.wait(0.5);
        assert!(
            !rig.has("moving cover") && rig.has("page cover"),
            "{none:?}"
        );
        // Online it is looked for from the first time it is asked for, and not before.
        assert_eq!(asked(&mut rig) > 0, none == Moving::Looking, "{none:?}");
    }
    let mut rig = Rig::new(State::Moving, NARROW);
    moving(&rig, Moving::Looking);
    assert_eq!(asked(&mut rig), 0, "nobody sees the cover");
    let off: [fn(&mut Settings); 2] = [
        |settings| settings.moving_covers = false,
        |settings| settings.reduce_motion = true,
    ];
    for change in off {
        let mut rig = Rig::named("film", WIDE);
        rig.engine
            .change(|now| change(Arc::make_mut(&mut now.settings)));
        rig.wait(0.5);
        assert!(!rig.has("moving cover"));
        assert_eq!(asked(&mut rig), 0);
    }
}

/// The next song does not begin with the film of the last one.
#[test]
fn another_song_has_another_film() {
    let mut rig = Rig::named("film", WIDE);
    rig.engine.change(|now| {
        let next = now.queue.items.last().map(|item| item.track.clone());
        let player = Arc::make_mut(&mut now.player);
        player.track = next;
        player.moving = Moving::Looking;
    });
    rig.wait(0.1);
    assert!(!rig.has("moving cover"));
}

/// A picture whose size is a lie is not shown.
#[test]
fn a_broken_picture_is_left_out() {
    for (width, height, bytes) in [(0, 0, 0), (100, 100, 7), (u32::MAX, u32::MAX, 16)] {
        let mut rig = Rig::new(State::Moving, WIDE);
        rig.engine.shows(Frame {
            number: 1,
            width,
            height,
            pixels: vec![0; bytes].into(),
        });
        rig.click("player song");
        rig.wait(1.0);
        assert!(!rig.has("moving cover") && rig.has("page cover"));
    }
}

#[test]
fn what_moves_it_is_chosen_in_the_menu() {
    let mut rig = Rig::named("film-menu", WIDE);
    let track = rig.engine.now().player.track.clone().unwrap();
    let said = |rig: &mut Rig, line: &str| rig.find(line).label.unwrap();
    assert_eq!(said(&mut rig, "film found"), "Automatic, Apple Music");
    // A screen reader is told that one of them is in force.
    assert_eq!(rig.find("film still").role, "menuitemradio");
    rig.asked();
    rig.click("film still");
    let still = Command::MoveCover(Arc::clone(&track), MovingChoice::Still);
    assert_eq!(rig.asked(), [still]);
    moving(&rig, Moving::Declined);
    rig.wait(0.5);
    rig.click("playing more");
    rig.wait(0.5);
    rig.click("menu view");
    rig.wait(0.5);
    assert_eq!(said(&mut rig, "menu film"), "Moving cover, Off");
    rig.click("menu film");
    rig.wait(0.5);
    rig.click("film found");
    assert_eq!(
        rig.asked(),
        [Command::MoveCover(track, MovingChoice::Found)]
    );
}

/// Who lets no cover move is not asked about single ones.
#[test]
fn it_can_be_turned_off_for_all() {
    let mut rig = Rig::named("settings", WIDE);
    rig.asked();
    let (x, y) = rig.place("set Theme/0");
    for _ in 0..10 {
        if rig.find("set Moving covers").rect[1] < 500.0 {
            break;
        }
        rig.runtime().wheel(x, y, -200.0);
        rig.wait(0.3);
    }
    rig.click("set Moving covers");
    assert_eq!(rig.asked(), [Command::Set(Setting::MovingCovers(false))]);
}
