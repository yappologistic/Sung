//! Closing the app while something does not answer.

use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command as Program, Stdio};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use sung_model::{Art, Command, PageRequest, SearchFilter};
use sung_testkit::{alone, children, stop};

use crate::rig::{PATIENCE, Rig, current, position, track};

/// Closes the app and says how long that took.
fn close(rig: &mut Rig) -> Duration {
    let begin = Instant::now();
    rig.close();
    begin.elapsed()
}

/// Waits until the server was asked for something with this in its address.
fn asked(rig: &Rig, part: &str) {
    let begin = Instant::now();
    while !rig.requests.lock().iter().any(|path| path.contains(part)) {
        assert!(begin.elapsed() < PATIENCE, "{:?}", rig.requests);
        rig.pass(Duration::from_millis(5));
    }
}

/// Whatever hangs in these tests does so for longer: a request gives up after 8 s at the
/// earliest and is made three times. A busy machine takes its time, and that is not the program's.
const SOON: Duration = Duration::from_secs(5);

#[test]
fn a_server_that_accepts_and_never_answers() {
    let mut rig = Rig::new();
    rig.play(&["mute-1", "mute-2"]);
    asked(&rig, "/mute-1");
    let took = close(&mut rig);
    assert!(took < SOON, "{took:?}");
}

#[test]
fn a_download_that_stalls() {
    let mut rig = Rig::new();
    rig.play(&["stall-1"]);
    asked(&rig, "/stall-1");
    rig.pass(Duration::from_millis(200));
    let took = close(&mut rig);
    assert!(took < SOON, "{took:?}");
}

#[test]
fn a_picture_and_lyrics_that_never_come() {
    let mut rig = Rig::new();
    let art = rig.engine().art();
    let address = rig.parts().lyrics_site.unwrap();
    let picture = std::thread::spawn(move || {
        let art_name = Art(format!("{address}/mute.jpg").into());
        art.bytes(&art_name, 100, 1000).unwrap_err();
        // The engine is gone: the next one is refused without being asked for.
        let begin = Instant::now();
        art.bytes(&art_name, 100, 1000).unwrap_err();
        assert!(begin.elapsed() < Duration::from_millis(50));
    });
    asked(&rig, "/mute.jpg");
    rig.play(&["mute-lyrics"]);
    let begin = Instant::now();
    let took = close(&mut rig);
    picture.join().unwrap();
    assert!(took < SOON && begin.elapsed() < SOON, "{took:?}");
}

#[test]
fn helpers_that_hang() {
    // Every program that this process has started is looked at.
    if !alone() {
        return;
    }
    let mut rig = Rig::new();
    rig.play(&["tone-1"]);
    rig.until_playing("tone-1");
    rig.send(Command::Open(PageRequest::Search {
        query: "slow".into(),
        filter: SearchFilter::Songs,
    }));
    let find = || {
        let me = std::process::id();
        let decoders = children(me, "ffmpeg").unwrap();
        let mut all = children(me, None).unwrap();
        all.retain(|child| !decoders.contains(child));
        all
    };
    let begin = Instant::now();
    while find().len() < 2 {
        assert!(begin.elapsed() < PATIENCE);
        rig.pass(Duration::from_millis(10));
    }
    let hang = find();
    for helper in &hang {
        stop(*helper).unwrap();
    }
    let took = close(&mut rig);
    assert!(took < SOON, "{took:?}");
    assert_eq!(find(), Vec::<u32>::new(), "{hang:?} were to hang");
}

#[test]
fn ending_while_others_hold_the_engine_saves_the_place_and_the_play() {
    const FROM: Duration = Duration::from_millis(26_500);
    let mut rig = Rig::new();
    rig.listener.set_speed(1);
    rig.play(&["long-1", "tone-2"]);
    rig.until_playing("long-1");
    rig.send(Command::Seek(Duration::from_secs(20)));
    // Longer than a song has to be heard to count, and between two times the place is saved. On a
    // busy machine less is heard than the clock says.
    let heard = rig.listener.heard();
    let before = heard.lock().len();
    rig.until(|now| position(now) >= FROM && heard.lock().len() - before > 6 * 48_000);
    let held = rig.engine().clone();
    held.end();
    // Again, and without anybody to answer.
    held.end();
    held.send(Command::Next);
    assert_eq!(current(&held.snapshot()), "long-1");
    // The new one reads the disk while the old one is still held.
    rig.open();
    let now = rig.now();
    assert_eq!(current(&now), "long-1");
    assert!(position(&now) >= FROM, "{:?}", position(&now));
    assert_eq!(now.library.history.len(), 1);
}

