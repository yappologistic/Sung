//! What only Windows and macOS have.

use std::hash::{BuildHasher as _, RandomState};
use std::io::{ErrorKind, Write};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use sung_desktop::{Board, Order, Presence, follow, pass_on, status};
use sung_model::Command;
use sung_native::line::Line;
use sung_testkit::assert_no_leak;

use crate::player::{Served, WAIT, WHO, serve, with_player};
use crate::remote::{Lines, line, paused, until};

/// A name that nobody else has, also not another test.
pub(crate) struct Place {
    pub(crate) address: String,
}

impl Place {
    pub(crate) fn start() -> Self {
        let number = RandomState::new().hash_one(0);
        Self {
            address: format!("sung-test.{number:x}"),
        }
    }

    pub(crate) fn serve(&self) -> (Presence, Board, Receiver<Command>) {
        let (presence, board, commands, _) = self.serve_window();
        (presence, board, commands)
    }

    pub(crate) fn serve_window(&self) -> Served {
        serve(&self.address)
    }

    /// Nobody else can say anything on a connection.
    #[expect(clippy::unused_self, reason = "on a bus somebody can")]
    pub(crate) fn is_spoken_for(&self) {}
}

#[test]
fn only_one_player_has_a_name() {
    let place = Place::start();
    let (first, board, _commands) = place.serve();
    board.put(&paused());
    let again = || {
        Presence::start(
            WHO,
            Some(&place.address),
            Board::default(),
            |_| {},
            |_| {},
            |_| None,
        )
    };
    assert_eq!(again().unwrap_err().kind(), ErrorKind::AddrInUse);
    until(&place, |now| now["status"] == "paused");
    drop(first);
    drop(again().unwrap());
}

/// Any program of the same person can call.
#[test]
fn what_makes_no_sense_gets_no_answer_and_does_nothing() {
    let place = Place::start();
    let (_presence, board, commands) = place.serve();
    board.put(&paused());
    until(&place, |now| now["status"] == "paused");
    let ask = |what: &str| {
        let mut line = Line::call(&place.address, WAIT).unwrap();
        // One that is too long is not read to its end.
        let _ = line.send(what, WAIT);
        line.receive(1 << 20, Some(WAIT)).unwrap_or(None)
    };
    for what in [
        "",
        "\0",
        "\"Nothing\"",
        "{\"Do\":\"Dance\"}",
        "{\"Do\":{\"Volume\":{\"To\":null}}}",
        "{\"Do\":{\"Volume\":{\"To\":1e999}}}",
        "{\"Do\":{\"Like\":\"ON\"}}",
        &"[".repeat(100_000),
        &"x".repeat(1_000_000),
    ] {
        let begin: String = what.chars().take(40).collect();
        assert_eq!(ask(what), None, "{begin}");
    }
    assert!(commands.try_recv().is_err());
    // The largest numbers there are lead to the ends.
    assert!(ask("{\"Do\":{\"Seek\":{\"By\":1e308}}}").is_some());
    let length = paused().player.track.as_ref().unwrap().duration.unwrap();
    assert_eq!(commands.try_recv(), Ok(Command::Seek(length)));
    assert!(pass_on(WHO, Some(&place.address), &Order::Next));
}

/// A program that was stopped in the middle keeps its connection.
#[test]
fn who_says_nothing_or_does_not_read_holds_up_nobody_for_long() {
    let place = Place::start();
    let (_presence, board, _commands) = place.serve();
    let now = paused();
    board.put(&now);
    let begin = Instant::now();
    let silent = Line::call(&place.address, WAIT).unwrap();
    let mut follower = loop {
        // The one before has two seconds to say something.
        let mut line = Line::call(&place.address, WAIT).unwrap();
        line.send("\"Follow\"", WAIT).unwrap();
        if line
            .receive(1 << 20, Some(WAIT))
            .is_ok_and(|line| line.is_some())
        {
            break line;
        }
        assert!(begin.elapsed() < WAIT);
    };
    drop(silent);
    // So many lines that they fit nowhere, and still the last one is told at once.
    let begin = Instant::now();
    for volume in 0..5_000_u16 {
        board.put(&with_player(&now, |player| {
            player.volume = f32::from(volume % 100) / 100.0;
        }));
        until(&place, |now| now["volume"] == volume % 100);
    }
    assert!(begin.elapsed() < Duration::from_secs(60));
    // What was said before it was let go is whole.
    let mut lines = 0;
    while let Ok(Some(line)) = follower.receive(1 << 20, Some(WAIT)) {
        serde_json::from_str::<serde_json::Value>(&line).unwrap();
        lines += 1;
    }
    assert!((10..5_000).contains(&lines), "{lines}");
}

/// Reads one line and then nothing for a while, like a bar that is busy.
struct Slow(Lines);

impl Write for Slow {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.write(bytes)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        std::thread::park_timeout(Duration::from_millis(1));
        Ok(())
    }
}

/// Whatever is lost on the way, the last thing that is told is what is.
#[test]
fn a_slow_follower_ends_up_with_what_plays() {
    let place = Place::start();
    let (_presence, board, _commands) = place.serve();
    let now = paused();
    let (send, lines) = channel();
    let address = place.address;
    std::thread::spawn(move || follow(WHO, Some(&address), &mut Slow(Lines(send))));
    line(&lines);
    for volume in 0..2_000_u16 {
        board.put(&with_player(&now, |player| {
            player.volume = f32::from(volume % 50) / 100.0;
        }));
    }
    board.put(&with_player(&now, |player| player.volume = 0.99));
    while line(&lines)["volume"] != 99 {}
}

#[test]
fn soak_players_and_callers_leave_nothing_behind() {
    let place = Place::start();
    let now = paused();
    assert_no_leak(40, 1024, |_| {
        let (presence, board, _commands) = place.serve();
        board.put(&now);
        until(&place, |now| now["status"] == "paused");
        let mut follower = Line::call(&place.address, WAIT).unwrap();
        follower.send("\"Follow\"", WAIT).unwrap();
        assert!(follower.receive(1 << 20, Some(WAIT)).unwrap().is_some());
        drop(presence);
        while follower.receive(1 << 20, Some(WAIT)).unwrap().is_some() {}
        assert!(status(WHO, Some(&place.address)).contains("closed"));
    });
}
