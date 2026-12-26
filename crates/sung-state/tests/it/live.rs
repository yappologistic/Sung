//! The real catalogue. Needs a network, Python and its modules, so it only runs when asked:
//! `cargo test -p sung-state --test it live -- --ignored --nocapture`.

use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use sung_model::{
    Command, Loadable, PageBody, PageRequest, SearchFilter, Setting, Snapshot, Status,
};
use sung_state::{Engine, Parts, Paths};

use crate::rig::{Listener, PATIENCE};

/// Searches, resolves, downloads and decodes ten seconds of a song. Nothing is heard.
#[test]
#[ignore = "needs the network"]
fn ten_seconds_of_a_real_song() {
    let home = tempfile::tempdir().unwrap();
    let listener = Listener::new();
    listener.let_run();
    let installed = Parts::installed();
    let parts = Parts {
        output: listener.tape.clone(),
        python: installed.python,
        modules: installed.modules,
        site: installed.site,
        pictures: installed.pictures,
        sound_site: installed.sound_site,
        lyrics_site: installed.lyrics_site,
        shop: installed.shop,
        helper_idle: installed.helper_idle,
        home_age: installed.home_age,
    };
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
