//! What moves, and that nothing does when nothing changes.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rune::{ElementInfo, Key};
use sung_model::{Appearance, Clock, Command, Queue, QueueItem, Snapshot};
use sung_testkit::State;

use crate::rig::{FRAME, NARROW, Rig, Screen, WIDE};
use crate::scenes::{SCENES, Scene, Step, act};

/// Nothing moves and nothing has asked to be woken.
fn at_rest(rig: &mut Rig) -> Result<(), String> {
    let runtime = rig.runtime();
    let before = runtime.present_view_commits();
    let (moving, wake) = (runtime.animating(), runtime.next_wake());
    for _ in 0..30 {
        runtime.frame(FRAME);
    }
    let built = runtime.present_view_commits() - before;
    if moving || wake.is_some() || built > 0 {
        return Err(format!(
            "moving {moving}, wakes in {wake:?}, built {built} times"
        ));
    }
    Ok(())
}

#[test]
fn a_window_that_is_paused_draws_nothing() {
    for name in [
        "home-paused",
        "home-idle",
        "playing-tucked",
        "home-empty",
        "home-offline",
    ] {
        for screen in [WIDE, NARROW] {
            let mut rig = Rig::named(name, screen);
            // Covers arrive when they arrive.
            settle(&mut rig);
            if let Err(why) = at_rest(&mut rig) {
                panic!("{name} at {:?}: {why}", screen.size);
            }
        }
    }
}

fn settle(rig: &mut Rig) {
    for _ in 0..8 {
        std::thread::park_timeout(Duration::from_millis(20));
        rig.wait(0.5);
    }
}

fn play(now: &mut Snapshot, at: Duration) {
    let mut player = (*now.player).clone();
    player.clock = Clock {
        at,
        taken: Instant::now(),
        rate: 1.0,
    };
    now.player = Arc::new(player);
}

#[test]
fn a_playing_song_moves_the_handle_without_building_the_view() {
    let mut rig = Rig::new(State::Playing, WIDE);
    settle(&mut rig);
    rig.engine.change(|now| play(now, Duration::from_secs(85)));
    rig.wait(0.2);
    let runtime = rig.runtime();
    let before = runtime.present_view_commits();
    let wake = runtime.next_wake().unwrap();
    assert!(wake >= Duration::from_millis(40), "it wakes after {wake:?}");
    rig.wait(2.0);
    assert_eq!(rig.runtime().present_view_commits(), before);
    assert!(!rig.runtime().animating());
}

/// The handle and the lines of the lyrics have nobody to move for. The sound is not made here.
#[test]
fn a_playing_song_wakes_no_hidden_window() {
    for name in ["home", "lyrics", "playing", "ring"] {
        let mut rig = Rig::named(name, WIDE);
        settle(&mut rig);
        rig.engine.change(|now| play(now, Duration::from_secs(85)));
        rig.wait(0.2);
        let runtime = rig.runtime();
        assert!(runtime.next_wake().is_some(), "{name}, seen");
        runtime.set_live_visible(false);
        // The wake that was asked for before still comes: the next word may be a second away.
        rig.wait(1.5);
        assert_eq!(rig.runtime().next_wake(), None, "{name}, hidden");
        rig.runtime().set_live_visible(true);
        rig.wait(0.1);
        assert!(rig.runtime().next_wake().is_some(), "{name}, seen again");
    }
}

#[test]
fn reduced_motion_moves_nothing_from_its_place() {
    let scene = SCENES.iter().find(|scene| scene.name == "home").unwrap();
    let mut rig = Rig::scene(
        &Scene {
            set: |settings| settings.reduce_motion = true,
            ..*scene
        },
        WIDE,
    );
    for (press, name) in [("bar queue", "side"), ("player song", "now playing")] {
        rig.click(press);
        rig.wait(FRAME);
        // It fades, where it is.
        let first = rig.find(name);
        assert!((0.01..0.9).contains(&first.opacity), "{}", first.opacity);
        rig.wait(0.6);
        let last = rig.find(name);
        assert_eq!(first.rect, last.rect, "{name}");
        assert!(last.opacity > 0.99);
    }
}

/// A scene as it is before its last step that asks for something, and that step.
fn before_the_last(scene: &Scene, screen: Screen) -> Option<(Rig, Step)> {
    let last = scene.steps.iter().rposition(|step| {
        let asks = matches!(step, Step::Click(_) | Step::Menu(_) | Step::Ctrl(_));
        asks || matches!(step, Step::Press(_))
    })?;
    let before = Scene {
        steps: &scene.steps[..last],
        ..*scene
    };
    Some((Rig::scene(&before, screen), scene.steps[last]))
}

