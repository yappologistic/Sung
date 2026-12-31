//! The desktop's player controls while nobody draws the window: on another workspace a window
//! gets no frames, and whatever waits for one stands still.

use std::io::{BufRead as _, BufReader};
use std::process::{Child, Command as Program, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use sung_app::{Bell, Board, OnDesktop};
use sung_model::{Command, Origin, Source, Status, Track, TrackId};
use sung_state::{Engine, Parts, Paths, Tape};
use zbus::{OwnedVariant, block_on};

const NAME: &str = "org.mpris.MediaPlayer2.sung_next";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const PATIENCE: Duration = Duration::from_secs(20);

/// A bus of our own, that starts no other programs, as the system's would.
pub(crate) struct Bus(Child, String);

const RULES: &str = r#"<busconfig>
  <type>session</type>
  <listen>unix:tmpdir=/tmp</listen>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>"#;

impl Bus {
    pub(crate) fn start() -> Self {
        let rules = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(rules.path(), RULES).unwrap();
        let mut process = Program::new("dbus-daemon")
            .args(["--nofork", "--print-address", "--config-file"])
            .arg(rules.path())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut address = String::new();
        let output = process.stdout.take().unwrap();
        BufReader::new(output).read_line(&mut address).unwrap();
        Self(process, address.trim().to_owned())
    }

    pub(crate) fn address(&self) -> &str {
        &self.1
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

fn get(client: &zbus::Connection, property: &str) -> OwnedVariant {
    let properties = Some("org.freedesktop.DBus.Properties");
    let args = (PLAYER, property);
    let answer = client.call_method(Some(NAME), PATH, properties, "Get", &args);
    block_on(answer).unwrap().body().deserialize().unwrap()
}

/// Whether the program shows its player controls on the bus of `client`.
pub(crate) fn is_there(client: &zbus::Connection) -> bool {
    let bus = "org.freedesktop.DBus";
    let answer = client.call_method(Some(bus), "/", Some(bus), "NameHasOwner", &(NAME,));
    block_on(answer).unwrap().body().deserialize().unwrap()
}

/// How long it took until this was so.
pub(crate) fn until(what: &str, wanted: impl Fn() -> bool) -> Duration {
    let begin = Instant::now();
    while !wanted() {
        assert!(begin.elapsed() < PATIENCE, "never: {what}");
        std::thread::park_timeout(Duration::from_millis(2));
    }
    begin.elapsed()
}

#[test]
fn the_controls_follow_the_music_while_the_window_is_never_drawn() {
    let home = tempfile::tempdir().unwrap();
    let file = home.path().join("tone.wav");
    let made = Program::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-f", "lavfi", "-i"])
        .arg("sine=440:r=48000:d=30")
        .arg(&file)
        .status();
    assert!(made.unwrap().success());
    let song = Arc::new(Track {
        id: TrackId("local_tone".into()),
        source: Source::Local,
        remote: file.to_str().unwrap().into(),
        title: "Tone".into(),
        artists: Vec::new(),
        album: None,
        duration: Some(Duration::from_secs(30)),
        art: None,
        explicit: false,
    });
    let (bus, tape, board) = (Bus::start(), Tape::default(), Board::default());
    let parts = Parts {
        python: "/no/python".into(),
        site: None,
        pictures: None,
        ..Parts::installed().with_output(tape.clone())
    };
    let told = board.clone();
    let engine = Engine::start_with(Paths::under(home.path()), parts, move |now| told.put(now));
    let engine = engine.unwrap();
    let app = OnDesktop::new(
        engine.clone(),
        Some(bus.address()),
        board,
        Bell::default(),
        None,
    );
    let client = zbus::connection::Builder::address(bus.address()).build();
    let client = block_on(client).unwrap();
    let status = || String::try_from(get(&client, "PlaybackStatus")).unwrap();
    let position = || i64::try_from(get(&client, "Position")).unwrap();

    engine.send(Command::Play {
        tracks: vec![song],
        start: 0,
        origin: Origin::Manual,
    });
    engine.send(Command::Pause);
    let paused = || engine.snapshot().player.status == Status::Paused;
    until("the song is there and paused", paused);
    until("the controls say so", || status() == "Paused");

    // Nothing here asks `app` for a snapshot, as nothing does on another workspace.
    let play = client.call_method(Some(NAME), PATH, Some(PLAYER), "Play", &());
    block_on(play).unwrap();
    until("the engine plays", || {
        tape.pull(480);
        let now = engine.snapshot().player;
        now.status == Status::Playing && now.clock.rate > 0.0
    });
    let late = until("the controls say so", || status() == "Playing");
    assert!(late < Duration::from_millis(200), "{late:?} behind");
    let from = position();
    until("the position moves", || position() > from + 50_000);
    drop(app);
}
