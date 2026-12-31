//! Apple Music through Cider, with a stand-in for Cider that speaks its interface.

use std::fs;
use std::io::{BufRead as _, BufReader, ErrorKind};
use std::process::{Child, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sung_model::{
    CollectionId, CollectionKind, Command, Link, Loadable, More, Origin, PageBody, PageRequest,
    SearchFilter, SearchResults, Secret, Snapshot, Source, Status, Track, TrackId, View,
};
use sung_net::{Cancel, Client, Limits, Method, Question};

use crate::music::is_nobody_elses;
use crate::rig::{PATIENCE, Rig, current, position, queued, texts, track};

const TOKEN: &str = "a-token-nobody-may-see";
const SECOND: Duration = Duration::from_secs(1);

struct Cider {
    program: Child,
    address: Arc<str>,
}

impl Cider {
    fn start() -> Self {
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../sung-cider/tests/cider.py");
        let mut program = std::process::Command::new(sung_process::python())
            .args([script, TOKEN])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut port = String::new();
        let mut output = BufReader::new(program.stdout.take().unwrap());
        output.read_line(&mut port).unwrap();
        let address = format!("http://127.0.0.1:{}", port.trim()).into();
        Self { program, address }
    }

    fn ask(&self, what: &str, body: Option<&Value>) -> Value {
        let body = body.map(Value::to_string);
        let question = Question {
            url: &format!("{}/fixture/{what}", self.address),
            headers: &[],
            method: body
                .as_deref()
                .map_or(Method::Get, |body| Method::Post(body.as_bytes())),
        };
        let limits = Limits {
            bytes: 1 << 24,
            time: 5 * SECOND,
        };
        let answer = Client::new("test").ask(&question, limits, &Cancel::new());
        serde_json::from_slice(&answer.unwrap()).unwrap()
    }

    /// What happens at Cider's own window.
    fn set(&self, change: &Value) {
        self.ask("set", Some(change));
    }

    fn until(&self, wanted: impl Fn(&Value) -> bool) {
        let begin = Instant::now();
        loop {
            let state = self.ask("state", None);
            if wanted(&state) {
                return;
            }
            assert!(begin.elapsed() < PATIENCE, "{state}");
            std::thread::park_timeout(Duration::from_millis(10));
        }
    }
}

impl Drop for Cider {
    fn drop(&mut self) {
        self.program.kill().ok();
        self.program.wait().ok();
    }
}

fn connect(rig: &mut Rig, cider: &Cider) {
    rig.send(Command::ConnectCider {
        address: Some(Arc::clone(&cider.address)),
        token: Some(Secret::new(TOKEN)),
    });
    rig.until(|now| now.sources.cider.link == Link::Ready);
}

fn apple(id: &str, seconds: u32) -> Arc<Track> {
    Arc::new(Track {
        id: TrackId(format!("am_{id}").into()),
        source: Source::AppleMusic,
        remote: id.into(),
        duration: Some(seconds * SECOND),
        ..(*track("apple")).clone()
    })
}

fn results<'a>(now: &'a Snapshot, request: &PageRequest) -> Option<&'a SearchResults> {
    match &**now.pages.get(request)? {
        Loadable::Ready(PageBody::Search(results)) => Some(results),
        _ => None,
    }
}