/// Does what the last step of a scene says and what Escape undoes, and names whatever takes more
/// than one frame to get somewhere. What is laid out anew once is no movement.
fn wanderers(scene: &Scene, screen: Screen, still: bool) -> Vec<String> {
    let Some((mut rig, last)) = before_the_last(scene, screen) else {
        return Vec::new();
    };
    rig.engine.change(|now| {
        let mut settings = (*now.settings).clone();
        settings.reduce_motion = still;
        now.settings = settings.into();
    });
    rig.rest(0.5);
    let mut found = Vec::new();
    for back in [false, true] {
        let mut before = places(&mut rig);
        if back {
            rig.runtime().key(rune::KeyEvent {
                key: Key::Escape,
                mods: rune::Mods::default(),
            });
        } else {
            act(rig.runtime(), last).unwrap();
        }
        let mut steps: HashMap<String, usize> = HashMap::new();
        for _ in 0..15 {
            rig.runtime().frame(FRAME);
            let now = places(&mut rig);
            for (path, rect) in &now {
                let moved = before
                    .get(path)
                    .is_some_and(|old| old.iter().zip(rect).any(|(a, b)| (a - b).abs() > 0.5));
                if moved {
                    *steps.entry(path.clone()).or_default() += 1;
                }
            }
            before = now;
        }
        let way = if back { "back" } else { "there" };
        found.extend(
            steps
                .into_iter()
                .filter(|(_, frames)| *frames > 3)
                .map(|(path, frames)| format!("{} {way}: {path}, {frames} frames", scene.name)),
        );
    }
    found
}

/// Where everything is that can be seen, also what is leaving.
fn places(rig: &mut Rig) -> HashMap<String, [f32; 4]> {
    let mut all = rig.runtime().elements();
    all.retain(|element| element.opacity > 0.02 && !element.path.is_empty());
    all.into_iter()
        .map(|element| (element.path, element.rect))
        .collect()
}

/// What is on its way out while the same is there in the same part of the window, though it was all
/// there before: it is read twice, one a little beside the other. One page in place of another
/// begins with the step itself, so whatever does that is left out.
fn doubles(scene: &Scene, screen: Screen) -> Vec<String> {
    /// In frames: when a step has been answered, how long is watched, and how often. What leaves
    /// is seen for twelve or more.
    const ANSWERED: usize = 3;
    const WATCHED: usize = 40;
    const EACH: usize = 3;
    /// The names of all that holds it. A cover may be there twice, on a page and in the bar.
    fn part(one: &ElementInfo) -> impl Iterator<Item = &str> {
        one.path.split('/').filter(|name| !name.starts_with('#'))
    }
    let Some((mut rig, last)) = before_the_last(scene, screen) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for back in [false, true] {
        if back {
            rig.key(Key::Escape);
        } else {
            act(rig.runtime(), last).unwrap();
        }
        // With the step itself.
        let mut taken = HashSet::new();
        for frame in 0..WATCHED {
            rig.runtime().frame(FRAME);
            if frame >= ANSWERED && frame % EACH != 0 {
                continue;
            }
            let mut all = rig.runtime().elements();
            all.retain(|element| element.opacity > 0.02 && element.key.is_some());
            let (leaving, there): (Vec<_>, Vec<_>) = all.into_iter().partition(|one| one.exiting);
            for one in leaving {
                if !there.iter().any(|other| part(other).eq(part(&one))) {
                    continue;
                }
                let key = one.key.unwrap();
                if taken.insert(key.clone()) && frame >= ANSWERED {
                    let way = if back { "back" } else { "there" };
                    found.push(format!("{} {way}: {key}, frame {frame}", scene.name));
                }
            }
        }
    }
    found
}

/// Looks at one of the [`PARTS`] of what opens, so the parts can run side by side.
fn nothing(does: fn(&Scene, Screen) -> Vec<String>, screen: Screen, part: usize) {
    // One scene for each last step: what it opens is the same wherever it is pressed.
    let mut steps = HashSet::new();
    let mut scenes: Vec<&Scene> = SCENES.iter().collect();
    scenes.retain(|scene| steps.insert(format!("{:?}", scene.steps.last())));
    let found: Vec<String> = scenes
        .iter()
        .skip(part)
        .step_by(PARTS)
        .flat_map(|scene| does(scene, screen))
        .collect();
    assert!(found.is_empty(), "{:#?}", &found[..found.len().min(40)]);
}

/// With reduced motion.
fn wanders(scene: &Scene, screen: Screen) -> Vec<String> {
    wanderers(scene, screen, true)
}

const PARTS: usize = 4;

