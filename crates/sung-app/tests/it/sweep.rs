//! The light that runs through the letters of the line that is sung.

use std::time::Duration;

use sung_model::{Find, LightUp, Setting, Settings};

use crate::lyrics::at;
use crate::rig::{FRAME, NARROW, Rig, WIDE};

/// When a line with seven words begins, each of which is sung for 600 ms.
const LINE: f64 = 84.0;

fn change(rig: &mut Rig, set: impl Fn(&mut Settings)) {
    rig.engine.change(|now| {
        let mut settings = (*now.settings).clone();
        set(&mut settings);
        now.settings = settings.into();
    });
    rig.wait(0.5);
}

/// How many pictures are asked for in a second.
fn pictures(rig: &mut Rig) -> usize {
    let mut count = 0;
    for _ in 0..60 {
        let wake = rig.runtime().next_wake();
        let due = wake.is_some_and(|wake| wake <= Duration::from_millis(20));
        rig.wait(FRAME);
        count += usize::from(due);
    }
    count
}

/// While a line is sung the light goes on with every picture of a usual screen, and no view is
/// built for it.
#[test]
fn a_line_that_is_sung_builds_nothing() {
    for name in [
        "lyrics-by-letter",
        "lyrics-by-letter-full",
        "words-by-letter",
    ] {
        for screen in [WIDE, NARROW] {
            let built = |light: LightUp| {
                let mut rig = Rig::named(name, screen);
                change(&mut rig, |now| now.finds.looks.light_up = light);
                at(&mut rig, LINE + 0.4, 1.0);
                rig.wait(1.2);
                let before = rig.runtime().present_view_commits();
                for _ in 0..30 {
                    rig.wait(FRAME);
                }
                rig.runtime().present_view_commits() - before
            };
            // What else is on the page may be built meanwhile, but not once more for the light.
            let (with, without) = (built(LightUp::Letters), built(LightUp::Lines));
            assert!(with <= without, "{name}: {with} and {without}");
        }
    }
}

/// Nothing goes on where nothing is to move: in a pause, for who wants less movement, on a battery
/// that is spared and for who has turned it off.
#[test]
fn it_rests_where_nothing_is_to_move() {
    let mut rig = Rig::named("lyrics-by-letter", WIDE);
    at(&mut rig, LINE + 0.4, 1.0);
    rig.wait(0.5);
    let moves = pictures(&mut rig);
    assert!(moves >= 50, "{moves} pictures");
    // The window goes away, comes back, and the music is paused: nothing asks for a picture.
    rig.runtime().set_live_visible(false);
    rig.wait(1.5);
    assert_eq!(rig.runtime().next_wake(), None, "hidden");
    rig.runtime().set_live_visible(true);
    at(&mut rig, LINE + 0.4, 1.0);
    assert!(pictures(&mut rig) >= 50, "seen again");
    at(&mut rig, LINE + 0.4, 0.0);
    rig.wait(5.0);
    let is_at_rest = (0..50).any(|_| {
        std::thread::park_timeout(Duration::from_millis(10));
        rig.wait(0.5);
        rig.runtime().next_wake().is_none()
    });
    assert!(is_at_rest, "paused");
    let count = |set: fn(&mut Settings)| {
        let mut rig = Rig::named("lyrics-by-letter", WIDE);
        change(&mut rig, set);
        // The covers are drawn on threads of their own, and each is a picture when it comes.
        while rig.engine.drawing() > 0 {
            rig.wait(0.1);
        }
        rig.wait(1.0);
        at(&mut rig, LINE + 0.4, 1.0);
        rig.wait(1.0);
        pictures(&mut rig)
    };
    let lines = count(|now| now.apply(Setting::Finds(Find::LightUp(LightUp::Lines))));
    assert!(lines < 20, "{lines} pictures for a whole line");
    // For who wants less movement one word after the other is lit, and nothing runs through them.
    let words = count(|now| now.apply(Setting::Finds(Find::LightUp(LightUp::Words))));
    let still = count(|now| now.reduce_motion = true);
    assert!(still <= words, "{still} and {words}");
}
