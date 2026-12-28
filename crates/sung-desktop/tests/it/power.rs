//! The sleep of the computer and its battery, over a bus with an invented system and portal.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use parking_lot::Mutex;
use sung_model::{Command, DeskChoice, Setting, Snapshot};
use sung_testkit::{State, snapshot};
use zbus::object_server::SignalEmitter;
use zbus::{Connection, OwnedFd, OwnedObjectPath, OwnedVariant, Variant, block_on};

use crate::mpris::Bus;
use crate::player::WAIT;

/// What the system was asked, and the other ends of what it gave out.
struct Login(Mutex<Sender<(String, std::io::PipeReader)>>);

#[zbus::interface(name = "org.freedesktop.login1.Manager")]
impl Login {
    fn inhibit(&self, what: &str, who: &str, why: &str, mode: &str) -> OwnedFd {
        assert_eq!(why, "Music is playing");
        let (reader, writer) = std::io::pipe().unwrap();
        self.0
            .lock()
            .send((format!("{what} {who} {mode}"), reader))
            .unwrap();
        std::os::fd::OwnedFd::from(writer).into()
    }
}

/// Says what it was asked, and answers at once or as soon as it is let.
struct Portal(Mutex<Sender<u32>>, Option<Mutex<Receiver<()>>>);

#[zbus::interface(name = "org.freedesktop.portal.Inhibit")]
impl Portal {
    fn inhibit(
        &self,
        window: &str,
        flags: u32,
        options: HashMap<String, OwnedVariant>,
    ) -> OwnedObjectPath {
        assert_eq!(window, "");
        assert!(options.into_keys().any(|it| it == "reason"));
        self.0.lock().send(flags).unwrap();
        if let Some(may) = &self.1 {
            may.lock().recv_timeout(4 * WAIT).unwrap();
        }
        "/org/freedesktop/portal/desktop/request/1"
            .try_into()
            .unwrap()
    }
}

struct Request(Mutex<Sender<()>>);

#[zbus::interface(name = "org.freedesktop.portal.Request")]
impl Request {
    fn close(&self) {
        self.0.lock().send(()).unwrap();
    }
}

struct Battery(bool);

#[zbus::interface(name = "org.freedesktop.UPower")]
impl Battery {
    #[zbus(property)]
    fn on_battery(&self) -> bool {
        self.0
    }
}

fn with(now: &Snapshot, choice: DeskChoice) -> Snapshot {
    let mut now = now.clone();
    Arc::make_mut(&mut now.settings).apply(Setting::Desk(choice));
    now
}

fn nothing<T>(from: &Receiver<T>) -> bool {
    from.recv_timeout(Duration::from_millis(200)).is_err()
}

#[test]
fn the_computer_stays_awake_only_while_music_plays() {
    let bus = Bus::start();
    let ((login, asked), (portal, flags)) = (channel(), channel());
    let (close, closed) = channel();
    let system: Connection = block_on(
        zbus::connection::Builder::address(&*bus.address)
            .name("org.freedesktop.login1")
            .name("org.freedesktop.portal.Desktop")
            .serve_at("/org/freedesktop/login1", Login(Mutex::new(login)))
            .serve_at(
                "/org/freedesktop/portal/desktop",
                Portal(Mutex::new(portal), None),
            )
            .serve_at(
                "/org/freedesktop/portal/desktop/request/1",
                Request(Mutex::new(close)),
            )
            .build(),
    )
    .unwrap();
    let (mpris, board, _) = bus.serve();
    let (plays, paused) = (snapshot(State::Playing), snapshot(State::Paused));
    board.put(&plays);
    assert!(nothing(&asked), "nobody wished for it");
    board.put(&with(&paused, DeskChoice::Awake(true)));
    assert!(nothing(&asked), "nothing plays");
    let on = with(&plays, DeskChoice::Awake(true));
    for _ in 0..2 {
        board.put(&on);
        let (what, mut lock) = asked.recv_timeout(WAIT).unwrap();
        assert_eq!(what, "idle Sung block");
        // Sleep, and not the screen.
        assert_eq!(flags.recv_timeout(WAIT).unwrap(), 4);
        // Another change is no other wish.
        board.put(&with(&on, DeskChoice::AskClosing(true)));
        assert!(nothing(&asked) && nothing(&closed));
        board.put(&with(&paused, DeskChoice::Awake(true)));
        closed.recv_timeout(WAIT).unwrap();
        // The other end reads to its end once ours is closed, and waits for ever otherwise.
        let (done, ended) = channel();
        std::thread::spawn(move || {
            let read = std::io::Read::read_to_end(&mut lock, &mut Vec::new());
            done.send(read.unwrap()).unwrap();
        });
        assert_eq!(ended.recv_timeout(WAIT).unwrap(), 0);
    }
    drop((mpris, system));
}