macro_rules! whatever_opens {
    ($($(#[$says:meta])* $name:ident: $does:expr, $screen:expr;)*) => {$(
        $(#[$says])*
        mod $name {
            #[test]
            fn first() {
                super::nothing($does, $screen, 0);
            }
            #[test]
            fn second() {
                super::nothing($does, $screen, 1);
            }
            #[test]
            fn third() {
                super::nothing($does, $screen, 2);
            }
            #[test]
            fn fourth() {
                super::nothing($does, $screen, 3);
            }
        }
    )*};
}

whatever_opens! {
    /// What opens and closes does so in place.
    in_place_when_wide: super::wanders, super::WIDE;
    in_place_when_narrow: super::wanders, super::NARROW;
    /// And it is there once.
    once_when_wide: super::doubles, super::WIDE;
    once_when_narrow: super::doubles, super::NARROW;
}

/// The other tests would pass for ever if they could not see that something moves.
#[test]
fn what_wanders_is_seen() {
    let page = SCENES.iter().find(|scene| scene.name == "film").unwrap();
    for screen in [WIDE, NARROW] {
        assert_ne!(wanderers(page, screen, false), Vec::<String>::new());
    }
}

#[test]
fn a_pane_turns_round_from_where_it_is() {
    let mut rig = Rig::new(State::Playing, WIDE);
    let rest = rig.find("main").rect[2];
    rig.click("bar queue");
    rig.wait(0.1);
    let half = rig.find("main").rect[2];
    assert!(half < rest - 20.0, "{half} of {rest}");
    rig.click("bar queue");
    let after = rig.find("main").rect[2];
    // One frame later it is near where it was, not at either end.
    assert!((after - half).abs() < 60.0, "{half} jumped to {after}");
    rig.wait(0.8);
    assert!((rig.find("main").rect[2] - rest).abs() < 0.5);
}

#[test]
fn the_words_follow_the_song() {
    let mut rig = Rig::named("lyrics", WIDE);
    let middle = |rig: &mut Rig, line: usize| {
        let [_, y, _, h] = rig.find(&format!("lyric {line}")).rect;
        let [_, top, _, high] = rig.find("side").rect;
        (y + h * 0.5 - top) / high
    };
    // Lines are nine seconds apart and begin at twelve.
    for line in [8, 14, 11] {
        let at = Duration::from_secs(12 + 9 * u64::try_from(line).unwrap() + 1);
        rig.engine.change(|now| {
            play(now, at);
            let mut player = (*now.player).clone();
            player.clock.rate = 0.0;
            now.player = Arc::new(player);
        });
        rig.wait(1.0);
        let at = middle(&mut rig, line);
        assert!((0.3..0.7).contains(&at), "line {line} is at {at}");
    }
}

/// Everything with this key, also what is leaving.
fn all(rig: &mut Rig, name: &str) -> Vec<ElementInfo> {
    let mut all = rig.runtime().elements();
    all.retain(|element| element.key.as_deref() == Some(name));
    all
}

/// The horizontal place and the opacity of the pages on screen, by their number, per frame.
fn pages(rig: &mut Rig, frames: usize) -> Vec<Vec<(String, f32, f32)>> {
    let film = (0..frames).map(|_| {
        let mut shown = rig.runtime().elements();
        shown.retain(|element| {
            let key = element.key.as_deref().unwrap_or_default();
            key.starts_with("visit ")
        });
        rig.wait(FRAME);
        shown
            .into_iter()
            .map(|page| (page.key.unwrap(), page.rect[0], page.opacity))
            .collect()
    });
    film.collect()
}

/// The window never blinks: whatever is in place of the old page is there from the first frame, and
/// the old one fades over it with its ground.
#[test]
fn a_new_page_is_whole_at_once_under_the_old_one() {
    for (press, old, new) in [
        ("rail Library", "deck Home", "deck Library"),
        ("home New in your library all", "visit 0", "visit "),
    ] {
        let mut rig = Rig::new(State::Playing, WIDE);
        rig.wait(0.5);
        rig.click(press);
        let mut halfway = 0;
        for frame in 0..30 {
            let share = |rig: &mut Rig, name: &str| {
                let mut shown = rig.runtime().elements().into_iter();
                let found = shown.find(|el| {
                    // The new page is the one that is not the old one, whatever its number.
                    let key = el.key.as_deref().unwrap_or_default();
                    key.starts_with(name) && (key == old) == (name == old)
                });
                found.map_or(0.0, |el| el.opacity)
            };
            let (was, is) = (share(&mut rig, old), share(&mut rig, new));
            assert!(is > 0.99, "{new} has {is} in frame {frame}");
            assert!(frame < 12 || was < 0.05, "{old} has {was} in frame {frame}");
            halfway += usize::from((0.1..0.9).contains(&was));
            rig.wait(FRAME);
        }
        assert!(halfway >= 2, "it is a cut");
        assert!(all(&mut rig, old).is_empty());
    }
}

#[test]
fn a_page_comes_from_the_right_and_goes_back_there() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.wait(0.5);
    let rest = pages(&mut rig, 1)[0][0].1;
    rig.click("home New in your library all");
    let there = pages(&mut rig, 40);
    let page = |frame: &Vec<(String, f32, f32)>, home: bool| {
        let mut pages = frame.iter();
        pages.find(|page| (page.0 == "visit 0") == home).cloned()
    };
    let new = |frame: &Vec<(String, f32, f32)>| page(frame, false).unwrap();
    let (first, last) = (new(&there[0]), new(there.last().unwrap()));
    assert!(first.1 > rest + 30.0, "{first:?} starts at {rest}");
    assert!((last.1 - rest).abs() < 0.5 && last.2 > 0.99, "{last:?}");
    // The one before it goes on the same way, to the left.
    let old = there.iter().rfind(|frame| frame.len() == 2);
    assert!(page(old.unwrap(), true).unwrap().1 < rest - 5.0, "{old:?}");
    rig.key(Key::Escape);
    let back = pages(&mut rig, 40);
    let start = page(&back[0], true).unwrap();
    assert!(start.1 < rest - 30.0, "{start:?} starts at {rest}");
    let end = page(back.last().unwrap(), true).unwrap();
    assert!((end.1 - rest).abs() < 0.5, "{end:?}");
}

#[test]
fn a_page_turns_round_from_where_it_is() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.click("home New in your library all");
    rig.wait(0.05);
    let deck = |rig: &mut Rig| all(rig, "deck Home")[0].rect[0];
    let before = deck(&mut rig);
    rig.key(Key::Escape);
    let after = deck(&mut rig);
    assert!((after - before).abs() < 30.0, "{before} jumped to {after}");
}

