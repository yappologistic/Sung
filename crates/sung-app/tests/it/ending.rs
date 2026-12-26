//! The program as a whole: told to stop from outside, as when the session ends, started twice, and
//! started where it cannot run.
//!
//! What it did last has to be on the disk when it stops. The library shows whether it was closed or just
//! left: SQLite removes the file of changes beside it when it is closed.

use std::cell::RefCell;
use std::collections::HashMap;
use std::os::unix::net::UnixListener;
use std::os::unix::process::ExitStatusExt as _;
use std::path::Path;
use std::process::{Command as Program, Output, Stdio};
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use zbus::OwnedVariant;

use crate::desktop::{Bus, is_there, until};

/// The program with an empty library in `home`, unless one is there. `screen` is all it can reach
/// besides `bus`.
fn sung(home: &Path, screen: &Path, bus: &Bus) -> Program {
    let runtime = screen.parent().unwrap();
    let mut program = Program::new(env!("CARGO_BIN_EXE_sung-rs"));
    program
        .env("SUNG_NEXT_HOME", home)
        .env("HOME", home)
        .env("XDG_RUNTIME_DIR", runtime)
        .env("PIPEWIRE_RUNTIME_DIR", runtime)
        .env("PULSE_SERVER", "/none")
        .env("WAYLAND_DISPLAY", screen)
        .env("DBUS_SESSION_BUS_ADDRESS", bus.address())
        .env_remove("DISPLAY")
        .stderr(Stdio::null());
    program
}

#[test]
fn a_signal_closes_the_library_before_the_program_ends() {
    let home = tempfile::tempdir().unwrap();
    // A screen that takes the call and never answers, so no window opens, and no sound server.
    let screen = home.path().join("screen");
    let _screen = UnixListener::bind(&screen).unwrap();
    let bus = Bus::start();
    let client = zbus::connection::Builder::address(bus.address()).build();
    let client = zbus::block_on(client).unwrap();
    for signal in ["TERM", "INT", "HUP"] {
        let program = sung(home.path(), &screen, &bus).spawn();
        let program = RefCell::new(program.unwrap());
        let changes = home.path().join("data/sung-next/library.db-wal");
        // It looks after signals before it shows its controls. One that comes sooner ends it as it
        // ends any program, and the library, which has not changed yet, bears that.
        until("the program has started", || is_there(&client));
        assert!(changes.exists(), "{signal}: the library is not open");
        let id = program.borrow().id().to_string();
        let sent = Program::new("kill").args(["-s", signal, &id]).status();
        assert!(sent.unwrap().success());
        // How long it takes is the machine's affair. That it ends by itself is the program's.
        let ended = RefCell::new(None);
        until("the program has ended", || {
            *ended.borrow_mut() = program.borrow_mut().try_wait().unwrap();
            ended.borrow().is_some()
        });
        let status = ended.into_inner().unwrap();
        assert!(status.signal().is_some(), "{signal}: {status}");
        assert!(!changes.exists(), "{signal}: the library was not closed");
    }
}

#[test]
fn a_second_start_goes_to_the_first_unless_it_has_another_library() {
    let runtime = tempfile::tempdir().unwrap();
    let [home, elsewhere] = [(); 2].map(|()| tempfile::tempdir().unwrap());
    let screen = runtime.path().join("screen");
    let _screen = UnixListener::bind(&screen).unwrap();
    let bus = Bus::start();
    let library = |home: &Path| home.join("data/sung-next/library.db-wal").exists();
    let mut first = sung(home.path(), &screen, &bus).spawn().unwrap();
    until("the program has started", || library(home.path()));
    let mut second = sung(home.path(), &screen, &bus);
    let second = second
        .arg("https://music.youtube.com/watch?v=aaaaaaaaaaa")
        .spawn();
    let second = RefCell::new(second.unwrap());
    let mut other = sung(elsewhere.path(), &screen, &bus).spawn().unwrap();
    let ended = RefCell::new(None);
    until("the second has handed its link over", || {
        *ended.borrow_mut() = second.borrow_mut().try_wait().unwrap();
        ended.borrow().is_some()
    });
    until("the other has started", || library(elsewhere.path()));
    let left = [first.try_wait().unwrap(), other.try_wait().unwrap()];
    for program in [&mut first, &mut other] {
        program.kill().unwrap();
        program.wait().unwrap();
    }
    assert!(ended.into_inner().unwrap().success());
    assert_eq!(left, [None, None], "one of them did not stay");
}

/// What the lines of a launcher and the keys of a desktop ask for reaches the player that runs, and
/// no second one starts.
#[test]
fn a_word_goes_to_the_player_that_runs() {
    let runtime = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let screen = runtime.path().join("screen");
    let _screen = UnixListener::bind(&screen).unwrap();
    let bus = Bus::start();
    let ask = |word: &str| {
        let output = sung(home.path(), &screen, &bus).arg(word).output();
        let output = output.unwrap();
        (
            output.status.success(),
            String::from_utf8(output.stdout).unwrap(),
        )
    };
    // These need no library and leave none behind.
    let (done, help) = ask("--help");
    assert!(done && help.contains("--play-pause"), "{help}");
    let (done, version) = ask("--version");
    let number = env!("CARGO_PKG_VERSION");
    assert!(done && version == format!("Sung {number}\n"), "{version}");
    assert!(!ask("--nxet").0);
    assert!(!home.path().join("data").exists());

    let client = zbus::connection::Builder::address(bus.address()).build();
    let client = zbus::block_on(client).unwrap();
    let mut first = sung(home.path(), &screen, &bus).spawn().unwrap();
    until("the program has started", || is_there(&client));
    let said = ["--next", "--play-pause", "--previous"].map(|word| ask(word).0);
    let left = first.try_wait().unwrap();
    first.kill().unwrap();
    first.wait().unwrap();
    assert_eq!(said, [true; 3]);
    assert_eq!(left, None);
}

