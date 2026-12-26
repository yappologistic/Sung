use std::panic::catch_unwind;
use std::process::{Child, Command};

use sung_testkit::{alone, assert_no_leak, held};

#[test]
fn a_leak_is_seen_and_plain_work_is_not() {
    if !alone() {
        return;
    }
    assert_no_leak(50, 1024, |index| drop(vec![index; 100_000]));

    let memory = catch_unwind(|| {
        let mut kept = Vec::new();
        assert_no_leak(50, 1024, |index| kept.push(vec![index; 100_000]));
    });
    assert!(memory.is_err());

    let files = catch_unwind(|| {
        let mut kept = Vec::new();
        assert_no_leak(4, 1024, |_| kept.push(std::fs::File::open("/dev/null")));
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

    let mut children: Vec<Child> = Vec::new();
    let left = catch_unwind(std::panic::AssertUnwindSafe(|| {
        assert_no_leak(4, 1024, |_| children.extend(Command::new("true").spawn()));
    }));
    assert!(left.is_err());
    for mut child in children {
        let _ = child.wait();
    }
}

/// What a busy machine swaps out is held as before.
#[test]
fn memory_that_is_swapped_out_still_counts() {
    let status = |here: usize, out: usize| {
        format!(
            "Name:\tit\nVmRSS:\t  200000 kB\nRssAnon:\t  {here} kB\nRssFile:\t  9000 kB\nVmSwap:\t  {out} kB\n"
        )
    };
    assert_eq!(held(&status(102_812, 0)), 102_812);
    assert_eq!(held(&status(40_828, 61_984)), 102_812);
    // A kernel without swap has no such line, and what cannot be read is 0.
    assert_eq!(held("RssAnon:\t 12 kB\n"), 12);
    assert_eq!(held("RssAnon:\t kB\nVmSwap:"), 0);
    assert_eq!(held(""), 0);
}