#[test]
fn the_cover_flies_between_the_bar_and_the_page() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.wait(0.5);
    let small = rig.find("bar cover").rect;
    rig.click("player song");
    let first = rig.find("page cover");
    assert!(first.flying);
    let near = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 80.0);
    assert!(near(first.rect, small), "{:?} from {small:?}", first.rect);
    // The words and the glass come with the page, which nothing shows through.
    let mut widths = Vec::new();
    for _ in 0..20 {
        assert!(rig.find("now playing").opacity > 0.999);
        widths.push(rig.find("page cover").rect[2]);
        rig.wait(FRAME);
    }
    assert!(widths.is_sorted_by(|a, b| *a <= b + 8.0), "{widths:?}");
    rig.wait(1.0);
    let large = rig.find("page cover");
    assert!(!large.flying && large.rect[2] > 300.0);
    rig.key(Key::Escape);
    let first = rig.find("bar cover");
    assert!(
        first.flying && near(first.rect, large.rect),
        "{:?}",
        first.rect
    );
    rig.wait(1.0);
    assert_eq!(rig.find("bar cover").rect, small);
}

#[test]
fn the_page_can_be_sent_back_halfway_and_is_never_seen_through() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.click("player song");
    rig.wait(0.1);
    let y = rig.find("now playing").rect[1];
    assert!((50.0..700.0).contains(&y), "it is at {y}");
    rig.key(Key::Escape);
    let after = all(&mut rig, "now playing")[0].rect[1];
    assert!((after - y).abs() < 60.0, "{y} jumped to {after}");
    for _ in 0..60 {
        for page in all(&mut rig, "now playing") {
            assert!(
                page.opacity > 0.99 || page.rect[1] > 700.0,
                "{} at {:?}",
                page.opacity,
                page.rect
            );
        }
        rig.wait(FRAME);
    }
    assert!(all(&mut rig, "now playing").is_empty());
}

#[test]
fn the_words_do_not_scroll_while_the_page_rises() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.engine.change(|now| {
        play(now, Duration::from_secs(120));
        let mut player = (*now.player).clone();
        player.clock.rate = 0.0;
        now.player = Arc::new(player);
    });
    rig.wait(0.5);
    rig.click("player song");
    let mut at = Vec::new();
    for _ in 0..40 {
        let page = rig.find("now playing").rect[1];
        at.push(rig.find("page lyric 12").rect[1] - page);
        rig.wait(FRAME);
    }
    let (low, high) = at.iter().fold((f32::MAX, f32::MIN), |(low, high), y| {
        (low.min(*y), high.max(*y))
    });
    assert!(high - low < 1.5, "{at:?}");
}

