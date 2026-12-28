//! `sung-process` with real programs: a shell and what comes with one. On Windows that is the one
//! that comes with Git.

#![expect(
    clippy::unwrap_used,
    reason = "helpers here are only called by tests, where a failure should stop the test"
)]

mod again;
mod soak;

#[cfg(windows)]
use std::io::BufRead as _;
use std::io::{Read as _, Write as _};
use std::time::{Duration, Instant};

use sung_process::{Error, Program, Running, Stop};
#[cfg(windows)]
use sung_testkit::kill;
use sung_testkit::{alone, children, family, runs, stop};

const SOON: Duration = Duration::from_secs(5);

fn sh(script: &str) -> Program {
    Program::new("sh").args(["-c", script])
}

/// Whether it ends within a moment. One that is not our child is not ours to wait for.
fn gone(program: u32) -> bool {
    let until = Instant::now() + Duration::from_millis(500);
    while runs(program) {
        if Instant::now() > until {
            return false;
        }
        std::thread::park_timeout(Duration::from_millis(5));
    }
    true
}

fn first_line(running: &mut Running) -> String {
    let mut output = running.take_output().unwrap();
    let mut line = String::new();
    let mut byte = [0];
    while output.read(&mut byte).unwrap() == 1 && byte != *b"\n" {
        line.push(byte[0] as char);
    }
    line
}

#[test]
fn input_output_and_the_way_it_ends() {
    let mut cat = Program::new("cat").with_input().spawn().unwrap();
    cat.take_input().unwrap().write_all(b"through").unwrap();
    let mut text = String::new();
    cat.take_output()
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    assert_eq!(text, "through");
    assert_eq!(cat.wait(SOON), Some(true));
    assert_eq!(sh("exit 3").spawn().unwrap().wait(SOON), Some(false));
}

#[test]
fn a_program_that_is_not_there_is_named() {
    let error = Program::new("/no/such/player").spawn().unwrap_err();
    assert!(
        matches!(&error, Error::Missing(name) if name == "player"),
        "{error}"
    );
}

#[test]
fn the_end_of_what_it_complains_about_is_kept() {
    let script = "i=0; while [ $i -lt 20000 ]; do echo line $i >&2; i=$((i+1)); done; exit 1";
    let mut running = sh(script).spawn().unwrap();
    assert_eq!(running.wait(SOON), Some(false));
    let words = running.last_words();
    assert!(words.ends_with("line 19999"), "{words}");
    assert!(words.len() <= 2048);
}

#[test]
fn dropping_it_ends_it() {
    if !alone() {
        return;
    }
    let mut running = sh("echo here; exec sleep 100").spawn().unwrap();
    assert_eq!(first_line(&mut running), "here");
    let programs = family(std::process::id()).unwrap();
    assert_ne!(programs, Vec::<u32>::new());
    assert_eq!(running.wait(Duration::from_millis(30)), None);
    let begin = Instant::now();
    drop(running);
    assert!(programs.into_iter().all(gone));
    assert!(begin.elapsed() < Duration::from_secs(1));
}

#[test]
fn another_thread_can_end_a_read() {
    let mut running = sh("exec sleep 100").spawn().unwrap();
    let mut output = running.take_output().unwrap();
    let killer = running.killer();
    let reading = std::thread::spawn(move || output.read(&mut [0; 10]).unwrap());
    killer.kill();
    assert_eq!(reading.join().unwrap(), 0);
    assert_eq!(running.wait(SOON), Some(false));
    killer.kill();
}

#[test]
fn what_it_started_ends_with_it() {
    if !alone() {
        return;
    }
    // Deaf to polite signals, both of them.
    let script = "trap '' TERM HUP INT; sleep 100 & echo here; wait";
    let mut running = sh(script).spawn().unwrap();
    assert_eq!(first_line(&mut running), "here");
    let programs = family(std::process::id()).unwrap();
    assert!(programs.len() >= 2, "{programs:?}");
    let begin = Instant::now();
    drop(running);
    assert!(programs.into_iter().all(gone));
    assert!(begin.elapsed() < Duration::from_secs(1));

    // One that ends by itself leaves nothing either.
    let script = "sleep 100 & echo here; read line; exit 0";
    let mut running = sh(script).with_input().spawn().unwrap();
    assert_eq!(first_line(&mut running), "here");
    let programs = family(std::process::id()).unwrap();
    assert!(programs.len() >= 2, "{programs:?}");
    drop(running.take_input());
    assert_eq!(running.wait(SOON), Some(true));
    assert!(programs.into_iter().all(gone));
}

#[test]
fn a_program_that_stands_still_can_be_ended() {
    if !alone() {
        return;
    }
    let mut running = sh("echo here; exec sleep 100").spawn().unwrap();
    assert_eq!(first_line(&mut running), "here");
    let programs = family(std::process::id()).unwrap();
    assert_ne!(programs, Vec::<u32>::new());
    for program in &programs {
        stop(*program).unwrap();
    }
    assert_eq!(running.wait(Duration::from_millis(100)), None);
    let begin = Instant::now();
    drop(running);
    assert!(programs.into_iter().all(gone));
    assert!(begin.elapsed() < Duration::from_secs(1));
}

/// Dropping it waits for that, so that nothing of ours is left when Sung has ended.
#[test]
fn nothing_runs_any_more_once_it_is_dropped() {
    if !alone() {
        return;
    }
    for _ in 0..50 {
        let two = [(); 2].map(|()| Program::new("sleep").args(["100"]).spawn().unwrap());
        let me = std::process::id();
        for program in children(me, None).unwrap() {
            stop(program).unwrap();
        }
        drop(two);
        assert_eq!(children(me, None).unwrap(), Vec::<u32>::new());
    }
}

