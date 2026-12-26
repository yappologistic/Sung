//! Nothing is left behind, however much is asked.

use std::fs;
use std::time::Duration;

use sung_model::SearchFilter;

use crate::{alone, begin, is_alone, modules, open, wait};

/// Threads and open files.
fn held() -> (usize, usize) {
    let count = |path: &str| fs::read_dir(path).unwrap().count();
    (count("/proc/self/task"), count("/proc/self/fd"))
}

/// What is held once it is the same for a tenth of a second: a thread that was joined is still
/// listed for a moment.
pub(crate) fn settled() -> (usize, usize) {
    let (mut last, mut same) = (held(), 0);
    while same < 10 {
        std::thread::park_timeout(Duration::from_millis(10));
        let now = held();
        same = if now == last { same + 1 } else { 0 };
        last = now;
    }
    last
}

/// Resident memory in KiB.
fn resident(process: &str) -> usize {
    let status = fs::read_to_string(format!("/proc/{process}/status")).unwrap();
    let line = status
        .lines()
        .find(|line| line.starts_with("VmRSS:"))
        .unwrap();
    line.split_whitespace().nth(1).unwrap().parse().unwrap()
}

#[test]
fn soak_questions_answered_and_withdrawn() {
    if !is_alone() {
        return alone("soak::soak_questions_answered_and_withdrawn");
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
    let me = std::process::id().to_string();
    let helper = crate::children(&me, "python3").pop().unwrap();
    let all = || (settled(), resident("self"), resident(&helper));
    let before = all();
    for _ in 0..4 {
        round();
    }
    let after = all();
    assert_eq!(after.0, before.0);
    // Room for what the allocators keep, whatever the number of rounds.
    assert!(after.1 <= before.1 + 2048, "{before:?} {after:?}");
    assert!(after.2 <= before.2 + 4096, "{before:?} {after:?}");
}

#[test]
fn soak_opened_and_dropped() {
    if !is_alone() {
        return alone("soak::soak_opened_and_dropped");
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
    assert_eq!(settled(), before);
}