#[test]
fn another_song_takes_the_place_of_the_last_one() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.wait(0.5);
    let song = |rig: &mut Rig| {
        let keys = rig.keys();
        let mut keys = keys.into_iter();
        keys.find(|key| key.starts_with("bar words ")).unwrap()
    };
    let old = song(&mut rig);
    let play = rig.find("bar play").rect;
    rig.engine.change(|now| {
        let mut queue = (*now.queue).clone();
        queue.current = Some(3);
        let mut player = (*now.player).clone();
        player.track = Some(Arc::clone(&queue.items[3].track));
        now.queue = Arc::new(queue);
        now.player = Arc::new(player);
    });
    rig.wait(2.0 * FRAME);
    let new = song(&mut rig);
    assert_ne!(old, new);
    let share = |rig: &mut Rig, key: &str| all(rig, key).first().map_or(0.0, |el| el.opacity);
    let mut halfway = 0;
    for _ in 0..20 {
        let (old, new) = (share(&mut rig, &old), share(&mut rig, &new));
        assert!(old.min(new) < 0.3, "{old} of one and {new} of the other");
        halfway += usize::from((0.1..0.9).contains(&old) || (0.1..0.9).contains(&new));
        // What stands beside the words stays there.
        assert_eq!(rig.find("bar play").rect, play);
        rig.wait(FRAME);
    }
    assert!(halfway >= 3, "it is a cut");
}

/// The rows of the queue change as `with` says. Returns where row `key` is in each frame.
fn requeue(rig: &mut Rig, key: u64, with: impl FnOnce(&mut Vec<QueueItem>)) -> Vec<f32> {
    rig.engine.change(|now| {
        let mut queue = (*now.queue).clone();
        let mut items = queue.items.to_vec();
        with(&mut items);
        queue.items = items.into();
        now.queue = Arc::new(queue);
    });
    let name = format!("queue {key}");
    let film = (0..60).map(|_| {
        let y = rig.find(&name).rect[1];
        rig.wait(FRAME);
        y
    });
    film.collect()
}

/// It gets from one end to the other through places in between, and no step is a jump.
fn slides(film: &[f32], by: f32) {
    let (first, last) = (film[0], film[film.len() - 1]);
    assert!((last - first - by).abs() < 1.0, "{film:?}");
    for pair in film.windows(2) {
        assert!((pair[1] - pair[0]).abs() < by.abs() * 0.45, "{film:?}");
    }
}

#[test]
fn the_rows_of_the_queue_make_room_and_close_up() {
    let mut rig = Rig::named("queue", WIDE);
    let row = rig.find("queue 7").rect[3];
    let mut gone = None;
    let film = requeue(&mut rig, 7, |items| gone = Some(items.remove(5)));
    slides(&film, -row);
    let film = requeue(&mut rig, 7, |items| items.insert(5, gone.unwrap()));
    slides(&film, row);
}

#[test]
fn a_dragged_row_stays_under_the_pointer_and_the_others_step_aside() {
    let mut rig = Rig::named("queue", WIDE);
    let (x, y) = rig.place("queue 6/grip");
    let [_, from, _, row] = rig.find("queue 6").rect;
    let beside = rig.find("queue 5").rect[1];
    rig.runtime().pointer_move(x, y);
    rig.runtime().pointer_down(x, y);
    rig.wait(FRAME);
    rig.runtime().pointer_move(x, y - row * 0.7);
    rig.wait(2.0 * FRAME);
    let held = rig.find("queue 6").rect[1];
    assert!((held - from + row * 0.7).abs() < 1.0, "{held} from {from}");
    // The one it passes is on its way, and then there.
    let halfway = rig.find("queue 5").rect[1];
    assert!(
        halfway > beside && halfway < beside + row - 1.0,
        "{halfway}"
    );
    rig.wait(0.6);
    assert!((rig.find("queue 5").rect[1] - beside - row).abs() < 1.0);
    // Let go, it goes to its new place and stays there, before and after the engine has moved it.
    rig.runtime().pointer_up(x, y - row * 0.7);
    rig.wait(2.0 * FRAME);
    let film = requeue(&mut rig, 6, |items| {
        let at = items.iter().position(|item| item.key == 6).unwrap();
        items.swap(at, at - 1);
    });
    let steps = film.windows(2).map(|pair| (pair[1] - pair[0]).abs());
    assert!(steps.fold(0.0, f32::max) < row * 0.2, "{film:?}");
    assert!((film[59] - beside).abs() < 1.0, "{film:?}");
}

