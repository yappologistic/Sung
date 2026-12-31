//! A window in which nothing happens costs nothing, whatever it shows.

use std::path::Path;
use std::time::{Duration, Instant};

use crate::rig::{FRAME, Rig, WIDE};
use crate::scenes::SCENES;

/// The tests share the scenes out among them.
const PARTS: usize = 4;

/// What moves of itself for as long as it is seen: what says that something is awaited, the sound
/// in a ring, a landscape, a backdrop, a wave and behind the curve of the tone, and a cover that is a
/// film. All others are still,
/// also with a song on: its clock stands in these. So is the weather, which rests in a window that
/// nobody uses, as this one is.
const ALIVE: [&str; 23] = [
    "home-loading",
    "discover-loading",
    "home-buffering",
    "inside-waiting",
    "statistics-loading",
    "server-loading",
    "server-connecting",
    "files-reading",
    "ring",
    "film",
    "film-ring",
    "film-menu",
    "sound",
    "sound-shaped",
    "sound-end",
    "sound-save",
    "sound-large",
    "horizon",
    "horizon-lyrics",
    "drift",
    "flow",
    "flow-lyrics",
    "glow",
];

/// What a window at rest still does within half a second: why it wakes, and how often it builds
/// its view.
fn stirs(rig: &mut Rig) -> Option<String> {
    let runtime = rig.runtime();
    let before = runtime.present_view_commits();
    let mut moving = 0;
    for _ in 0..30 {
        moving += usize::from(runtime.frame(FRAME));
    }
    let built = runtime.present_view_commits() - before;
    let wake = runtime.next_wake();
    (moving > 0 || built > 0 || wake.is_some())
        .then(|| format!("{moving} frames move, wakes in {wake:?}, built {built} times"))
}

/// Covers are drawn and decoded on other threads, and come when they come. Four seconds more, and a
/// notice has gone and the buttons beside play are tucked away.
fn settle(rig: &mut Rig) {
    let mut quiet = 0;
    while quiet < 8 {
        std::thread::park_timeout(Duration::from_millis(10));
        rig.rest(0.5);
        quiet = if rig.engine.drawing() == 0 {
            quiet + 1
        } else {
            0
        };
    }
}

/// Waits for the last thing that was to come, and says what still stirs after that. A cover that no
/// graphics card takes is one: half a second of real time and it is drawn without. What stirs again
/// and again does so after this too.
fn stirs_for_good(rig: &mut Rig) -> Option<String> {
    let begin = Instant::now();
    loop {
        let why = stirs(rig);
        if why.is_none() || begin.elapsed() > Duration::from_secs(3) {
            return why;
        }
        std::thread::park_timeout(Duration::from_millis(50));
        rig.rest(0.5);
    }
}

fn check(part: usize) {
    let mut faults = Vec::new();
    for scene in SCENES.iter().skip(part).step_by(PARTS) {
        let mut rig = Rig::scene(scene, WIDE);
        settle(&mut rig);
        let alive = ALIVE.contains(&scene.name);
        match stirs_for_good(&mut rig) {
            Some(why) if !alive => faults.push(format!("{}: {why}", scene.name)),
            None if alive => faults.push(format!("{} is still after all", scene.name)),
            _ => {}
        }
        rig.runtime().set_live_visible(false);
        // The wake that was asked for before still comes.
        if let Some(why) = stirs_for_good(&mut rig) {
            faults.push(format!("{}, hidden: {why}", scene.name));
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

#[test]
fn nothing_stirs_at_rest_0() {
    check(0);
}

#[test]
fn nothing_stirs_at_rest_1() {
    check(1);
}

#[test]
fn nothing_stirs_at_rest_2() {
    check(2);
}

#[test]
fn nothing_stirs_at_rest_3() {
    check(3);
}

/// A wake with the number of another takes its place, and what waited for that one stands still.
#[test]
fn everything_that_waits_has_a_wake_of_its_own() {
    let mut folders = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
    let mut numbers = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let text = std::fs::read_to_string(path).unwrap();
            let keys = text.split("WakeKey::new(").skip(1);
            numbers.extend(keys.map(|rest| rest.split(')').next().unwrap().to_owned()));
        }
    }
    assert!(numbers.len() > 20, "{numbers:?}");
    let count = numbers.len();
    numbers.sort_unstable();
    numbers.dedup();
    assert_eq!(numbers.len(), count, "{numbers:?}");
}
