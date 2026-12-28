//! Nothing is left behind, however much is asked.

use std::time::Duration;

use sung_model::SearchFilter;
use sung_testkit::{Usage, alone};

use crate::{begin, helpers, modules, open, wait};

/// What is held once it is the same for a tenth of a second: a thread that was joined is still
/// listed for a moment.
pub(crate) fn settled() -> Usage {
    let (mut last, mut same) = (Usage::now(), 0);
    while same < 10 {
        std::thread::park_timeout(Duration::from_millis(10));
        let now = Usage::now();
        same = if is_as_much(&now, &last) { same + 1 } else { 0 };
        last = now;
    }
    last
}

/// Whether these are as many threads, files and children.
pub(crate) fn is_as_much(one: &Usage, other: &Usage) -> bool {
    let of = |usage: &Usage| (usage.threads, usage.files, usage.children);
    of(one) == of(other)
}

#[test]
fn soak_questions_answered_and_withdrawn() {
    if !alone() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let catalog = open(dir.path(), modules());
    let round = || {
        for _ in 0..500 {
            drop(begin(|done| {
                catalog.search("miles", SearchFilter::All, None, done)
            }));
        }
        for _ in 0..50 {
            wait(|done| catalog.search("miles", SearchFilter::All, None, done)).unwrap();
        }
    };
    round();
    round();
    let helper = helpers().pop().unwrap();
    let all = || (settled(), Usage::of(helper).unwrap());
    let before = all();
    for _ in 0..4 {
        round();
    }
    let after = all();
    assert!(is_as_much(&after.0, &before.0), "{before:?} {after:?}");
    // Room for what the allocators keep, whatever the number of rounds.
    let is_level = after.0.memory <= before.0.memory + 2048;
    assert!(is_level, "{before:?} {after:?}");
    let is_level = after.1.memory <= before.1.memory + 4096;
    assert!(is_level, "{before:?} {after:?}");
}

#[test]
fn soak_opened_and_dropped() {
    if !alone() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let round = || {
        for _ in 0..10 {
            let catalog = open(dir.path(), modules());
            wait(|done| catalog.home(done)).unwrap();
        }
    };
    round();
    let before = settled();
    round();
    round();
    let after = settled();
    assert!(is_as_much(&after, &before), "{before}, then {after}");
}