/// A song ends, or one is added or taken out, while the pointer holds a row and lies still.
#[test]
fn a_held_row_stays_under_the_pointer_when_the_queue_changes() {
    let changes: [fn(&mut Queue); 4] = [
        |queue| {
            queue.items = queue.items[1..].into();
            queue.current = queue.current.and_then(|at| at.checked_sub(1));
        },
        |queue| {
            let mut items = queue.items.to_vec();
            items.remove(3);
            queue.items = items.into();
        },
        |queue| {
            let mut items = queue.items.to_vec();
            let added = items.pop().unwrap();
            items.insert(2, added);
            queue.items = items.into();
        },
        |queue| queue.current = queue.current.map(|at| at + 1),
    ];
    for (nth, change) in changes.into_iter().enumerate() {
        let mut rig = Rig::named("queue", WIDE);
        let (x, y) = rig.place("queue 6/grip");
        let row = rig.find("queue 6").rect[3];
        rig.runtime().pointer_move(x, y);
        rig.runtime().pointer_down(x, y);
        rig.wait(FRAME);
        rig.runtime().pointer_move(x, y + row * 0.7);
        rig.wait(0.6);
        let held = rig.find("queue 6").rect[1];
        rig.engine.change(|now| {
            let mut queue = (*now.queue).clone();
            change(&mut queue);
            now.queue = Arc::new(queue);
        });
        let film: Vec<f32> = (0..40)
            .map(|_| {
                rig.wait(FRAME);
                rig.find("queue 6").rect[1] - held
            })
            .collect();
        assert!(
            film.iter().all(|off| off.abs() < 1.0),
            "change {nth}: {film:?}"
        );
        // It goes on with the pointer from there, and lands where it is seen.
        rig.runtime().pointer_move(x, y + row * 1.2);
        rig.wait(0.6);
        let on = rig.find("queue 6").rect[1];
        assert!((on - held - row * 0.5).abs() < 1.0, "{on} from {held}");
        rig.runtime().pointer_up(x, y + row * 1.2);
        rig.wait(FRAME);
        let queue = Arc::clone(&rig.engine.now().queue);
        let at = queue.items.iter().position(|item| item.key == 6);
        let moved = (at != Some(6)).then_some(Command::MoveItem { key: 6, to: 6 });
        let asked = rig.asked();
        assert_eq!(asked, Vec::from_iter(moved), "change {nth}");
    }
}

#[test]
fn a_row_that_the_engine_does_not_move_goes_back() {
    let mut rig = Rig::named("queue", WIDE);
    let (x, y) = rig.place("queue 6/grip");
    let [_, from, _, row] = rig.find("queue 6").rect;
    rig.runtime().pointer_move(x, y);
    rig.runtime().pointer_down(x, y);
    rig.wait(FRAME);
    rig.runtime().pointer_move(x, y - row);
    rig.wait(FRAME);
    rig.runtime().pointer_up(x, y - row);
    rig.wait(0.2);
    assert!((rig.find("queue 6").rect[1] - from + row).abs() < 8.0);
    let film: Vec<f32> = (0..100)
        .map(|_| {
            rig.wait(FRAME);
            rig.find("queue 6").rect[1]
        })
        .collect();
    assert!((film[99] - from).abs() < 0.5);
    let steps = film.windows(2).map(|pair| (pair[1] - pair[0]).abs());
    assert!(steps.fold(0.0, f32::max) < row * 0.45, "{film:?}");
}

#[test]
fn the_bar_and_the_side_pane_keep_their_distance_all_the_way() {
    let mut rig = Rig::named("queue", WIDE);
    rig.wait(0.5);
    let end = |[x, _, w, _]: [f32; 4]| x + w;
    let gap = rig.find("side").rect[0] - end(rig.find("player").rect);
    for press in ["close side", "bar queue"] {
        rig.click(press);
        for frame in 0..40 {
            let bar = end(rig.find("player").rect);
            if let Some(side) = all(&mut rig, "side").first() {
                let now = side.rect[0] - bar;
                // The pane goes its own width, and the bar the gutter beside it as well.
                assert!(
                    (now - gap).abs() < 9.0,
                    "{now}, not {gap}, in frame {frame}"
                );
            }
            // The buttons that are not uncovered yet do not stand on the pane.
            let mut controls = rig.elements();
            controls.retain(|el| el.label.as_deref() == Some("Player"));
            let controls = end(controls[0].rect);
            assert!((controls - bar).abs() < 1.5, "{controls} and {bar}");
            rig.wait(FRAME);
        }
    }
}

#[test]
fn a_tab_comes_up_and_the_last_one_is_gone_at_once() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.click("rail Library");
    rig.wait(0.6);
    rig.click("library tabs/1");
    let tabs: Vec<_> = {
        let mut all = rig.runtime().elements();
        all.retain(|el| el.key.as_deref().is_some_and(|key| key.starts_with("tab ")));
        all.iter()
            .map(|el| (el.key.clone().unwrap(), el.opacity))
            .collect()
    };
    assert_eq!(tabs.len(), 1, "{tabs:?}");
    assert!((0.02..0.9).contains(&tabs[0].1), "{tabs:?}");
}

