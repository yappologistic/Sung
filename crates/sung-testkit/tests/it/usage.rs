use std::panic::catch_unwind;
use std::process::{Child, Command, Stdio};

use sung_testkit::{Usage, alone, assert_no_leak, children, kill, runs, stop};

#[test]
fn a_leak_is_seen_and_plain_work_is_not() {
    if !alone() {
        return;
    }
    assert_no_leak(50, 1024, |index| drop(vec![index; 100_000]));

    // It is measured after 25 rounds, and after every 50 from there on.
    let keep = |when: fn(usize) -> bool| {
        let mut kept = Vec::new();
        assert_no_leak(50, 1024, |index| {
            if index >= 25 && when((index - 25) / 50) {
                kept.push(vec![index; 20_000]);
            }
        });
    };
    // One that rests is a leak. Something that is only kept for the first few times is none.
    assert!(catch_unwind(|| keep(|time| time % 2 == 1)).is_err());
    keep(|time| time < 3);

    // The largest comes last, because a system may keep what is given back for what comes next.
    let memory = catch_unwind(|| {
        let mut kept = Vec::new();
        assert_no_leak(50, 1024, |index| kept.push(vec![index; 100_000]));
    });
    assert!(memory.is_err());

    let file = std::env::current_exe().unwrap();
    let files = catch_unwind(|| {
        let mut kept = Vec::new();
        assert_no_leak(4, 1024, |_| kept.push(std::fs::File::open(&file).unwrap()));
    });
    assert!(files.is_err());

    // They wait until the test is over, and the message says which they are.
    let (over, wait) = std::sync::mpsc::channel::<()>();
    let wait = std::sync::Arc::new(parking_lot::Mutex::new(wait));
    let threads = catch_unwind(std::panic::AssertUnwindSafe(|| {
        assert_no_leak(4, 1024, |_| {
            let wait = std::sync::Arc::clone(&wait);
            let left = std::thread::Builder::new().name("forgotten".into());
            left.spawn(move || wait.lock().recv()).unwrap();
        });
    }));
    let said = threads.unwrap_err();
    let said = said.downcast_ref::<String>().unwrap();
    assert!(said.contains("10 forgotten"), "{said}");
    drop(over);

    let mut waiting: Vec<Child> = Vec::new();
    let left = catch_unwind(std::panic::AssertUnwindSafe(|| {
        assert_no_leak(4, 1024, |_| waiting.push(waits()));
    }));
    assert!(left.is_err());
    // Every one is found by its name, and can be ended by its number.
    let me = std::process::id();
    let mut found = children(me, "ffmpeg").unwrap();
    let mut started: Vec<u32> = waiting.iter().map(Child::id).collect();
    found.sort_unstable();
    started.sort_unstable();
    assert_eq!(found, started);
    assert_eq!(children(me, "cat").unwrap(), Vec::<u32>::new());
    assert!(found.iter().all(|id| runs(*id)));
    assert!(Usage::of(found[0]).unwrap().memory > 0);
    for id in found {
        // One that stands still can be ended too.
        stop(id).unwrap();
        assert!(runs(id));
        kill(id).unwrap();
    }
    for mut child in waiting {
        assert!(!child.wait().unwrap().success());
    }
    assert_eq!(children(me, "ffmpeg").unwrap(), Vec::<u32>::new());
}

/// A program that waits for somebody to write to it.
#[expect(
    clippy::unwrap_used,
    reason = "only called by a test, where a failure should stop the test"
)]
fn waits() -> Child {
    Command::new("ffmpeg")
        .args(["-v", "quiet", "-f", "s16le", "-i", "-", "-f", "null", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}