#[test]
fn an_account_is_kept_and_nobody_sees_the_token() {
    let cider = Cider::start();
    let mut rig = Rig::new();
    assert_eq!(rig.now().sources.cider.link, Link::Off);
    let connect_with = |rig: &Rig, address: Option<&str>, token: Option<&str>| {
        rig.send(Command::ConnectCider {
            address: address.map(Arc::from),
            token: token.map(Secret::new),
        });
    };
    connect_with(&rig, Some("not an address"), None);
    rig.until(|now| matches!(now.sources.cider.link, Link::Failed(_)));
    connect_with(&rig, Some(&cider.address), None);
    let now = rig.until(|now| now.sources.cider.link == Link::Refused);
    assert!(!now.sources.cider.has_token);
    connect_with(&rig, None, Some(TOKEN));
    let now = rig.until(|now| now.sources.cider.link == Link::Ready);
    assert_eq!(now.sources.cider.address, cider.address);
    assert!(now.sources.cider.has_token);
    assert!(!format!("{now:?} {:?}", rig.engine()).contains(TOKEN));

    // Only one file knows it, and only its owner can read that.
    let mut knowing = Vec::new();
    let mut directories = vec![rig.home.clone()];
    while let Some(directory) = directories.pop() {
        for entry in fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                directories.push(path);
                continue;
            }
            let bytes = match fs::read(&path) {
                // What is written beside a file and takes its place may have done so by now.
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                bytes => bytes.unwrap(),
            };
            if bytes
                .windows(TOKEN.len())
                .any(|part| part == TOKEN.as_bytes())
            {
                knowing.push(path);
            }
        }
    }
    assert_eq!(knowing.len(), 1, "{knowing:?}");
    is_nobody_elses(&knowing[0]);

    // The next start connects by itself, and says from its first moment on what it connects to.
    rig.close();
    rig.open();
    assert_ne!(rig.now().sources.cider.link, Link::Off);
    assert_eq!(rig.now().sources.cider.address, cider.address);
    rig.until(|now| now.sources.cider.link == Link::Ready);
    // Another address does not get this one's token.
    let other = Cider::start();
    connect_with(&rig, Some(&other.address), None);
    rig.until(|now| now.sources.cider.link == Link::Refused);
    let asked = other.ask("log", None);
    let asked = asked.as_array().unwrap();
    assert!(
        !asked.is_empty() && asked.iter().all(|one| one[3].is_null()),
        "{asked:?}"
    );

    rig.send(Command::DisconnectCider);
    let now = rig.until(|now| now.sources.cider.link == Link::Off);
    assert_eq!(now.sources, Arc::default());
    assert!(!knowing[0].exists());
    rig.close();
    rig.open();
    assert_eq!(rig.now().sources.cider.link, Link::Off);
}

#[test]
fn a_long_list_grows_when_asked_to() {
    let cider = Cider::start();
    let mut rig = Rig::new();
    let albums = PageRequest::Browse {
        source: Source::AppleMusic,
        view: View::Albums,
    };
    // Without a connection it says so, and it comes by itself once there is one.
    rig.send(Command::Open(albums.clone()));
    rig.until(|now| {
        matches!(
            now.pages.get(&albums).map(|page| &**page),
            Some(Loadable::Failed(_))
        )
    });
    connect(&mut rig, &cider);
    let now = rig.until(|now| results(now, &albums).is_some());
    let first = results(&now, &albums).unwrap();
    assert_eq!((first.albums.len(), first.more), (100, More::There));
    for _ in 0..5 {
        rig.send(Command::More(albums.clone()));
    }
    let now = rig.until(|now| results(now, &albums).unwrap().albums.len() == 200);
    assert_eq!(results(&now, &albums).unwrap().more, More::There);
    rig.send(Command::More(albums.clone()));
    let now = rig.until(|now| results(now, &albums).unwrap().albums.len() == 230);
    let all = results(&now, &albums).unwrap();
    assert_eq!(all.more, More::End);
    let names: Vec<_> = all
        .albums
        .iter()
        .map(|album| album.title.to_string())
        .collect();
    let wanted: Vec<_> = (0..230).map(|number| format!("Album {number}")).collect();
    assert_eq!(names, wanted);
    let log = cider.ask("log", None);
    let asked = log.as_array().unwrap().iter();
    let asked = asked.filter(|one| {
        one[2]["path"]
            .as_str()
            .is_some_and(|path| path.contains("/albums"))
    });
    assert_eq!(asked.count(), 3);
    // The end is the end.
    rig.send(Command::More(albums.clone()));
    rig.send(Command::DisconnectCider);
    rig.until(|now| matches!(**now.pages.get(&albums).unwrap(), Loadable::Failed(_)));
}

#[test]
fn a_list_that_cannot_go_on_says_why_once() {
    let cider = Cider::start();
    let mut rig = Rig::new();
    connect(&mut rig, &cider);
    let songs = PageRequest::Find {
        source: Source::AppleMusic,
        query: "song".into(),
        filter: SearchFilter::Songs,
    };
    rig.send(Command::Open(songs.clone()));
    let now = rig.until(|now| results(now, &songs).is_some());
    assert_eq!(results(&now, &songs).unwrap().tracks.len(), 25);
    cider.set(&json!({"refuse": true}));
    rig.send(Command::More(songs.clone()));
    let now = rig.until(|now| !now.notices.is_empty());
    assert!(
        texts(&now)[0].starts_with("Could not load more: "),
        "{:?}",
        texts(&now)
    );
    assert_eq!(results(&now, &songs).unwrap().more, More::There);
    // A list that is scrolled asks all the time.
    let asked = cider.ask("log", None).as_array().unwrap().len();
    for _ in 0..20 {
        rig.send(Command::More(songs.clone()));
    }
    rig.send(Command::Private(true));
    let now = rig.until(|now| now.player.private);
    assert_eq!(now.notices.len(), 1);
    assert_eq!(cider.ask("log", None).as_array().unwrap().len(), asked);
}