#[test]
fn the_navigation_folds_on_a_spring_while_the_page_glides() {
    let mut rig = Rig::new(State::Playing, NARROW);
    let wide = rig.find("navigation").rect[2];
    let (x, y) = rig.place("main");
    rig.runtime().wheel(x, y, -400.0);
    let mut widths = vec![wide];
    for _ in 0..60 {
        rig.wait(FRAME);
        widths.push(rig.find("navigation").rect[2]);
    }
    let last = widths[60];
    assert!(last < 100.0, "it did not fold: {widths:?}");
    let between = widths.iter().filter(|w| (100.0..wide - 20.0).contains(*w));
    assert!(between.count() >= 4, "{widths:?}");
}

#[test]
fn other_colours_come_all_at_once() {
    let mut rig = Rig::new(State::Idle, WIDE);
    settle(&mut rig);
    rig.engine.change(|now| {
        let mut settings = (*now.settings).clone();
        settings.appearance = Appearance::Dark;
        now.settings = Arc::new(settings);
    });
    rig.wait(2.0 * FRAME);
    assert!(!rig.runtime().animating());
}

#[test]
fn a_line_is_as_high_when_it_is_sung() {
    let mut rig = Rig::named("lyrics", Screen::new(840.0, 800.0));
    let heights = |rig: &mut Rig| {
        let all = rig.elements();
        let rows = all.into_iter().filter(|el| {
            let key = el.key.as_deref().unwrap_or_default();
            key.starts_with("lyric ")
        });
        rows.map(|el| el.rect[3]).collect::<Vec<_>>()
    };
    let before = heights(&mut rig);
    assert!(before.len() > 10);
    for line in 0..before.len() {
        let at = Duration::from_secs(12 + 9 * u64::try_from(line).unwrap() + 1);
        rig.engine.change(|now| play(now, at));
        rig.wait(2.0 * FRAME);
        assert_eq!(heights(&mut rig), before, "line {line}");
    }
}

#[test]
fn the_rail_opens_with_the_panes_and_its_old_names_are_gone_first() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.click("rail menu");
    let mut between = 0;
    for _ in 0..40 {
        let rail = rig.find("rail").rect[2];
        let main = rig.find("main").rect[0];
        assert!(
            (rail - main).abs() < 1.0,
            "the rail ends at {rail}, the page begins at {main}"
        );
        // The chosen item stays inside the rail.
        assert!(rig.find("rail Home").rect[2] <= rail + 1.0);
        let share = |rig: &mut Rig, key: &str| all(rig, key).first().map_or(0.0, |el| el.opacity);
        let (old, new) = (
            share(&mut rig, "rail Home/below"),
            share(&mut rig, "rail Home/beside"),
        );
        assert!(
            old.min(new) < 0.3,
            "{old} of one name and {new} of the other"
        );
        between += usize::from((0.1..0.9).contains(&new));
        rig.wait(FRAME);
    }
    assert!(between >= 2, "the new name is a cut");
}

#[test]
fn the_words_give_way_to_the_queue_in_an_open_pane() {
    let mut rig = Rig::named("queue", WIDE);
    let pane = rig.find("side").rect;
    rig.ctrl(Key::Command('y'));
    let mut between = 0;
    for _ in 0..30 {
        let share = |rig: &mut Rig, key: &str| all(rig, key).first().map_or(0.0, |el| el.opacity);
        let (old, new) = (
            share(&mut rig, "side Queue"),
            share(&mut rig, "side Lyrics"),
        );
        assert!(old.min(new) < 0.3, "{old} of one and {new} of the other");
        between += usize::from((0.1..0.9).contains(&old) || (0.1..0.9).contains(&new));
        assert!((rig.find("side").rect[0] - pane[0]).abs() < 0.5);
        rig.wait(FRAME);
    }
    assert!(between >= 3, "it is a cut");
}

/// Before the cover is there they would fly up below it, grey on the bare page.
#[test]
fn the_controls_wait_for_the_cover_they_lie_on() {
    for screen in [WIDE, NARROW] {
        let mut rig = Rig::new(State::Playing, screen);
        settle(&mut rig);
        rig.key(Key::Function(11));
        let mut waited = 0;
        while !rig.offers("page play") {
            waited += 1;
            assert!(waited < 15, "the controls do not come");
            rig.wait(FRAME);
        }
        assert!(waited > 2, "they do not wait");
        // Play is on it from the start. The two beside it come out of play and are on their way for
        // longer than the cover is.
        for piece in ["page play", "page previous", "page next"] {
            assert!(rig.offers(piece), "{piece}");
            let [x, y, width, height] = rig.find("page cover").rect;
            let [left, top, wide, high] = rig.find(piece).rect;
            // A few points of it may still be over the edge of a cover that is growing.
            assert!(
                left > x && top > y && left + wide < x + width && top + high < y + height + 8.0,
                "{piece} at {:?} is not on the cover at {:?} after {waited} frames",
                [left, top, wide, high],
                [x, y, width, height]
            );
            rig.wait(2.0 * FRAME);
        }
    }
}

