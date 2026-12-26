//! Nothing is left behind, however many requests were made.

use std::fs;
use std::process::Command;
use std::time::Duration;

use sung_net::{Cancel, Client, Limits};

use crate::client::{body, fetch};
use crate::server::{part, serve, status};

fn count(path: &str) -> usize {
    fs::read_dir(path).unwrap().count()
}

/// Resident memory in KiB.
fn resident() -> usize {
    let status = fs::read_to_string("/proc/self/status").unwrap();
    let line = status
        .lines()
        .find(|line| line.starts_with("VmRSS:"))
        .unwrap();
    line.split_whitespace().nth(1).unwrap().parse().unwrap()
}

/// Counts what the whole process holds, so it runs in a process of its own.
#[test]
fn soak_answers_failures_and_cancelled_downloads() {
    if !std::env::args().any(|arg| arg == "--exact") {
        let status = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "soak::soak_answers_failures_and_cancelled_downloads",
            ])
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let song = body(600_000);
    let (good, seen) = serve(move |_, request, stream| part(stream, &song, request, usize::MAX));
    let (bad, refused) = serve(|_, _, stream| status(stream, "404 Not Found"));
    let client = Client::new("test");
    let limits = Limits {
        bytes: 100,
        time: Duration::from_secs(5),
    };
    let round = || {
        for _ in 0..100 {
            fetch(&good, 1_000_000, &Cancel::new()).0.unwrap();
            let cancel = Cancel::new();
            cancel.cancel();
            fetch(&good, 1_000_000, &cancel).0.unwrap_err();
            client.get(&bad, limits, &Cancel::new()).unwrap_err();
        }
        seen.try_iter().count() + refused.try_iter().count()
    };
    round();
    round();
    let before = (count("/proc/self/fd"), resident());
    round();
    round();
    round();
    round();
    let after = (count("/proc/self/fd"), resident());
    // The server's side of the last connections may still be closing.
    assert!(after.0 <= before.0 + 4, "files {before:?} {after:?}");
    // The allocator keeps some free pages: a bound, whatever the number of rounds.
    assert!(after.1 <= before.1 + 4096, "memory {before:?} {after:?}");
}