/// What it opened for somebody, such as a browser, stays.
///
/// Elsewhere one that is left ends by itself, because nobody reads what it says any more.
#[cfg(windows)]
#[test]
fn nothing_is_left_of_a_program_that_is_killed_while_it_starts_others() {
    const WORD: &str = "starts-others";
    if std::env::args().any(|word| word == WORD) {
        drop(Program::new("sleep").args(["100"]).spawn().unwrap());
        let mut opens = std::process::Command::new("sleep");
        let null = std::process::Stdio::null;
        let opens = opens.arg("20").stdout(null()).stderr(null());
        println!("begun {}", opens.spawn().unwrap().id());
        loop {
            drop(Program::new("sleep").args(["100"]).spawn().unwrap());
        }
    }
    for time in 0..40 {
        let name = "nothing_is_left_of_a_program_that_is_killed_while_it_starts_others";
        let mut starts = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", name, "--nocapture", WORD])
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut said = std::io::BufReader::new(starts.stdout.take().unwrap()).lines();
        let opened = said.find_map(|line| line.unwrap().split_once("begun ")?.1.parse().ok());
        let opened: u32 = opened.unwrap();
        std::thread::park_timeout(Duration::from_millis(time));
        starts.kill().unwrap();
        starts.wait().unwrap();
        let mut left = children(starts.id(), None).unwrap();
        left.retain(|program| *program != opened);
        assert!(left.iter().copied().all(gone), "{time}: {left:?}");
        assert!(runs(opened), "{time}");
        kill(opened).unwrap();
    }
}

/// On Windows none can.
#[cfg(unix)]
#[test]
fn one_that_left_the_group_does_not_hold_us_up() {
    let script = "perl -MPOSIX -e 'setsid; print qq(out\\n); close STDOUT; sleep 3' & wait";
    let mut running = sh(script).spawn().unwrap();
    assert_eq!(first_line(&mut running), "out");
    let begin = Instant::now();
    drop(running);
    assert!(begin.elapsed() < Duration::from_secs(1));
}

#[test]
fn a_program_is_run_for_what_it_says() {
    let stop = Stop::new();
    let done = sh("echo out; echo why >&2").finish(100, &stop).unwrap();
    assert!(done.well);
    assert_eq!((&*done.output, &*done.words), (&b"out\n"[..], "why"));
    assert!(!sh("echo out; exit 3").finish(100, &stop).unwrap().well);
    // One that never stops talking is stopped.
    let begin = Instant::now();
    let done = sh("while :; do echo more; done")
        .finish(1_000, &stop)
        .unwrap();
    assert!(!done.well && done.output.len() == 1_001);
    assert!(begin.elapsed() < SOON);
}

#[test]
fn a_program_that_is_never_done_is_ended() {
    let stop = Stop::new();
    let begin = Instant::now();
    // A shell of Windows needs its time to begin.
    let limit = Duration::from_secs(2);
    let done = sh("echo out; sleep 100").at_most(limit).finish(100, &stop);
    let done = done.unwrap();
    assert!(!done.well);
    assert_eq!(done.output, b"out\n");
    assert!(begin.elapsed() >= limit && begin.elapsed() < limit + SOON);
    // One that is done in time is left alone, and the watch over it is not waited for.
    let begin = Instant::now();
    let done = sh("echo out")
        .at_most(Duration::from_secs(100))
        .finish(100, &stop);
    assert!(done.unwrap().well);
    assert!(begin.elapsed() < SOON);
}

#[test]
fn work_can_be_stopped_from_another_thread_and_stays_stopped() {
    let stop = Stop::new();
    let guard = stop.on_drop();
    let work = {
        let stop = stop.clone();
        std::thread::spawn(move || sh("sleep 100").finish(100, &stop).unwrap())
    };
    std::thread::park_timeout(Duration::from_millis(50));
    let begin = Instant::now();
    drop(guard);
    assert!(!work.join().unwrap().well);
    assert!(begin.elapsed() < SOON);
    // What was about to begin ends as well.
    assert!(!sh("sleep 100; exit 0").finish(100, &stop).unwrap().well);
    assert!(begin.elapsed() < SOON);
}

#[test]
fn a_program_with_room_goes_on_without_a_reader() {
    // Three times what a pipe holds by itself.
    let mut running = sh("head -c 196608 /dev/zero; echo written >&2; sleep 9")
        .with_room(256 * 1024)
        .spawn()
        .unwrap();
    let _unread = running.take_output().unwrap();
    let begin = Instant::now();
    while running.last_words().is_empty() {
        assert!(begin.elapsed() < SOON, "it waits for a reader");
        std::thread::park_timeout(Duration::from_millis(5));
    }
}

/// The end of the output is how others learn that a program is gone, so nobody else may hold it.
#[test]
fn a_program_that_is_started_at_the_same_time_does_not_hold_the_output_of_another() {
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                let mut others = Vec::new();
                for _ in 0..25 {
                    let mut ours = Program::new("cat").with_input().spawn().unwrap();
                    others.push(Program::new("sleep").args(["60"]).spawn().unwrap());
                    let begin = Instant::now();
                    drop(ours.take_input());
                    let mut text = String::new();
                    let mut output = ours.take_output().unwrap();
                    output.read_to_string(&mut text).unwrap();
                    assert!(begin.elapsed() < SOON, "somebody else holds it");
                }
            });
        }
    });
}
