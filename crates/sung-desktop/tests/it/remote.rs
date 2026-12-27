//! Steering and following the player from outside the window.

use std::io::Write;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use sung_desktop::{Order, Step, Switch, follow, pass_on, status};
use sung_model::{Command, Edit, Repeat, Snapshot, Status};
use sung_testkit::{State, snapshot};
use zbus::block_on;

use crate::mpris::{Bus, WAIT, WHO, with_player};

const PATH: &str = "/io/github/yappologistic/SungNext";
const NAME: &str = "io.github.yappologistic.SungNext";

fn json(line: &str) -> serde_json::Value {
    assert!(!line.contains('\n'));
    serde_json::from_str(line).unwrap()
}

/// Waits until the player says this of itself.
fn until(bus: &Bus, wanted: impl Fn(&serde_json::Value) -> bool) -> serde_json::Value {
    let begin = Instant::now();
    loop {
        let now = json(&status(WHO, Some(&bus.address)));
        if wanted(&now) {
            return now;
        }
        assert!(begin.elapsed() < WAIT, "{now}");
        std::thread::park_timeout(Duration::from_millis(2));
    }
}

/// A song at a minute, paused, at half the volume.
fn paused() -> Snapshot {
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
    let bus = Bus::start();
    let ask = |order: &Order| pass_on(WHO, Some(&bus.address), order);
    assert!(!ask(&Order::Next), "nobody is there");
    let (mpris, board, commands) = bus.serve();
    let now = paused();
    let track = now.player.track.clone().unwrap();
    let length = track.duration.unwrap();
    let liked = now.likes(&track.id);
    board.put(&now);
    until(&bus, |now| now["status"] == "paused");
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
    assert_eq!(json(&status(WHO, Some(&bus.address)))["status"], "closed");
}

/// Anybody in the session can call it with anything.
#[test]
fn what_makes_no_sense_is_refused_and_does_nothing() {
    let bus = Bus::start();
    let (_mpris, board, commands) = bus.serve();
    board.put(&paused());
    until(&bus, |now| now["status"] == "paused");
    let client = bus.client();
    let name = "org.mpris.MediaPlayer2.sung_test";
    macro_rules! ask {
        ($method:expr, $body:expr) => {
            block_on(client.call_method(Some(name), PATH, Some(NAME), $method, $body)).is_ok()
        };
    }
    for number in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(!ask!("Volume", &(number, false)) && !ask!("Seek", &(number, true)));
    }
    for word in ["", "ON", "yes", "x".repeat(100_000).as_str()] {
        assert!(!ask!("Like", &(word,)) && !ask!("Shuffle", &(word,)) && !ask!("Repeat", &(word,)));
    }
    assert!(ask!("Play", &(" ",)) && ask!("Queue", &("x".repeat(100_000),)));
    assert!(commands.try_recv().is_err());
    // The largest numbers there are lead to the ends.
    assert!(ask!("Seek", &(f64::MAX, true)) && ask!("Volume", &(f64::MAX, true)));
    assert!(commands.try_iter().all(|command| matches!(command,
        Command::Volume(volume) if (volume - 1.0).abs() < 1e-6)
        || matches!(command, Command::Seek(_))));
}

#[test]
fn the_line_says_what_plays() {
    let bus = Bus::start();
    let (_mpris, board, _commands) = bus.serve();
    let now = until(&bus, |now| now["status"] == "stopped");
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
    let now = until(&bus, |now| now["cover"].is_string());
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
    until(&bus, |now| now["liked"] == other.likes(&track.id));
}

/// Hands on whole lines until nobody takes them any more.
struct Lines(Sender<String>);

impl Write for Lines {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let text = String::from_utf8(bytes.to_vec()).unwrap();
        let sent = self.0.send(text);
        sent.map_err(|_| std::io::ErrorKind::BrokenPipe)?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The next whole line.
fn line(lines: &Receiver<String>) -> serde_json::Value {
    let mut whole = String::new();
    while !whole.ends_with('\n') {
        whole.push_str(&lines.recv_timeout(WAIT).unwrap());
    }
    json(whole.trim_end())
}

#[test]
fn whoever_follows_gets_a_line_for_each_change_and_when_it_comes_and_goes() {
    let bus = Bus::start();
    let (send, lines) = channel();
    let address = bus.address.clone();
    let follower = std::thread::spawn(move || follow(WHO, Some(&address), &mut Lines(send)));
    assert_eq!(line(&lines)["status"], "closed");
    let (mpris, board, _commands) = bus.serve();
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
    // Nor is what a stranger on the bus says in its name: the next line is that of the jump.
    let said = "{\"status\": \"stranger\"}";
    block_on(async {
        let stranger = zbus::connection::Builder::address(bus.address.as_str());
        let stranger = stranger.build().await.unwrap();
        let sent = stranger.emit_signal(None::<&str>, PATH, NAME, "Changed", &said);
        sent.await.unwrap();
    });
    // A jump is.
    board.put(&with_player(&now, |player| {
        player.volume = 0.25;
        player.clock.at += Duration::from_secs(20);
    }));
    assert_eq!(line(&lines)["position"], 80.0);
    drop(mpris);
    assert_eq!(line(&lines)["status"], "closed");
    let (_mpris, board, _commands) = bus.serve();
    assert_eq!(line(&lines)["status"], "stopped");
    // It ends when nobody reads it.
    drop(lines);
    board.put(&now);
    let ended = follower.join().unwrap().unwrap_err();
    assert_eq!(ended.kind(), std::io::ErrorKind::BrokenPipe);
}