/// Stands in for the program that shows notifications, and hands on the title and the body.
struct Shows(Sender<(String, String)>);

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Shows {
    #[expect(
        clippy::too_many_arguments,
        clippy::needless_pass_by_value,
        reason = "the specification has them, and they come off the bus"
    )]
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
        assert_eq!((&*app, &*icon), (sung_app::TITLE, sung_app::ID));
        assert!(hints.contains_key("desktop-entry"));
        // A new one, with nothing to press, that stays as long as the desktop has them stay.
        assert!(replaces == 0 && actions.is_empty() && stays == -1);
        self.0.send((title, body)).unwrap();
        1
    }
}

/// Takes everything away that says where its files could be.
fn homeless(program: &mut Program) -> &mut Program {
    let places = ["XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME"];
    for name in ["HOME", "SUNG_NEXT_HOME"].iter().chain(&places) {
        program.env_remove(name);
    }
    program
}

/// An empty database of a version that will never be, as <https://www.sqlite.org/fileformat.html>
/// has it.
fn library_of_the_future() -> Vec<u8> {
    let mut file = vec![0; 4096];
    file[..16].copy_from_slice(b"SQLite format 3\0");
    // Pages of 4096 bytes, no log, and three shares that are always these.
    file[16..24].copy_from_slice(&[0x10, 0, 1, 1, 0, 64, 32, 32]);
    // Changed once, one page, and the version of the format and the letters.
    for (at, number) in [(24, 1), (28, 1), (44, 4), (56, 1), (60, 1_000_000), (92, 1)] {
        file[at..at + 4].copy_from_slice(&u32::to_be_bytes(number));
    }
    // A leaf without a row, whose content begins at the end of the page.
    file[100] = 13;
    file[105] = 0x10;
    file
}

/// Started from a menu it has no terminal, and without a window nothing else would say why.
#[test]
fn what_keeps_it_from_starting_is_said_on_the_desktop() {
    let runtime = tempfile::tempdir().unwrap();
    let screen = runtime.path().join("screen");
    let _screen = UnixListener::bind(&screen).unwrap();
    let bus = Bus::start();
    let (send, said) = channel();
    let shows = zbus::connection::Builder::address(bus.address())
        .name("org.freedesktop.Notifications")
        .serve_at("/org/freedesktop/Notifications", Shows(send));
    let _shows = zbus::block_on(shows.build()).unwrap();
    let start = |program: &mut Program, why: &str| {
        // The driver would wait ten seconds for the screen that never answers.
        let program = program.env_remove("WAYLAND_DISPLAY").stderr(Stdio::piped());
        let Output { status, stderr, .. } = program.output().unwrap();
        let terminal = String::from_utf8(stderr).unwrap();
        assert!(!status.success(), "{why}");
        assert_eq!(terminal, format!("sung-next: {why}\n"));
        let (title, body) = said.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!((&*title, &*body), ("Sung did not start", why));
    };

    // A file where its folder should be. The rights of a folder do not stop a root who runs this.
    let home = tempfile::tempdir().unwrap();
    std::fs::write(home.path().join("data"), "").unwrap();
    let place = home.path().join("data/sung-next");
    let why = format!("Not a directory. The library is in {}.", place.display());
    start(&mut sung(home.path(), &screen, &bus), &why);

    let home = tempfile::tempdir().unwrap();
    let place = home.path().join("data/sung-next");
    std::fs::create_dir_all(&place).unwrap();
    let library = library_of_the_future();
    std::fs::write(place.join("library.db"), &library).unwrap();
    let why = format!(
        "The library belongs to a newer version of Sung. The library is in {}.",
        place.display()
    );
    start(&mut sung(home.path(), &screen, &bus), &why);
    let kept = std::fs::read(place.join("library.db")).unwrap();
    assert_eq!(kept[60..64], library[60..64], "it is left as it is");

    let why = "There is no home directory to keep a library in.";
    start(homeless(&mut sung(home.path(), &screen, &bus)), why);

    // What was typed wrongly is for the terminal alone.
    let typed = sung(home.path(), &screen, &bus).arg("--nxet").status();
    assert!(!typed.unwrap().success());
    assert!(said.try_recv().is_err());
}

/// Nobody may be there to say it to, or one who takes the call and is silent.
#[test]
fn it_ends_without_a_desktop_to_say_why_to() {
    let runtime = tempfile::tempdir().unwrap();
    let screen = runtime.path().join("screen");
    let _screen = UnixListener::bind(&screen).unwrap();
    let silent = runtime.path().join("silent");
    let _silent = UnixListener::bind(&silent).unwrap();
    let nobody = runtime.path().join("nobody");
    let bus = Bus::start();
    let home = tempfile::tempdir().unwrap();
    for place in [&silent, &nobody] {
        let mut program = sung(home.path(), &screen, &bus);
        let address = format!("unix:path={}", place.display());
        program.env("DBUS_SESSION_BUS_ADDRESS", address);
        let program = RefCell::new(homeless(&mut program).spawn().unwrap());
        let ended = RefCell::new(None);
        until("the program has ended", || {
            *ended.borrow_mut() = program.borrow_mut().try_wait().unwrap();
            ended.borrow().is_some()
        });
        assert!(!ended.into_inner().unwrap().success());
    }
}