/// The desktop may take longer to answer than anybody waits for anything else. What it holds then
/// is let go of if the music has stopped meanwhile, and only then.
#[test]
fn a_late_answer_does_not_keep_the_computer_awake() {
    const PATH: &str = "/org/freedesktop/portal/desktop";
    let bus = Bus::start();
    let ((ask, asked), (answer, may), (close, closed)) = (channel(), channel(), channel());
    let system: Connection = block_on(
        zbus::connection::Builder::address(&*bus.address)
            .name("org.freedesktop.portal.Desktop")
            .serve_at(PATH, Portal(Mutex::new(ask), Some(Mutex::new(may))))
            .serve_at(format!("{PATH}/request/1"), Request(Mutex::new(close)))
            .build(),
    )
    .unwrap();
    let (mpris, board, _) = bus.serve();
    let on = with(&snapshot(State::Playing), DeskChoice::Awake(true));
    let off = with(&snapshot(State::Paused), DeskChoice::Awake(true));
    board.put(&on);
    asked.recv_timeout(WAIT).unwrap();
    // As long as any other question may take, and more.
    let long = Duration::from_millis(2300);
    assert!(closed.recv_timeout(long).is_err());
    board.put(&off);
    assert!(nothing(&closed), "there is nothing to let go of yet");
    answer.send(()).unwrap();
    closed.recv_timeout(WAIT).unwrap();

    // It goes on again before the answer is there.
    board.put(&on);
    asked.recv_timeout(WAIT).unwrap();
    board.put(&off);
    // Each is seen: of two at once only the last would be.
    assert!(nothing(&closed));
    board.put(&on);
    assert!(nothing(&closed));
    answer.send(()).unwrap();
    assert!(nothing(&closed) && nothing(&asked));

    // Sung ends while the desktop still thinks.
    board.put(&off);
    closed.recv_timeout(WAIT).unwrap();
    board.put(&on);
    asked.recv_timeout(WAIT).unwrap();
    let (done, ended) = channel();
    std::thread::spawn(move || {
        drop(mpris);
        done.send(()).unwrap();
    });
    ended.recv_timeout(WAIT).unwrap();
    answer.send(()).unwrap();
    drop(system);
}

#[test]
fn the_battery_is_told_while_somebody_wants_to_know() {
    const PATH: &str = "/org/freedesktop/UPower";
    let bus = Bus::start();
    let system: Connection = block_on(
        zbus::connection::Builder::address(&*bus.address)
            .name("org.freedesktop.UPower")
            .serve_at(PATH, Battery(true))
            .build(),
    )
    .unwrap();
    let turn = |on: bool| {
        block_on(async {
            let battery = system.object_server().interface::<_, Battery>(PATH);
            let battery = battery.await.unwrap();
            battery.get_mut().await.0 = on;
            let emitter: &SignalEmitter<'_> = battery.signal_emitter();
            battery.get().await.on_battery_changed(emitter).await
        })
        .unwrap();
    };
    let (mpris, board, commands) = bus.serve();
    let now = snapshot(State::Playing);
    board.put(&now);
    assert!(nothing(&commands), "nobody asked");
    board.put(&with(&now, DeskChoice::SavePower(true)));
    let told = || commands.recv_timeout(WAIT).unwrap();
    assert_eq!(told(), Command::OnBattery(true));
    turn(false);
    assert_eq!(told(), Command::OnBattery(false));
    turn(true);
    assert_eq!(told(), Command::OnBattery(true));
    // What else the service says is about something else.
    let other = HashMap::from([("LidIsClosed", Variant::from(true))]);
    let body = ("org.freedesktop.UPower", other, Vec::<String>::new());
    let interface = "org.freedesktop.DBus.Properties";
    let said = system.emit_signal(None::<&str>, PATH, interface, "PropertiesChanged", &body);
    block_on(said).unwrap();
    assert!(nothing(&commands));
    board.put(&with(&now, DeskChoice::SavePower(false)));
    assert!(nothing(&commands));
    turn(false);
    assert!(nothing(&commands), "nobody listens any more");
    drop(mpris);
}

/// Without a system, a portal or a battery nothing is different.
#[test]
fn where_nobody_answers_the_controls_go_on() {
    let bus = Bus::start();
    let (mpris, board, commands) = bus.serve();
    let now = with(&snapshot(State::Playing), DeskChoice::Awake(true));
    board.put(&with(&now, DeskChoice::SavePower(true)));
    assert_eq!(
        commands.recv_timeout(WAIT).unwrap(),
        Command::OnBattery(false)
    );
    board.put(&snapshot(State::Paused));
    drop(mpris);
}