/// Folding, unfolding, and turning round halfway: the player's last controls keep their distance
/// from its end, and the sign of where one is goes along with the glass it stands on.
#[test]
fn the_folding_navigation_moves_one_sign_and_carries_the_buttons_along() {
    let mut rig = Rig::new(State::Playing, NARROW);
    rig.wait(0.5);
    let right = |rect: [f32; 4]| rect[0] + rect[2];
    let mut ends = Vec::new();
    let mut signs = Vec::new();
    for (by, frames) in [(600.0, 60), (-600.0, 5), (600.0, 6), (-600.0, 60)] {
        let [x, y, w, h] = rig.find("main").rect;
        rig.runtime().wheel(x + w * 0.5, y + h * 0.4, -by);
        for _ in 0..frames {
            let end = right(rig.find("player").rect);
            ends.push([
                end - right(rig.find("bar play").rect),
                end - right(rig.find("bar next").rect),
            ]);
            let (sign, glass) = (all(&mut rig, "sign of Home"), rig.find("navigation").rect);
            assert_eq!(sign.len(), 1, "there is one of it");
            let [x, y, w, h] = sign[0].rect;
            let inside =
                x > glass[0] && y > glass[1] && x + w < right(glass) && y + h < glass[1] + glass[3];
            assert!(inside, "{:?} in {glass:?}", sign[0].rect);
            signs.push(x);
            rig.wait(FRAME);
        }
    }
    for at in [0, 1] {
        let ends = ends.iter().map(|end| end[at]);
        let (least, most) = ends.fold((f32::MAX, f32::MIN), |(a, b), end| (a.min(end), b.max(end)));
        assert!(
            most - least < 2.0,
            "control {at} is {least} to {most} from the end"
        );
    }
    // It does go somewhere, and never by a jump.
    let steps = signs.windows(2).map(|two| (two[1] - two[0]).abs());
    assert!(steps.fold(0.0, f32::max) < 12.0, "{signs:?}");
    assert!((signs[0] - signs[59]).abs() > 14.0, "{signs:?}");
}

/// Another place may have other panes. The page that leaves stays where it was in the window, while
/// the one that comes is in its own place.
#[test]
fn the_page_that_leaves_does_not_go_along_with_the_panes() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.wait(0.5);
    for (press, old) in [("rail Library", "deck Home"), ("rail Home", "deck Library")] {
        let before = rig.find(old).rect[0];
        rig.click(press);
        let mut seen = 0;
        while let Some(page) = all(&mut rig, old)
            .first()
            .filter(|page| page.opacity > 0.02)
        {
            assert!(
                (page.rect[0] - before).abs() < 0.5,
                "{old} was at {before} and is at {}",
                page.rect[0]
            );
            seen += 1;
            rig.wait(FRAME);
        }
        assert!(seen > 2, "it is a cut");
        rig.wait(0.5);
    }
}

/// The menu a dialog was opened from goes back for a moment beside it, and is then no longer
/// written. The dialog is the same one before and after.
#[test]
fn a_dialog_from_a_menu_comes_in_and_stays() {
    for screen in [WIDE, NARROW] {
        let scene = SCENES.iter().find(|scene| scene.name == "details").unwrap();
        let (mut rig, _) = before_the_last(scene, screen).unwrap();
        // The pointer is there before it presses, or the dialog would not be what it asked for.
        let (x, y) = rig.place("menu details");
        rig.runtime().pointer_move(x, y);
        rig.wait(0.1);
        rig.runtime().pointer_down(x, y);
        rig.runtime().pointer_up(x, y);
        let mut seen = Vec::new();
        for _ in 0..40 {
            rig.runtime().frame(FRAME);
            let mut all = rig.runtime().elements();
            all.retain(|element| element.key.as_deref() == Some("dialog"));
            assert_eq!(all.len(), 1, "{:?}, {all:?}", screen.size);
            seen.push(all[0].opacity);
        }
        assert!(seen[0] < 0.5, "it comes in: {seen:?}");
        assert!(seen.is_sorted(), "and never goes: {seen:?}");
        assert!(seen[39] > 0.99);
    }
}