/// Plays a long song, adds one row after the other, and prints how many there are, how many
/// milliseconds were heard and where all that is kept, until it is ended.
fn play_until_ended() {
    let mut rig = Rig::new();
    rig.listener.set_speed(1);
    rig.listener.let_run();
    rig.play(&["long-1"]);
    rig.until_playing("long-1");
    rig.listener.let_run();
    let (mut count, mut out) = (1, std::io::stdout());
    loop {
        // With every change of the rows the place is saved as well. After a while only it changes.
        if count < 40 {
            rig.send(Command::Enqueue(vec![track("tone-1")]));
            count += 1;
        }
        rig.engine().catch_up();
        let now = rig.now();
        assert_eq!(now.queue.items.len(), count);
        let at = position(&now).as_millis();
        writeln!(out, "told {count} {at} {}", rig.home.display()).unwrap();
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_program_that_is_killed_goes_on_with_the_same_queue_and_nearly_the_same_place() {
    // The word names no test. It tells the one that is killed from the one that looks.
    const WORD: &str = "until-ended";
    if std::env::args().any(|word| word == WORD) {
        return play_until_ended();
    }
    // Between two times the place is saved, and past the first of them.
    for time in [3, 250, 700, 9_000] {
        let mut program = Program::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "quitting::a_program_that_is_killed_goes_on_with_the_same_queue_and_nearly_the_same_place",
                "--nocapture",
                WORD,
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut told = Vec::new();
        let mut end = None;
        let (line, lines) = channel();
        let out = BufReader::new(program.stdout.take().unwrap());
        std::thread::spawn(move || {
            for said in out.lines() {
                let _ = line.send(said.unwrap());
            }
        });
        // It ends with the last program that could write there.
        loop {
            let line = match lines.recv_timeout(PATIENCE) {
                Ok(line) => line,
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {
                    let left = children(program.id(), None);
                    panic!("{:?}, and there is {left:?}: {told:?}", program.try_wait());
                }
            };
            if let Some(what) = line.strip_prefix("told ") {
                let mut parts = what.splitn(3, ' ');
                let mut number = || parts.next().unwrap().parse::<u64>().unwrap();
                let (count, at) = (number(), number());
                told.push((
                    Instant::now(),
                    count,
                    at,
                    PathBuf::from(parts.next().unwrap()),
                ));
                let begun = *end.get_or_insert_with(Instant::now);
                if begun.elapsed() >= Duration::from_millis(time) {
                    program.kill().unwrap();
                }
            }
        }
        program.wait().unwrap();
        let (_, _, at, home) = told.last().unwrap().clone();
        // What was shown half a second before the end was on its way to the disk long ago.
        let last = told.last().unwrap().0;
        let is_sure = |when: Instant| last.duration_since(when) > Duration::from_millis(500);
        let sure = told.iter().rev().find(|(when, ..)| is_sure(*when));
        let mut rig = Rig::new();
        rig.close();
        rig.home.clone_from(&home);
        rig.open();
        let now = rig.now();
        if let Some((_, count, ..)) = sure {
            assert!(now.queue.items.len() as u64 >= *count, "{told:?}");
        }
        assert!(!now.queue.items.is_empty() && now.queue.items.len() <= told.len().min(39) + 2);
        assert_eq!(current(&now), "long-1");
        // It is saved every five seconds. The rest is for a machine that is busy.
        let place = u64::try_from(position(&now).as_millis()).unwrap();
        assert!(
            place + 6_500 >= at && place <= at + 1_000,
            "{place} and {at}"
        );
        assert_eq!(*now.notices, []);
        drop(rig);
        remove(&home);
    }
}

/// Takes away what a program that was killed could not.
fn remove(home: &Path) {
    assert!(home.starts_with(sung_files::plain_name(&std::env::temp_dir())));
    std::fs::remove_dir_all(home).unwrap();
}
