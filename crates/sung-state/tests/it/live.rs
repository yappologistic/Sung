//! The real catalogue. Needs a network, Python and its modules, so it only runs when asked:
//! `cargo test -p sung-state --test it live -- --ignored --nocapture`.

use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

use sung_model::{
    Command, Link, Loadable, PageBody, PageRequest, SearchFilter, Secret, Setting, Snapshot,
    Source, Status, View,
};
use sung_state::{Engine, Parts, Paths};

use crate::rig::{Listener, PATIENCE, Rig};

/// Searches, resolves, downloads and decodes ten seconds of a song. Nothing is heard.
#[test]
#[ignore = "needs the network"]
fn ten_seconds_of_a_real_song() {
    let home = tempfile::tempdir().unwrap();
    let listener = Listener::new();
    listener.let_run();
    let parts = Parts::installed().with_output(listener.tape.clone());
    let (changed, changes) = channel();
    let engine = Engine::start_with(Paths::under(home.path()), parts, move |_| {
        changed.send(()).ok();
    })
    .unwrap();
    let until = |what: &str, wanted: &dyn Fn(&Snapshot) -> bool| {
        let begin = Instant::now();
        loop {
            let now = engine.snapshot();
            if wanted(&now) {
                println!("{what}: {:.2} s", begin.elapsed().as_secs_f32());
                return now;
            }
            assert!(begin.elapsed() < 2 * PATIENCE, "{what}: {:?}", now.player);
            changes.recv_timeout(Duration::from_millis(50)).ok();
        }
    };
    engine.send(Command::Set(Setting::Autoplay(false)));
    let request = PageRequest::Search {
        query: "bach cello suite 1 prelude".into(),
        filter: SearchFilter::All,
    };
    engine.send(Command::Open(request.clone()));
    let now = until("search", &|now| {
        !matches!(now.page(&request), None | Some(Loadable::Loading))
    });
    let Some(Loadable::Ready(PageBody::Search(found))) = now.page(&request) else {
        panic!("{:?}", now.page(&request));
    };
    println!(
        "{} songs, {} albums, {} artists, {} playlists",
        found.tracks.len(),
        found.albums.len(),
        found.artists.len(),
        found.playlists.len()
    );
    assert!(found.tracks.len() > 5 && found.tracks.iter().all(|song| song.duration.is_some()));
    engine.send(Command::Play {
        tracks: found.tracks.iter().take(2).cloned().collect(),
        start: 0,
        origin: sung_model::Origin::Collection,
    });
    until("first sound", &|now| now.player.status == Status::Playing);
    until("ten seconds decoded", &|_| {
        listener.sound().len() >= 10 * 48_000
    });
    let peak = listener
        .sound()
        .iter()
        .fold(0.0_f32, |peak, sample| peak.max(sample.abs()));
    println!("peak {peak:.3}");
    assert!(peak > 0.01, "silence");
    until("lyrics looked up", &|now| *now.lyrics != Loadable::Loading);
    engine.send(Command::Next);
    until("next song", &|now| {
        now.player.status == Status::Playing && now.queue.current == Some(1)
    });
}

/// A music server of one's own, such as Navidrome: `SUNG_TRY_SERVER="http://host:4533 name password"`
/// with a few albums on it. Nothing on it is changed.
#[test]
#[ignore = "needs a music server"]
fn a_real_music_server_is_found_again_after_a_start_without_it() {
    let given = std::env::var("SUNG_TRY_SERVER").expect("SUNG_TRY_SERVER is not set");
    let mut given = given.split(' ');
    let mut word = || given.next().expect("an address, a name and a password");
    let (address, user, password) = (word(), word(), word());
    let door = Door::before(address.strip_prefix("http://").expect("http://"));

    let mut rig = Rig::new();
    rig.send(Command::ConnectServer {
        source: Source::Subsonic,
        address: format!("http://{}", door.address).into(),
        user: user.into(),
        password: Some(Secret::new(password)),
    });
    let now = rig.until(|now| !now.sources.server.name.is_empty());
    println!("{:?}", now.sources.server);
    rig.close();

    door.open.store(false, Ordering::Release);
    rig.open();
    let view = View::Discover;
    let request = PageRequest::Browse {
        source: Source::Subsonic,
        view,
    };
    rig.send(Command::Open(request.clone()));
    rig.until(|now| now.sources.server.link == Link::Absent);
    door.open.store(true, Ordering::Release);
    let begin = Instant::now();
    // Nobody asks again.
    let now = rig.until(|now| matches!(now.page(&request), Some(Loadable::Ready(_))));
    println!("there after {:.1} s", begin.elapsed().as_secs_f32());
    let Some(Loadable::Ready(PageBody::Search(found))) = now.page(&request) else {
        panic!("{:?}", now.page(&request));
    };
    println!(
        "{} songs, {} albums",
        found.tracks.len(),
        found.albums.len()
    );
    rig.listener.let_run();
    rig.send(Command::Play {
        tracks: found.tracks.iter().take(1).cloned().collect(),
        start: 0,
        origin: sung_model::Origin::Collection,
    });
    rig.until(|now| now.player.clock.position(Instant::now(), None) > Duration::from_secs(1));
}

/// Stands before a server and can be shut, as if it was not there.
struct Door {
    address: std::net::SocketAddr,
    open: Arc<AtomicBool>,
}

impl Door {
    fn before(server: &str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (open, server) = (Arc::new(AtomicBool::new(true)), server.to_owned());
        let is_open = Arc::clone(&open);
        thread::spawn(move || {
            for one in listener.incoming().flatten() {
                if !is_open.load(Ordering::Acquire) {
                    continue;
                }
                let there = TcpStream::connect(&server).unwrap();
                for (mut from, mut to) in [
                    (one.try_clone().unwrap(), there.try_clone().unwrap()),
                    (there, one),
                ] {
                    thread::spawn(move || {
                        std::io::copy(&mut from, &mut to).ok();
                        to.shutdown(Shutdown::Both).ok();
                    });
                }
            }
        });
        Self { address, open }
    }
}
