//! What it costs to go down a long list.

use std::time::{Duration, Instant};

use crate::rig::{FRAME, Rig, WIDE};

/// How much of each picture in a cover is seen.
fn pictures(rig: &mut Rig) -> Vec<f32> {
    let all = rig.elements().into_iter();
    let pictures = all.filter(|one| {
        let key = one.key.as_deref().unwrap_or_default();
        key.starts_with("picture ") && one.path.contains("song")
    });
    pictures.map(|one| one.opacity).collect()
}

/// While somebody scrolls a cover arrives every few frames. Building the window for each took as
/// long as two frames, which is what made them late. Now they come in and nothing is built.
#[test]
fn covers_come_into_a_list_that_is_not_built_again() {
    let mut rig = Rig::named("songs-many", WIDE);
    let closed = rig.engine.closed();
    let hold = closed.write();
    rig.runtime().wheel(600.0, 400.0, -3000.0);
    rig.wait(1.0);
    let waiting = pictures(&mut rig);
    let places = waiting.iter().filter(|seen| **seen < 0.01).count();
    assert!(places > 8, "{waiting:?}");
    let before = rig.runtime().core().commit.commit_gen();
    drop(hold);
    let begin = Instant::now();
    loop {
        let seen = pictures(&mut rig);
        let fades = seen.iter().any(|seen| (0.01..0.99).contains(seen));
        assert!(!fades, "a cover fades in: {seen:?}");
        if seen.iter().all(|seen| *seen > 0.99) {
            break;
        }
        assert!(begin.elapsed() < Duration::from_secs(10), "they never come");
        std::thread::park_timeout(Duration::from_millis(1));
        rig.wait(FRAME);
    }
    let built = rig.runtime().core().commit.commit_gen() - before;
    assert_eq!(built, 0, "built again for {places} covers");
}
