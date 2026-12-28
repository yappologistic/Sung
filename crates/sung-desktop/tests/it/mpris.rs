use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write as _};
use std::process::{Child, Command as Program, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use sung_desktop::{Board, Presence};
use sung_model::{Command, Repeat, Setting, Snapshot, Status};
use sung_testkit::{State, assert_no_leak, snapshot};
use zbus::block_on;
use zbus::{ObjectPath, OwnedVariant};

use crate::player::{COVER, Served, WAIT, WHO, inbox, with_player};
use crate::remote::{paused, until as until_it_says};

const NAME: &str = "org.mpris.MediaPlayer2.sung_test";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
/// The other interface, which knows what MPRIS has no words for.
const REMOTE_PATH: &str = "/io/github/yappologistic/SungNext";
const REMOTE: &str = "io.github.yappologistic.SungNext";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

/// A bus where only those are who came to it. The usual one starts the programs of the computer as
/// soon as somebody asks for them, such as its portal, and they outlive the test.
const ALONE: &str = "<busconfig>
<listen>unix:tmpdir=/tmp</listen>
<policy context='default'>
<allow send_destination='*' eavesdrop='true'/><allow eavesdrop='true'/><allow own='*'/>
</policy>
</busconfig>";

/// A bus of our own, so the tests neither need nor disturb the desktop's.
pub(crate) struct Bus {
    process: Child,
    pub(crate) address: String,
}

impl Bus {
    pub(crate) fn start() -> Self {
        let mut rules = tempfile::NamedTempFile::new().unwrap();
        rules.write_all(ALONE.as_bytes()).unwrap();
        let mut process = Program::new("dbus-daemon")
            .arg("--config-file")
            .arg(rules.path())
            .args(["--nofork", "--print-address"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut address = String::new();
        BufReader::new(process.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        let address = address.trim().to_owned();
        Self { process, address }
    }

    pub(crate) fn serve(&self) -> (Presence, Board, Receiver<Command>) {
        let (mpris, board, commands, _) = self.serve_window();
        (mpris, board, commands)
    }

    /// The same with what is asked of the window.
    pub(crate) fn serve_window(&self) -> Served {
        Self::serve_at(&self.address)
    }

    /// The same in a process that did not start the bus.
    pub(crate) fn serve_at(address: &str) -> Served {
        let board = Board::default();
        let ((send, commands), (wish, wishes)) = (inbox(), inbox());
        let (place, cover) = (Some(address), |_: &_| Some(COVER.into()));
        let presence = Presence::start(WHO, place, board.clone(), send, wish, cover);
        (presence.unwrap(), board, commands, wishes)
    }

    pub(crate) fn client(&self) -> zbus::Connection {
        block_on(zbus::connection::Builder::address(&*self.address).build()).unwrap()
    }

    /// Says something in the name of the player.
    pub(crate) fn is_spoken_for(&self) {
        let said = "{\"status\": \"stranger\"}";
        let sent = async {
            let client = self.client();
            client
                .emit_signal(None::<&str>, REMOTE_PATH, REMOTE, "Changed", &said)
                .await
        };
        block_on(sent).unwrap();
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// Every signal the player sends, as its name and the names of the properties in it.
fn signals(client: &zbus::Connection) -> Receiver<(String, HashMap<String, OwnedVariant>)> {
    let rule = format!("type='signal',path='{PATH}'");
    let args = (rule.as_str(),);
    let bus = "org.freedesktop.DBus";
    let call = client.call_method(
        Some(bus),
        "/org/freedesktop/DBus",
        Some(bus),
        "AddMatch",
        &args,
    );
    block_on(call).unwrap();
    let mut stream = zbus::MessageStream::from(client);
    let (send, inbox) = channel();
    std::thread::spawn(move || {
        while let Some(Ok(message)) = block_on(next(&mut stream)) {
            let member = message.header().member().map(ToString::to_string);
            let member = member.unwrap_or_default();
            let body = message.body();
            let known = match &*member {
                "PropertiesChanged" => {
                    let (_, changed, _): (String, HashMap<String, OwnedVariant>, Vec<String>) =
                        body.deserialize().unwrap();
                    changed
                }
                "Seeked" => HashMap::new(),
                _ => continue,
            };
            if send.send((member, known)).is_err() {
                return;
            }
        }
    });
    inbox
}

pub(crate) async fn next(stream: &mut zbus::MessageStream) -> Option<zbus::Result<zbus::Message>> {
    std::future::poll_fn(|context| {
        let stream = std::pin::Pin::new(&mut *stream);
        zbus::export::futures_core::Stream::poll_next(stream, context)
    })
    .await
}

/// The names of what changed until `last` is among them.
fn until(inbox: &Receiver<(String, HashMap<String, OwnedVariant>)>, last: &str) -> Vec<String> {
    let mut seen = Vec::new();
    loop {
        let (member, changed) = inbox.recv_timeout(WAIT).unwrap();
        if changed.is_empty() {
            seen.push(member);
        }
        seen.extend(changed.into_keys());
        if seen.iter().any(|name| name == last) {
            return seen;
        }
    }
}

fn get<T>(client: &zbus::Connection, property: &str) -> T
where
    T: TryFrom<OwnedVariant>,
    T::Error: std::fmt::Debug,
{
    let args = (PLAYER, property);
    let answer = client.call_method(Some(NAME), PATH, Some(PROPERTIES), "Get", &args);
    let value: OwnedVariant = block_on(answer).unwrap().body().deserialize().unwrap();
    value.try_into().unwrap()
}

fn call<B>(client: &zbus::Connection, method: &str, body: &B)
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    block_on(client.call_method(Some(NAME), PATH, Some(PLAYER), method, body)).unwrap();
}

#[test]
fn the_shell_sees_the_song_and_only_what_changed() {
    let bus = Bus::start();
    let (_mpris, board, _commands) = bus.serve();
    let client = bus.client();
    let signals = signals(&client);
    assert_eq!(get::<String>(&client, "PlaybackStatus"), "Stopped");

    let playing = snapshot(State::Playing);
    let track = playing.player.track.clone().unwrap();
    board.put(&playing);
    let first = until(&signals, "PlaybackStatus");
    assert!(first.contains(&"Metadata".into()), "{first:?}");
    assert!(first.contains(&"CanSeek".into()), "{first:?}");
    // The cover comes after, as an address without a bare space. It is the last thing to be said.
    until(&signals, "Metadata");
    let metadata: HashMap<String, OwnedVariant> = get(&client, "Metadata");
    let text = |name: &str| String::try_from(metadata[name].try_clone().unwrap()).unwrap();
    assert_eq!(text("xesam:title"), *track.title);
    assert_eq!(text("mpris:artUrl"), "file:///tmp/a%20cover.jpg");
    let length = i64::try_from(metadata["mpris:length"].try_clone().unwrap()).unwrap();
    assert_eq!(
        u128::try_from(length).unwrap(),
        track.duration.unwrap().as_micros()
    );

    // The same again says nothing; a pause says one thing.
    board.put(&playing);
    let paused = with_player(&playing, |player| player.status = Status::Paused);
    board.put(&paused);
    assert_eq!(until(&signals, "PlaybackStatus"), ["PlaybackStatus"]);

    // Going elsewhere in the song is announced on its own.
    let elsewhere = with_player(&paused, |player| player.clock.at += Duration::from_secs(30));
    board.put(&elsewhere);
    assert_eq!(until(&signals, "Seeked"), ["Seeked"]);

    // So is another speed, which a song that another program plays does not have.
    let mut faster = elsewhere;
    Arc::make_mut(&mut faster.settings).speed = 150;
    board.put(&faster);
    assert_eq!(until(&signals, "Rate"), ["Rate"]);
    assert!((get::<f64>(&client, "Rate") - 1.5).abs() < 1e-9);
    let theirs = with_player(&faster, |player| {
        let track = player.track.as_mut().unwrap();
        Arc::make_mut(track).source = sung_model::Source::AppleMusic;
    });
    board.put(&theirs);
    until(&signals, "Rate");
    assert!((get::<f64>(&client, "Rate") - 1.0).abs() < 1e-9);
}

/// The shell does not pass on the key of a player that says it cannot play.
#[test]
fn it_can_play_when_there_is_a_song_or_a_library() {
    let bus = Bus::start();
    let (_mpris, board, commands) = bus.serve();
    let client = bus.client();
    let signals = signals(&client);
    assert!(!get::<bool>(&client, "CanPlay"));
    let library = with_player(&snapshot(State::Paused), |player| player.track = None);
    board.put(&library);
    until(&signals, "CanPlay");
    assert!(get::<bool>(&client, "CanPlay"));
    assert!(!get::<bool>(&client, "CanGoNext"));
    call(&client, "PlayPause", &());
    assert_eq!(commands.recv_timeout(WAIT).unwrap(), Command::Toggle);
    let mut nothing = library;
    nothing.library = Arc::default();
    board.put(&nothing);
    until(&signals, "CanPlay");
    assert!(!get::<bool>(&client, "CanPlay"));
}

#[test]
fn what_the_shell_asks_for_arrives() {
    let bus = Bus::start();
    let (_mpris, board, commands) = bus.serve();
    let client = bus.client();
    let signals = signals(&client);
    let paused = with_player(&snapshot(State::Paused), |player| {
        player.clock.at = Duration::from_secs(60);
        player.clock.rate = 0.0;
    });
    let length = paused.player.track.as_ref().unwrap().duration.unwrap();
    let current = paused.queue.items[paused.queue.current.unwrap()].key;
    board.put(&paused);
    until(&signals, "PlaybackStatus");
    let next = || commands.recv_timeout(WAIT).unwrap();

    call(&client, "PlayPause", &());
    assert_eq!(next(), Command::Toggle);
    call(&client, "Play", &());
    assert_eq!(next(), Command::Resume);
    call(&client, "Stop", &());
    assert_eq!(next(), Command::Pause);
    call(&client, "Next", &());
    assert_eq!(next(), Command::Next);
    call(&client, "Seek", &-10_000_000_i64);
    assert_eq!(next(), Command::Seek(Duration::from_secs(50)));
    call(&client, "Seek", &-100_000_000_i64);
    assert_eq!(next(), Command::Seek(Duration::ZERO));
    call(&client, "Seek", &i64::try_from(length.as_micros()).unwrap());
    assert_eq!(next(), Command::Next);

    let here = ObjectPath::try_from(format!("/org/mpris/MediaPlayer2/track/{current}")).unwrap();
    let gone = ObjectPath::try_from("/org/mpris/MediaPlayer2/track/999999").unwrap();
    call(&client, "SetPosition", &(gone, 5_000_000_i64));
    call(&client, "SetPosition", &(here.clone(), i64::MAX));
    call(&client, "SetPosition", &(here, 5_000_000_i64));
    assert_eq!(next(), Command::Seek(Duration::from_secs(5)));

    let set = |name: &str, value: zbus::Variant<'_>| {
        let args = (PLAYER, name, value);
        block_on(client.call_method(Some(NAME), PATH, Some(PROPERTIES), "Set", &args))
    };
    set("Volume", 7.0_f64.into()).unwrap();
    assert_eq!(next(), Command::Volume(1.0));
    set("LoopStatus", "Track".into()).unwrap();
    assert_eq!(next(), Command::Repeat(Repeat::One));
    assert!(set("LoopStatus", "Sideways".into()).is_err());
    for (rate, percent) in [(1.25, 125), (9.0, 200), (-1.0, 50)] {
        set("Rate", rate.into()).unwrap();
        assert_eq!(next(), Command::Set(Setting::Speed(percent)));
    }
    set("Rate", 0.0_f64.into()).unwrap();
    assert_eq!(next(), Command::Pause);
}

#[test]
fn soak_joining_and_leaving_the_bus_leaves_nothing_behind() {
    let bus = Bus::start();
    let playing = snapshot(State::Playing);
    assert_no_leak(40, 2048, |round| {
        let (mpris, board, _commands) = bus.serve();
        for step in 0..10 {
            board.put(&with_player(&playing, |player| {
                player.shuffle = (round + step) % 2 == 0;
            }));
        }
        drop(mpris);
    });
}

/// Stands in for the program that shows notifications: what it is asked for is written down.
struct Shows {
    said: parking_lot::Mutex<std::sync::mpsc::Sender<Notice>>,
}

#[derive(Debug)]
struct Notice {
    who: (String, String),
    actions: Vec<String>,
    stays: i32,
    replaces: u32,
    title: String,
    body: String,
    hints: HashMap<String, OwnedVariant>,
}

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Shows {
    #[expect(clippy::too_many_arguments, reason = "the specification has them")]
    fn notify(
        &self,
        app: String,
        replaces: u32,
        icon: String,
        title: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedVariant>,
        stays: i32,
    ) -> u32 {
        let notice = Notice {
            who: (app, icon),
            actions,
            stays,
            replaces,
            title,
            body,
            hints,
        };
        self.said.lock().send(notice).unwrap();
        7
    }
}

/// Another song in the player, as the next row of the queue.
fn on_row(from: &Snapshot, row: usize, title: &str) -> Snapshot {
    let mut now = with_player(from, |player| {
        player.status = Status::Playing;
        let track = Arc::make_mut(player.track.as_mut().unwrap());
        track.title = title.into();
    });
    Arc::make_mut(&mut now.queue).current = Some(row);
    now
}

#[test]
fn a_song_that_begins_is_announced_once_and_only_if_that_is_wanted() {
    let bus = Bus::start();
    let (send, notices) = channel();
    let said = parking_lot::Mutex::new(send);
    let _shows = block_on(
        zbus::connection::Builder::address(&*bus.address)
            .name("org.freedesktop.Notifications")
            .serve_at("/org/freedesktop/Notifications", Shows { said })
            .build(),
    )
    .unwrap();
    let (_mpris, board, _commands) = bus.serve();
    let mut wanted = snapshot(State::Playing);
    Arc::make_mut(&mut wanted.settings).notifications = true;
    assert!(wanted.queue.items.len() >= 6);
    // What was put is looked at in turn, but one put soon after another takes its place. So each
    // is waited for on the bus.
    let client = bus.client();
    let shown = |now: &Snapshot| {
        board.put(now);
        let title = now.player.track.as_ref().unwrap().title.to_string();
        let status = format!("{:?}", now.player.status);
        let begin = std::time::Instant::now();
        loop {
            let metadata: HashMap<String, OwnedVariant> = get(&client, "Metadata");
            let there = metadata.get("xesam:title").is_some_and(|value| {
                String::try_from(value.try_clone().unwrap()).unwrap() == title
            });
            if there && get::<String>(&client, "PlaybackStatus") == status {
                return;
            }
            assert!(begin.elapsed() < WAIT);
        }
    };

    // The song that is there at the start, paused, says nothing. Once it plays it does.
    let first = on_row(&wanted, 0, "First");
    shown(&with_player(&first, |player| {
        player.status = Status::Paused;
    }));
    shown(&first);
    let notice = notices.recv_timeout(WAIT).unwrap();
    assert_eq!((&*notice.title, notice.replaces), ("First", 0));
    assert_eq!(notice.who, ("Sung".to_owned(), "sung-test".to_owned()));
    assert!(notice.actions.is_empty() && notice.stays == 5_000);
    let hint = |name: &str| notice.hints[name].try_clone().unwrap();
    assert_eq!(
        String::try_from(hint("image-path")).unwrap(),
        "file:///tmp/a%20cover.jpg"
    );
    assert!(bool::try_from(hint("suppress-sound")).unwrap());

    // Neither a pause nor its end is another song.
    shown(&with_player(&first, |player| {
        player.status = Status::Paused;
    }));
    shown(&first);
    // Tags of a song's names are letters, and a name without end has one.
    let endless = "x".repeat(5_000);
    let second = with_player(&on_row(&wanted, 1, &endless), |player| {
        let track = Arc::make_mut(player.track.as_mut().unwrap());
        let mut artist = track.artists[0].clone();
        artist.name = "<b>R&B</b>".into();
        track.artists = [artist].into();
    });
    board.put(&second);
    let notice = notices.recv_timeout(WAIT).unwrap();
    assert_eq!(notice.title.len(), 200);
    assert_eq!(notice.body, "&lt;b&gt;R&amp;B&lt;/b&gt;");
    assert_eq!(notice.replaces, 7, "the last one is replaced");

    // Not in private, not when it is turned off, and not later about the same song.
    let private = with_player(&on_row(&wanted, 2, "Private"), |player| {
        player.private = true;
    });
    shown(&private);
    shown(&with_player(&private, |player| player.private = false));
    let mut off = on_row(&wanted, 3, "Off");
    Arc::make_mut(&mut off.settings).notifications = false;
    shown(&off);
    shown(&on_row(&wanted, 3, "Off"));
    // The same title again is another row.
    board.put(&on_row(&wanted, 4, "Off"));
    let notice = notices.recv_timeout(WAIT).unwrap();
    assert_eq!(notice.title, "Off");
    assert!(notices.try_recv().is_err());
}

/// Anybody in the session can call it with anything.
#[test]
fn what_makes_no_sense_is_refused_and_does_nothing() {
    let bus = Bus::start();
    let (_mpris, board, commands) = bus.serve();
    board.put(&paused());
    until_it_says(&bus, |now| now["status"] == "paused");
    let client = bus.client();
    macro_rules! ask {
        ($method:expr, $body:expr) => {
            block_on(client.call_method(Some(NAME), REMOTE_PATH, Some(REMOTE), $method, $body))
                .is_ok()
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
    let length = paused().player.track.as_ref().unwrap().duration.unwrap();
    let asked: Vec<_> = commands.try_iter().collect();
    assert_eq!(asked, [Command::Seek(length), Command::Volume(1.0)]);
}
