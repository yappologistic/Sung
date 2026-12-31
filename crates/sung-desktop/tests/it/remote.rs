//! Steering and following the player from outside the window.

use std::io::{ErrorKind, Write};
use std::process::{Command as Program, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use sung_desktop::Wish;
use sung_desktop::{Order, Step, Switch, follow, pass_on, quit, status};
use sung_model::{Command, Edit, Repeat, Snapshot, Status};
use sung_testkit::{State, snapshot};

use crate::Place;
use crate::player::{WAIT, WHO, with_player};

fn json(line: &str) -> serde_json::Value {
    assert!(!line.contains('\n'));
    serde_json::from_str(line).unwrap()
}

/// Waits until the player says this of itself.
pub(crate) fn until(
    place: &Place,
    wanted: impl Fn(&serde_json::Value) -> bool,
) -> serde_json::Value {
    let begin = Instant::now();
    loop {
        let now = json(&status(WHO, Some(&place.address)));
        if wanted(&now) {
            return now;
        }
        assert!(begin.elapsed() < WAIT, "{now}");
        std::thread::park_timeout(Duration::from_millis(2));
    }
}

/// A song at a minute, paused, at half the volume.
pub(crate) fn paused() -> Snapshot {
    with_player(&snapshot(State::Paused), |player| {
        player.clock.at = Duration::from_secs(60);
        player.clock.rate = 0.0;
        player.volume = 0.5;
        player.shuffle = false;
        player.repeat = Repeat::Off;
    })
}

#[test]
fn a_player_that_is_there_does_what_another_start_asks() {
    let place = Place::start();
    let ask = |order: &Order| pass_on(WHO, Some(&place.address), order);
    assert!(!ask(&Order::Next), "nobody is there");
    let (mpris, board, commands) = place.serve();
    let now = paused();
    let track = now.player.track.clone().unwrap();
    let length = track.duration.unwrap();
    let liked = now.likes(&track.id);
    board.put(&now);
    until(&place, |now| now["status"] == "paused");
    let seconds = |seconds| Some(Command::Seek(Duration::from_secs(seconds)));
    let to = |switch| if switch { Switch::On } else { Switch::Off };
    for (order, command) in [
        (Order::Toggle, Some(Command::Toggle)),
        (Order::Resume, Some(Command::Resume)),
        (Order::Next, Some(Command::Next)),
        (Order::Previous, Some(Command::Previous)),
        (Order::Volume(Step::To(40.0)), Some(Command::Volume(0.4))),
        (Order::Volume(Step::By(-25.0)), Some(Command::Volume(0.25))),
        (Order::Volume(Step::By(900.0)), Some(Command::Volume(1.0))),
        (Order::Volume(Step::By(-900.0)), Some(Command::Volume(0.0))),
        (Order::Seek(Step::To(10.0)), seconds(10)),
        (Order::Seek(Step::By(-15.0)), seconds(45)),
        (Order::Seek(Step::By(-90.0)), seconds(0)),
        (Order::Seek(Step::To(1e9)), Some(Command::Seek(length))),
        (Order::Shuffle(Switch::Turn), Some(Command::Shuffle(true))),
        (Order::Shuffle(Switch::Off), None),
        (Order::Repeat(None), Some(Command::Repeat(Repeat::All))),
        (
            Order::Repeat(Some(Repeat::One)),
            Some(Command::Repeat(Repeat::One)),
        ),
        (
            Order::Like(Switch::Turn),
            Some(Command::Edit(Edit::Like(Arc::clone(&track), !liked))),
        ),
        (Order::Like(to(liked)), None),
        (
            Order::Play(" two words ".into()),
            Some(Command::PlayFound {
                words: "two words".into(),
                queue: false,
            }),
        ),
        (
            Order::Queue("https://youtu.be/aaaaaaaaaaa".into()),
            Some(Command::PlayFound {
                words: "https://youtu.be/aaaaaaaaaaa".into(),
                queue: true,
            }),
        ),
        (Order::Play("x".repeat(501)), None),
    ] {
        assert!(ask(&order), "{order:?}");
        // The answer comes after the command.
        assert_eq!(commands.try_recv().ok(), command, "{order:?}");
    }
    drop(mpris);
    assert!(!ask(&Order::Next), "it has gone");
    assert!(!pass_on(WHO, Some("unix:path=/none"), &Order::Next));
    assert_eq!(json(&status(WHO, Some(&place.address)))["status"], "closed");
}

/// Where the player of the next test is to be found, and the file it writes last.
const PLAYER: [&str; 2] = ["SUNG_TEST_PLAYER", "SUNG_TEST_LAST"];

#[test]
fn a_player_that_is_told_to_end_has_ended_by_then() {
    #[expect(
        clippy::disallowed_methods,
        reason = "this is how the run knows itself"
    )]
    if let [Some(address), Some(last)] = PLAYER.map(std::env::var_os) {
        let (presence, _board, _commands, wishes) = Place::serve_at(address.to_str().unwrap());
        assert_eq!(wishes.recv().unwrap(), Wish::Quit);
        drop(presence);
        // There is a library to close.
        std::thread::park_timeout(Duration::from_millis(300));
        std::fs::write(last, "").unwrap();
        return;
    }
    let place = Place::start();
    let end = |within| quit(WHO, Some(&place.address), within);
    end(WAIT).unwrap();
    let folder = tempfile::tempdir().unwrap();
    let last = folder.path().join("last");
    let name = "remote::a_player_that_is_told_to_end_has_ended_by_then";
    let mut player = Program::new(std::env::current_exe().unwrap());
    player.args(["--exact", name]).stdout(Stdio::null());
    let mut player = player
        .env(PLAYER[0], &place.address)
        .env(PLAYER[1], &last)
        .spawn()
        .unwrap();
    until(&place, |now| now["status"] != "closed");
    end(WAIT).unwrap();
    assert!(last.exists(), "it still runs");
    assert!(player.wait().unwrap().success());
    end(WAIT).unwrap();

    // One that does not listen is given up.
    let (_presence, _board, _commands, wishes) = place.serve_window();
    let given_up = end(Duration::from_millis(50)).unwrap_err();
    assert_eq!(given_up.kind(), ErrorKind::TimedOut);
    // On a slow computer it is given up before the other side has read it.
    assert_eq!(wishes.recv_timeout(WAIT), Ok(Wish::Quit));
}

