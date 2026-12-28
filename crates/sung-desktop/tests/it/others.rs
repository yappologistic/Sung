//! What only Windows and macOS have.

use std::hash::{BuildHasher as _, RandomState};
use std::io::{ErrorKind, Write};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use sung_desktop::{
    Board, Hands, LINES, Order, Presence, Said, Sign, Wish, follow, pass_on, status,
};
use sung_model::{Command, DeskChoice, Repeat, Snapshot, Status};
use sung_native::line::Line;
use sung_testkit::{State, assert_no_leak, snapshot};

use crate::player::{COVER, Served, WAIT, WHO, inbox, with_choice, with_player};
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
        Self::serve_at(&self.address)
    }

    /// The same in a process that did not make the place.
    pub(crate) fn serve_at(address: &str) -> Served {
        serve_sign(address, nobody)
    }

    /// Nobody else can say anything on a connection.
    #[expect(clippy::unused_self, reason = "on a bus somebody can")]
    pub(crate) fn is_spoken_for(&self) {}
}

fn serve_sign(address: &str, sign: impl Fn(Hands) -> Box<dyn Sign> + Send + 'static) -> Served {
    let board = Board::default();
    let ((send, commands), (wish, wishes)) = (inbox(), inbox());
    let (place, cover) = (Some(address), |_: &_| Some(COVER.into()));
    let presence = Presence::start(WHO, place, board.clone(), send, wish, sign, cover);
    (presence.unwrap(), board, commands, wishes)
}

/// What happened to the sign in the tray.
enum Seen {
    Put(Hands),
    Said(Said),
    Gone,
}

/// For a player whose signs nobody looks at.
pub(crate) fn nobody(_: Hands) -> Box<dyn Sign> {
    Box::new(Paper(channel().0))
}

/// The song at a minute.
pub(crate) fn at(is_playing: bool, title: &str) -> Snapshot {
    with_player(&snapshot(State::Playing), |player| {
        player.status = if is_playing {
            Status::Playing
        } else {
            Status::Paused
        };
        player.clock.at = Duration::from_secs(60);
        player.clock.taken = Instant::now();
        player.clock.rate = f32::from(u8::from(is_playing));
        player.shuffle = false;
        player.repeat = Repeat::Off;
        let track = Arc::make_mut(player.track.as_mut().unwrap());
        track.title = title.into();
        track.duration = Some(Duration::from_secs(200));
    })
}

/// A sign in no tray.
struct Paper(Sender<Seen>);

impl Sign for Paper {
    fn say(&mut self, said: &Said) {
        let _ = self.0.send(Seen::Said(said.clone()));
    }
}

impl Drop for Paper {
    fn drop(&mut self) {
        let _ = self.0.send(Seen::Gone);
    }
}

#[test]
fn the_sign_is_there_while_it_is_wanted_and_does_what_its_menu_says() {
    let place = Place::start();
    let (tell, seen) = channel();
    let sign = move |hands| -> Box<dyn Sign> {
        let _ = tell.send(Seen::Put(hands));
        Box::new(Paper(tell.clone()))
    };
    let (_presence, board, commands, wishes) = serve_sign(&place.address, sign);
    let paused = with_player(&paused(), |player| {
        let track = Arc::make_mut(player.track.as_mut().unwrap());
        track.title = "One".into();
    });
    let shown = |now: &Snapshot, on| with_choice(now, DeskChoice::Background(on));
    let lines = || match seen.recv_timeout(WAIT).unwrap() {
        Seen::Said(said) => LINES.map(|entry| said.line(entry, "Sung")),
        Seen::Put(_) => panic!("another one"),
        Seen::Gone => panic!("it has gone"),
    };
    let named = |lines: &[Option<(String, bool)>], on: bool| -> Vec<String> {
        let lines = lines.iter().flatten().filter(|(_, enabled)| *enabled == on);
        lines.map(|(words, _)| words.clone()).collect()
    };
    board.put(&shown(&paused, false));
    board.put(&shown(&paused, true));
    let Ok(Seen::Put(hands)) = seen.recv_timeout(WAIT) else {
        panic!("there is none");
    };
    let all = named(&lines(), true);
    assert!(all[0].starts_with("One · "), "{all:?}");
    let rest = ["Play", "Next song", "Previous song", "Open Sung", "Quit"];
    assert_eq!(all[1..], rest);
    for entry in LINES {
        hands.press(entry);
    }
    let asked: Vec<_> = commands.try_iter().collect();
    assert_eq!(asked, [Command::Toggle, Command::Next, Command::Previous]);
    let asked: Vec<_> = wishes.try_iter().collect();
    assert_eq!(asked, [Wish::Open(None), Wish::Open(None), Wish::Quit]);
    // What it does not show is nothing to it.
    let louder = with_player(&paused, |player| player.volume = 0.9);
    board.put(&shown(&louder, true));
    let playing = with_player(&louder, |player| player.status = Status::Playing);
    board.put(&shown(&playing, true));
    assert_eq!(named(&lines(), true)[1], "Pause");
    let mut nothing = with_player(&paused, |player| player.track = None);
    nothing.library = Arc::default();
    board.put(&shown(&nothing, true));
    let still = ["Nothing is playing", "Play", "Next song", "Previous song"];
    assert_eq!(named(&lines(), false), still);
    board.put(&shown(&nothing, false));
    assert!(matches!(seen.recv_timeout(WAIT), Ok(Seen::Gone)));
}

/// The machines of the tests are not told to change to a battery, so this is about the first word.
#[test]
fn the_battery_is_told_while_somebody_wants_to_know() {
    let place = Place::start();
    let (_presence, board, commands) = place.serve();
    let wants = |on| with_choice(&paused(), DeskChoice::SavePower(on));
    for _ in 0..3 {
        board.put(&wants(true));
        let told = commands.recv_timeout(WAIT).unwrap();
        assert!(matches!(told, Command::OnBattery(_)), "{told:?}");
        board.put(&wants(false));
        until(&place, |now| now["status"] == "paused");
    }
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
            nobody,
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
    // The controls of Windows have some twenty threads of their own, which come one by one, and
    // keep 5 kB of each player that has joined them. Sung joins them once.
    assert_no_leak(200, 2048, |_| {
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
