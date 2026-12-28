//! The sign in the tray and its menu, over a bus with an invented tray.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use sung_desktop::Wish;
use sung_model::{Command, DeskChoice, Setting, Snapshot, Status};
use sung_testkit::{State, assert_no_leak, snapshot};
use zbus::{Connection, OwnedVariant, Structure, block_on};

use crate::mpris::Bus;
use crate::player::{WAIT, with_player};

const ITEM: &str = "org.kde.StatusNotifierItem";
const MENU: &str = "com.canonical.dbusmenu";

/// The part of a tray that signs are shown to.
struct Tray(parking_lot::Mutex<Sender<String>>);

#[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
impl Tray {
    fn register_status_notifier_item(&self, service: String) {
        self.0.lock().send(service).unwrap();
    }
}

fn tray(bus: &Bus) -> (Connection, Receiver<String>) {
    let (send, signs) = channel();
    let connection = block_on(
        zbus::connection::Builder::address(&*bus.address)
            .name("org.kde.StatusNotifierWatcher")
            .serve_at(
                "/StatusNotifierWatcher",
                Tray(parking_lot::Mutex::new(send)),
            )
            .build(),
    );
    (connection.unwrap(), signs)
}

fn with_tray(now: &Snapshot, on: bool) -> Snapshot {
    let mut now = now.clone();
    Arc::make_mut(&mut now.settings).apply(Setting::Desk(DeskChoice::Background(on)));
    now
}

/// The words of the menu and which of them can be pressed.
fn menu(client: &Connection, sign: &str) -> Vec<(i32, String, bool)> {
    type Line = (i32, HashMap<String, OwnedVariant>, Vec<OwnedVariant>);
    let body = (0_i32, -1_i32, Vec::<String>::new());
    let answer = client.call_method(Some(sign), "/MenuBar", Some(MENU), "GetLayout", &body);
    let answer = block_on(answer).unwrap();
    let (_, (_, _, lines)): (u32, Line) = answer.body().deserialize().unwrap();
    let lines = lines.into_iter().map(|line| {
        let line = Structure::try_from(line).unwrap();
        let (id, about, _): Line = line.try_into().unwrap();
        let text = |name: &str| {
            let value = about.get(name)?.try_clone().unwrap();
            String::try_from(value).ok()
        };
        let enabled = about
            .get("enabled")
            .is_some_and(|value| bool::try_from(value).unwrap());
        (id, text("label").unwrap_or_default(), enabled)
    });
    lines.collect()
}

fn press(client: &Connection, sign: &str, id: i32) {
    let body = (id, "clicked", zbus::Variant::from(0_i32), 0_u32);
    block_on(client.call_method(Some(sign), "/MenuBar", Some(MENU), "Event", &body)).unwrap();
}

fn is_there(client: &Connection, name: &str) -> bool {
    let bus = "org.freedesktop.DBus";
    let body = (name,);
    let answer = client.call_method(Some(bus), "/", Some(bus), "NameHasOwner", &body);
    block_on(answer).unwrap().body().deserialize().unwrap()
}

fn until(what: &str, wanted: impl Fn() -> bool) {
    let begin = Instant::now();
    while !wanted() {
        assert!(begin.elapsed() < WAIT, "never: {what}");
        std::thread::park_timeout(Duration::from_millis(2));
    }
}

