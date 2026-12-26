//! Nothing is left behind, however many programs were started.

use std::fs;
use std::time::Duration;

use sung_process::Program;

/// Threads, open files and children of this process.
fn held() -> (usize, usize, usize) {
    let count = |path: &str| fs::read_dir(path).unwrap().count();
    let children = fs::read_dir("/proc/self/task")
        .unwrap()
        .filter_map(|task| fs::read_to_string(task.unwrap().path().join("children")).ok())
        .map(|children| children.split_whitespace().count())
        .sum();
    (count("/proc/self/task"), count("/proc/self/fd"), children)
}

/// What is held once it is the same for a tenth of a second: a thread that was joined is still
/// listed for a moment.
fn settled() -> (usize, usize, usize) {
    let (mut last, mut same) = (held(), 0);
    while same < 10 {
        std::thread::park_timeout(Duration::from_millis(10));
        let now = held();
        same = if now == last { same + 1 } else { 0 };
        last = now;
    }
    last
}

/// Run alone, because it counts what the whole test process holds.
#[test]
fn soak_started_and_dropped() {
    if std::env::args().any(|arg| arg == "--exact") {
        let round = || {
            for _ in 0..100 {
                drop(Program::new("cat").with_input().spawn().unwrap());
            }
        };
        round();
        let before = settled();
        round();
        round();
        assert_eq!(settled(), before);
    } else {
        let status = Program::new(std::env::current_exe().unwrap())
            .args(["--exact", "soak::soak_started_and_dropped"])
            .spawn()
            .unwrap()
            .wait(Duration::from_secs(60));
        assert_eq!(status, Some(true));
    }
}
