//! Outputs that come and go, told by a `PipeWire` of our own that nobody's sound goes through.
//!
//! The library finds its server through the environment, so the part that looks runs in a process
//! of its own, which is this test again under another name.

#![expect(
    clippy::disallowed_methods,
    reason = "a real server takes its time, and programs are how a test drives it"
)]

use std::fs;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use sung_audio::{Change, Output as _, Speakers};

const PATIENCE: Duration = Duration::from_secs(10);

/// Enough of a server for sinks that lead nowhere: no devices, no session manager.
const SERVER: &str = r"
context.properties = { core.daemon = true, core.name = pipewire-0, support.dbus = false }
context.spa-libs = {
    audio.convert.* = audioconvert/libspa-audioconvert
    audio.adapt = audioconvert/libspa-audioconvert
    support.* = support/libspa-support
}
context.modules = [
    { name = libpipewire-module-protocol-native }
    { name = libpipewire-module-metadata }
    { name = libpipewire-module-spa-node-factory }
    { name = libpipewire-module-client-node }
    { name = libpipewire-module-access }
    { name = libpipewire-module-adapter }
]
context.objects = [ { factory = metadata, args = { metadata.name = default } } ]
";

struct Server(Child);

impl Server {
    fn start(home: &Path) -> Self {
        let config = home.join("server.conf");
        fs::write(&config, SERVER).unwrap();
        let mut program = Command::new("pipewire");
        program.arg("-c").arg(&config);
        let child = inside(&mut program, home)
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let server = Self(child);
        let begin = Instant::now();
        while !home.join("pipewire-0").exists() {
            assert!(begin.elapsed() < PATIENCE, "the server did not start");
            std::thread::sleep(Duration::from_millis(10));
        }
        server
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

/// Points a program at the server in `home` and at no other.
fn inside<'a>(program: &'a mut Command, home: &Path) -> &'a mut Command {
    program
        .env("PIPEWIRE_RUNTIME_DIR", home)
        .env("XDG_RUNTIME_DIR", home)
        .env_remove("PIPEWIRE_REMOTE")
}

/// A sink that is there until this is dropped.
struct Sink(Child);

impl Sink {
    fn new(name: &str) -> Self {
        let mut program = Command::new("pw-cli");
        let child = program
            .args(["-m", "create-node", "adapter"])
            .arg(format!(
                "{{ factory.name=support.null-audio-sink node.name={name} media.class=Audio/Sink }}"
            ))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        Self(child)
    }
}

impl Drop for Sink {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

fn choose(name: &str) {
    let value = format!("{{ \"name\": \"{name}\" }}");
    let set = Command::new("pw-metadata")
        .args(["0", "default.audio.sink", &value, "Spa:String:JSON"])
        .stdout(Stdio::null())
        .status();
    assert!(set.unwrap().success());
}

/// What is told next that is not only that something changed.
fn pulled(inbox: &Receiver<Change>) -> (String, bool) {
    loop {
        if let Change::Pulled { id, system } = inbox.recv_timeout(PATIENCE).unwrap() {
            return (id.to_string(), system);
        }
    }
}

#[test]
fn a_sink_that_goes_is_told_with_whether_the_system_used_it() {
    let home = tempfile::tempdir().unwrap();
    let _server = Server::start(home.path());
    let mut again = Command::new(std::env::current_exe().unwrap());
    let args = [
        "--exact",
        "plugs::inside_the_server",
        "--ignored",
        "--nocapture",
    ];
    let output = inside(again.args(args), home.path())
        .env("SUNG_TEST_SERVER", home.path())
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success() && text.contains("1 passed"),
        "{text}{errors}"
    );
}

#[test]
#[ignore = "runs inside the test above"]
fn inside_the_server() {
    let runtime = std::env::var_os("PIPEWIRE_RUNTIME_DIR");
    let ours = std::env::var_os("SUNG_TEST_SERVER");
    assert!(
        ours.is_some() && runtime == ours,
        "not the machine's own server"
    );
    let (told, inbox) = channel();
    let mut speakers = Speakers;
    let watch = speakers.watch(Box::new(move |change| {
        told.send(change).ok();
    }));
    let desk = Sink::new("desk");
    assert_eq!(inbox.recv_timeout(PATIENCE), Ok(Change::Outputs));
    let headset = Sink::new("headset");
    assert_eq!(inbox.recv_timeout(PATIENCE), Ok(Change::Outputs));
    choose("headset");
    // The choice arrives by the same connection as what follows it, but from another program.
    std::thread::sleep(Duration::from_millis(200));
    let names: Vec<_> = speakers.devices().into_iter().map(|one| one.id).collect();
    drop(headset);
    let (id, system) = pulled(&inbox);
    assert!(system && id.ends_with("headset"), "{id}");
    assert!(
        names.iter().any(|name| **name == *id),
        "{id} has another name in the list: {names:?}"
    );
    drop(desk);
    let (id, system) = pulled(&inbox);
    assert!(!system && id.ends_with("desk"), "{id}");
    drop(watch);
}