#[test]
fn the_sign_is_there_while_it_is_wanted_and_does_what_its_menu_says() {
    let bus = Bus::start();
    let (_tray, signs) = tray(&bus);
    let client = bus.client();
    let (_mpris, board, commands, wishes) = bus.serve_window();
    let paused = with_player(&snapshot(State::Paused), |player| {
        let track = Arc::make_mut(player.track.as_mut().unwrap());
        track.title = "One_Two".into();
        player.volume = 0.5;
    });
    board.put(&paused);
    assert!(signs.recv_timeout(Duration::from_millis(200)).is_err());
    board.put(&with_tray(&paused, true));
    let sign = signs.recv_timeout(WAIT).unwrap();

    let lines = menu(&client, &sign);
    let named = |words: &str| lines.iter().find(|(_, label, _)| label == words).unwrap().0;
    // One line under a letter would be drawn for a single one of these.
    assert!(lines[0].1.starts_with("One__Two · "), "{lines:?}");
    for (words, command) in [
        ("Play", Command::Toggle),
        ("Next song", Command::Next),
        ("Previous song", Command::Previous),
    ] {
        press(&client, &sign, named(words));
        assert_eq!(commands.recv_timeout(WAIT).unwrap(), command);
    }
    press(&client, &sign, named("Open Sung"));
    assert_eq!(wishes.recv_timeout(WAIT).unwrap(), Wish::Open(None));
    press(&client, &sign, named("Quit"));
    assert_eq!(wishes.recv_timeout(WAIT).unwrap(), Wish::Quit);
    press(&client, &sign, 99);

    // A press on the sign brings the window to the front, as far as the desktop allows it.
    let ask = |method: &str, body: (i32, i32)| {
        let path = "/StatusNotifierItem";
        block_on(client.call_method(Some(&*sign), path, Some(ITEM), method, &body)).unwrap();
    };
    let token = client.call_method(
        Some(&*sign),
        "/StatusNotifierItem",
        Some(ITEM),
        "ProvideXdgActivationToken",
        &("let-me",),
    );
    block_on(token).unwrap();
    ask("Activate", (1, 1));
    let asked = wishes.recv_timeout(WAIT).unwrap();
    assert_eq!(asked, Wish::Open(Some("let-me".to_owned())));
    ask("Activate", (1, 1));
    assert_eq!(wishes.recv_timeout(WAIT).unwrap(), Wish::Open(None));
    ask("SecondaryActivate", (1, 1));
    assert_eq!(commands.recv_timeout(WAIT).unwrap(), Command::Toggle);
    let wheel = client.call_method(
        Some(&*sign),
        "/StatusNotifierItem",
        Some(ITEM),
        "Scroll",
        &(-240_i32, "vertical"),
    );
    block_on(wheel).unwrap();
    assert_eq!(commands.recv_timeout(WAIT).unwrap(), Command::Volume(0.4));
    assert!(wishes.try_recv().is_err());

    // It follows the player.
    let playing = with_player(&paused, |player| player.status = Status::Playing);
    board.put(&with_tray(&playing, true));
    until("Pause", || {
        menu(&client, &sign)
            .iter()
            .any(|(_, label, _)| label == "Pause")
    });
    // With no song but a library, Play has something to begin with.
    let mut nothing = with_player(&paused, |player| player.track = None);
    for (what, off) in [
        ("a library", &["Next song", "Previous song"][..]),
        ("nothing", &["Play", "Next song", "Previous song"]),
    ] {
        if what == "nothing" {
            nothing.library = Arc::default();
        }
        board.put(&with_tray(&nothing, true));
        until(what, || {
            let lines = menu(&client, &sign);
            let still = lines
                .iter()
                .filter(|(_, label, on)| !label.is_empty() && !on);
            let still: Vec<_> = still.map(|(_, label, _)| &**label).collect();
            still[0] == "Nothing is playing" && still[1..] == *off
        });
    }

    // Without the option there is none, and its connection is gone.
    board.put(&with_tray(&nothing, false));
    until("gone", || !is_there(&client, &sign));
}

#[test]
fn it_waits_for_a_tray_and_comes_back_with_it() {
    let bus = Bus::start();
    let (_mpris, board, _commands) = bus.serve();
    board.put(&with_tray(&snapshot(State::Playing), true));
    #[expect(
        clippy::disallowed_methods,
        reason = "that nothing happens takes a while"
    )]
    std::thread::sleep(Duration::from_millis(100));
    for _ in 0..2 {
        let (tray, signs) = tray(&bus);
        signs.recv_timeout(WAIT).unwrap();
        block_on(tray.close()).unwrap();
    }
}

#[test]
fn soak_signs_that_come_and_go_leave_nothing_behind() {
    let bus = Bus::start();
    let playing = snapshot(State::Playing);
    let (_tray, signs) = tray(&bus);
    let (_mpris, board, _commands) = bus.serve();
    assert_no_leak(20, 2048, |_| {
        board.put(&with_tray(&playing, true));
        let sign = signs.recv_timeout(WAIT).unwrap();
        board.put(&with_tray(&playing, false));
        let client = bus.client();
        until("gone", || !is_there(&client, &sign));
    });
}