#[test]
fn the_line_says_what_plays() {
    let place = Place::start();
    let (_mpris, board, _commands) = place.serve();
    let now = until(&place, |now| now["status"] == "stopped");
    assert_eq!(
        (&now["title"], &now["text"]),
        (&serde_json::Value::Null, &"".into())
    );
    let playing = with_player(&paused(), |player| {
        player.status = Status::Playing;
        // What would end a line, or a string in one.
        Arc::make_mut(player.track.as_mut().unwrap()).title = "a \"b\"\nc".into();
    });
    board.put(&playing);
    // The cover comes a moment after the rest.
    let now = until(&place, |now| now["cover"].is_string());
    let track = playing.player.track.as_ref().unwrap();
    assert_eq!(now["status"], "playing");
    assert_eq!(now["title"], "a \"b\"\nc");
    assert_eq!(now["artist"], *track.artist_line());
    assert_eq!(now["position"], 60.0);
    assert_eq!(now["length"], track.duration.unwrap().as_secs_f64());
    assert_eq!(
        (&now["volume"], &now["repeat"]),
        (&50.into(), &"off".into())
    );
    assert_eq!(now["liked"], playing.likes(&track.id));
    assert_eq!(now["queue"][1], playing.queue.items.len());
    assert_eq!(now["queue"][0], playing.queue.current.unwrap() + 1);
    assert_eq!(now["class"], "playing");
    // Liking it changes nothing of the player.
    let mut other = playing.clone();
    let library = Arc::make_mut(&mut other.library);
    library.liked = if playing.likes(&track.id) {
        Arc::new([])
    } else {
        Arc::new([Arc::clone(track)])
    };
    board.put(&other);
    until(&place, |now| now["liked"] == other.likes(&track.id));
}

/// Hands on whole lines until nobody takes them any more.
pub(crate) struct Lines(pub(crate) Sender<String>);

impl Write for Lines {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let text = String::from_utf8(bytes.to_vec()).unwrap();
        let sent = self.0.send(text);
        sent.map_err(|_| ErrorKind::BrokenPipe)?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The next whole line.
pub(crate) fn line(lines: &Receiver<String>) -> serde_json::Value {
    let mut whole = String::new();
    while !whole.ends_with('\n') {
        whole.push_str(&lines.recv_timeout(WAIT).unwrap());
    }
    json(whole.trim_end())
}

#[test]
fn whoever_follows_gets_a_line_for_each_change_and_when_it_comes_and_goes() {
    let place = Place::start();
    let (send, lines) = channel();
    let address = place.address.clone();
    let follower = std::thread::spawn(move || follow(WHO, Some(&address), &mut Lines(send)));
    assert_eq!(line(&lines)["status"], "closed");
    let (mpris, board, _commands) = place.serve();
    assert_eq!(line(&lines)["status"], "stopped");
    let now = paused();
    board.put(&now);
    assert_eq!(line(&lines)["status"], "paused");
    assert!(line(&lines)["cover"].is_string());
    // Time that goes by is no change, and neither is a level that nobody is told of.
    board.put(&with_player(&now, |player| {
        player.clock.at += Duration::from_millis(300);
    }));
    #[expect(
        clippy::disallowed_methods,
        reason = "that nothing happens takes a while"
    )]
    std::thread::sleep(Duration::from_millis(100));
    board.put(&with_player(&now, |player| player.volume = 0.25));
    assert_eq!(line(&lines)["volume"], 25);
    // Nor is what a stranger says in its name: the next line is that of the jump.
    place.is_spoken_for();
    // A jump is.
    board.put(&with_player(&now, |player| {
        player.volume = 0.25;
        player.clock.at += Duration::from_secs(20);
    }));
    assert_eq!(line(&lines)["position"], 80.0);
    drop(mpris);
    assert_eq!(line(&lines)["status"], "closed");
    let (_mpris, board, _commands) = place.serve();
    assert_eq!(line(&lines)["status"], "stopped");
    // It ends when nobody reads it.
    drop(lines);
    board.put(&now);
    let ended = follower.join().unwrap().unwrap_err();
    assert_eq!(ended.kind(), ErrorKind::BrokenPipe);
}