#[test]
fn songs_from_here_and_from_cider_follow_each_other() {
    let cider = Cider::start();
    let mut rig = Rig::new();
    connect(&mut rig, &cider);
    rig.play_tracks(vec![
        track("one"),
        apple("174", 3),
        apple("175", 3),
        track("two"),
    ]);
    rig.until_playing("one");
    rig.send(Command::Volume(0.25));
    rig.until_playing("am_174");
    cider.until(|state| state["playing"] == true && state["song"] == "i.a");
    cider.until(|state| state["volume"] == json!(0.25_f32));
    // Nothing sounds here meanwhile, and the place is Cider's.
    rig.listener.clear();
    let now = rig.until(|now| position(now) > SECOND);
    assert_eq!(now.player.clock.rate.to_bits(), 1.0_f32.to_bits());
    assert_eq!(rig.listener.sound().len(), 0);
    // Its own autoplay does not come in between.
    rig.until_playing("am_175");
    rig.until_playing("two");
    let begin = Instant::now();
    while rig.listener.sound().is_empty() {
        assert!(begin.elapsed() < PATIENCE);
        rig.pass(Duration::from_millis(10));
    }
    cider.until(|state| state["playing"] == false && state["autoplay"] == true);
    // Everything was heard, whoever played it.
    let now = rig.until(|now| now.library.history.len() == 3);
    let heard: Vec<_> = now
        .library
        .history
        .iter()
        .map(|track| &*track.id.0)
        .collect();
    assert_eq!(heard, ["am_175", "am_174", "one"]);
    assert!(
        !rig.statuses()
            .iter()
            .any(|status| matches!(status, Status::Failed(_)))
    );
}

#[test]
fn the_buttons_work_on_cider_and_its_own_on_us() {
    let cider = Cider::start();
    let mut rig = Rig::new();
    connect(&mut rig, &cider);
    rig.play_tracks(vec![apple("176", 200), track("one")]);
    rig.until_playing("am_176");
    rig.send(Command::Seek(100 * SECOND));
    cider.until(|state| state["at"].as_f64().unwrap() > 99.0);
    rig.send(Command::Mute(true));
    cider.until(|state| state["volume"] == json!(0.0));
    rig.send(Command::Pause);
    cider.until(|state| state["playing"] == false);
    let now = rig.until(|now| now.player.status == Status::Paused);
    assert!(position(&now) >= 100 * SECOND);
    rig.send(Command::Toggle);
    cider.until(|state| state["playing"] == true);
    rig.until_playing("am_176");
    // After the time in which it may still be busy with what we asked.
    std::thread::park_timeout(Duration::from_millis(3200));
    cider.set(&json!({"playing": false}));
    rig.until(|now| now.player.status == Status::Paused);
    cider.set(&json!({"playing": true}));
    rig.until_playing("am_176");
    cider.set(&json!({"song": "999"}));
    let now = rig.until(|now| !now.notices.is_empty());
    assert_eq!(texts(&now), ["Cider plays something else now"]);
    assert_eq!(
        (&now.player.status, current(&now)),
        (&Status::Paused, "am_176")
    );
    // It is theirs until the person comes back to us.
    assert_eq!(cider.ask("state", None)["playing"], true);
    let left = position(&now);
    rig.send(Command::Toggle);
    let now = rig.until_playing("am_176");
    assert!(position(&now) >= left, "{left:?}");
    cider.until(|state| state["song"] == "i.c" && state["at"].as_f64().unwrap() > 99.0);
    // Another song here ends it there.
    rig.send(Command::Next);
    rig.until_playing("one");
    cider.until(|state| state["playing"] == false && state["autoplay"] == true);
}

