//! The weather in the window.

use std::sync::Arc;
use std::time::Duration;

use rune::Key;
use sung_model::{Season, Setting, Settings, Staged};
use sung_testkit::State;

use crate::rig::{Rig, WIDE};

fn falls(season: Season) -> Rig {
    let mut rig = Rig::new(State::Paused, WIDE);
    rig.runtime().window_focus(true);
    rig.engine.change(|now| {
        Arc::make_mut(&mut now.settings).apply(Setting::Stage(Staged::Season(season)));
    });
    rig.wait(2.0);
    rig
}

/// What falls, if anything does.
fn falling(rig: &mut Rig) -> Option<Season> {
    let mut all = Season::ALL.iter();
    all.find(|one| rig.has(&format!("weather {}", one.name())))
        .copied()
}

fn set(rig: &Rig, change: fn(&mut Settings)) {
    rig.engine
        .change(|now| change(Arc::make_mut(&mut now.settings)));
}

/// How often the window wakes in a second, at 60 pictures a second.
fn wakes(rig: &mut Rig) -> usize {
    let mut count = 0;
    for _ in 0..60 {
        let wake = rig.runtime().next_wake();
        let due = wake.is_some_and(|wake| wake <= Duration::from_millis(20));
        rig.wait(1.0 / 60.0);
        count += usize::from(due);
    }
    count
}

/// It is there on every page and on the page of what plays, thirty times a second and no more,
/// though nothing plays.
#[test]
fn it_falls_thirty_times_a_second() {
    for season in Season::ALL.iter().filter(|one| **one != Season::Off) {
        let mut rig = falls(*season);
        assert!(falling(&mut rig).is_some(), "{season:?}");
        let often = wakes(&mut rig);
        assert!((20..=31).contains(&often), "{season:?}: {often} times");
        rig.key(Key::Function(11));
        rig.wait(1.5);
        assert!(falling(&mut rig).is_some());
    }
}

/// It is off by itself, and then there is nothing of it.
#[test]
fn nobody_pays_for_what_is_off() {
    let mut rig = falls(Season::Off);
    assert!(falling(&mut rig).is_none());
    rig.wait(6.0);
    assert_eq!(rig.runtime().next_wake(), None);
}

/// It rests on a battery that is to be spared, and goes on when the plug is back or nobody wants to
/// save power any more.
#[test]
fn it_rests_on_battery() {
    let mut rig = falls(Season::Snow);
    rig.engine.unplug(true);
    rig.wait(0.5);
    assert!(wakes(&mut rig) > 20, "nobody wants to save power");
    set(&rig, |now| now.desk.save_power = true);
    rig.wait(0.5);
    assert!(falling(&mut rig).is_some(), "what fell stays where it is");
    assert!(wakes(&mut rig) <= 1);
    rig.engine.unplug(false);
    rig.wait(2.5);
    assert!(wakes(&mut rig) > 20);
}

/// It rests while another window is used, and while nobody can see this one.
#[test]
fn it_rests_while_nobody_looks() {
    let mut rig = falls(Season::Snow);
    rig.runtime().set_live_visible(false);
    rig.wait(0.5);
    assert_eq!(wakes(&mut rig), 0);
    rig.runtime().set_live_visible(true);
    rig.wait(0.5);
    assert!(wakes(&mut rig) > 20);
    rig.runtime().window_focus(false);
    rig.wait(0.5);
    assert_eq!(wakes(&mut rig), 0);
    assert!(falling(&mut rig).is_some());
}

/// Who asked for less movement has none of it.
#[test]
fn it_is_not_there_without_movement() {
    let mut rig = falls(Season::Leaves);
    set(&rig, |now| now.reduce_motion = true);
    rig.wait(0.5);
    assert!(falling(&mut rig).is_none());
    assert_eq!(rig.runtime().next_wake(), None);
}

/// The calendar has another weather on the other half of the world, and takes over from one that
/// was chosen by its name.
#[test]
fn the_calendar_says_what_falls() {
    let mut rig = falls(Season::Calendar);
    let here = falling(&mut rig).unwrap();
    rig.engine.go_south(true);
    rig.wait(0.5);
    let there = falling(&mut rig).unwrap();
    assert_ne!(here, there);
    for one in [Season::Leaves, Season::Snow] {
        rig.engine.change(|now| {
            Arc::make_mut(&mut now.settings).apply(Setting::Stage(Staged::Season(one)));
        });
        rig.wait(0.5);
        assert_eq!(falling(&mut rig), Some(one));
        set(&rig, |now| now.stage.season = Season::Calendar);
        rig.wait(0.5);
        assert_eq!(falling(&mut rig), Some(there));
    }
}