#[test]
fn an_album_is_played_without_opening_it() {
    let cider = Cider::start();
    let mut rig = Rig::new();
    connect(&mut rig, &cider);
    let album = CollectionId {
        kind: CollectionKind::Album,
        id: "am_l.1".into(),
    };
    rig.send(Command::PlayCollection {
        id: album,
        shuffle: false,
    });
    let now = rig.until(|now| now.player.status == Status::Playing);
    assert_eq!(queued(&now), ["am_174", "am_175", "am_176", "am_i.d"]);
}

#[test]
fn songs_of_a_cider_that_is_not_there_are_passed_by() {
    let mut rig = Rig::new();
    let play = |rig: &Rig, start| {
        rig.send(Command::Play {
            tracks: vec![apple("174", 3), track("one")],
            start,
            origin: Origin::Collection,
        });
    };
    play(&rig, 0);
    // Chosen by hand it says why, and stays.
    let now = rig.until(|now| matches!(now.player.status, Status::Failed(_)));
    assert!(format!("{:?}", now.player.status).contains("Cider is not connected"));
    rig.send(Command::Next);
    rig.until_playing("one");
    // One that was closed since: the song it had is over, the next one from here plays.
    let mut cider = Cider::start();
    connect(&mut rig, &cider);
    rig.play_tracks(vec![track("two"), apple("176", 200), track("one")]);
    rig.until_playing("two");
    rig.until_playing("am_176");
    cider.program.kill().unwrap();
    cider.program.wait().unwrap();
    rig.until_playing("one");
    let now = rig.until(|now| now.sources.cider.link == Link::Absent);
    assert!(texts(&now)[0].starts_with("Skipped"), "{:?}", texts(&now));
}

#[test]
fn leaving_gives_cider_back() {
    let cider = Cider::start();
    let mut rig = Rig::new();
    connect(&mut rig, &cider);
    rig.play_tracks(vec![apple("176", 200)]);
    rig.until_playing("am_176");
    // Long enough for the history, which counts from when it was heard.
    rig.until(|now| position(now) > 6 * SECOND);
    let begin = Instant::now();
    rig.close();
    assert!(begin.elapsed() < SECOND, "{:?}", begin.elapsed());
    let state = cider.ask("state", None);
    assert_eq!(
        (&state["playing"], &state["autoplay"]),
        (&json!(false), &json!(true))
    );
    // It goes on where it was, and only when asked to.
    rig.open();
    let now = rig.until(|now| now.library.history.len() == 1);
    assert_eq!(now.player.status, Status::Paused);
    assert!(position(&now) >= 6 * SECOND);
    rig.send(Command::Toggle);
    rig.until_playing("am_176");
    cider.until(|state| state["at"].as_f64().unwrap() >= 6.0);
    // After a crash its autoplay is still off. The file says that it was us.
    rig.close();
    let file = rig.home.join("data/sung-next/secrets/cider.json");
    let mut kept: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    assert_eq!(kept["owes_autoplay"], false);
    kept["owes_autoplay"] = true.into();
    fs::write(&file, kept.to_string()).unwrap();
    cider.set(&json!({"autoplay": false}));
    rig.open();
    cider.until(|state| state["autoplay"] == true);
}

/// What Cider said just before it was let go of is told late, and is about nothing any more.
#[test]
fn a_late_word_from_cider_starts_nothing() {
    let cider = Cider::start();
    let mut rig = Rig::new();
    connect(&mut rig, &cider);
    rig.play_tracks(vec![apple("176", 200)]);
    rig.until_playing("am_176");
    std::thread::park_timeout(Duration::from_millis(3200));
    cider.set(&json!({"playing": false}));
    rig.until(|now| now.player.status == Status::Paused);
    let hold = Arc::clone(&rig.hold);
    let held = hold.lock();
    // It stops at the snapshot that this makes.
    rig.send(Command::Volume(0.5));
    std::thread::sleep(Duration::from_millis(50));
    rig.send(Command::DisconnectCider);
    cider.set(&json!({"playing": true}));
    // It is read every two seconds while it is paused.
    std::thread::sleep(Duration::from_millis(5500));
    drop(held);
    rig.until(|now| now.sources.cider.link == Link::Off);
    rig.pass(Duration::from_millis(100));
    let now = rig.now();
    assert_eq!(now.player.status, Status::Paused);
    assert!(now.player.clock.rate <= 0.0);
}
