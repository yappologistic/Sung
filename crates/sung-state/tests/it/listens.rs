//! What is told to `ListenBrainz`, against a stand-in that takes what the real one takes.

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use parking_lot::Mutex;
use serde_json::Value;
use sung_model::{Command, Link, Listens, Secret, Setting, Snapshot, Status};
use sung_store::{Dirs, SavedListen, Store};

use crate::rig::{PATIENCE, Rig};

/// The token that it knows, and the person it belongs to.
const TOKEN: &str = "right-word";
const PERSON: &str = "listener";

#[derive(Default)]
struct State {
    /// Has no time for anybody.
    is_down: bool,
    /// Knows nobody.
    is_strict: bool,
    /// Never takes a listen to a song with this title.
    spoilt: &'static str,
    /// What it took: the kind and the listens.
    taken: Vec<(String, Vec<Value>)>,
    /// How often it was asked anything.
    asked: usize,
}

struct Site {
    address: String,
    state: Arc<Mutex<State>>,
}

impl Site {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/apis", listener.local_addr().unwrap());
        let state = Arc::new(Mutex::new(State::default()));
        let theirs = Arc::clone(&state);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                // A client that hangs up is part of the game.
                let _ = answer(&mut stream.unwrap(), &theirs);
            }
        });
        Self { address, state }
    }

    fn connect(&self, token: &str) -> Command {
        Command::ConnectListens {
            address: Some(self.address.as_str().into()),
            token: Some(Secret::new(token)),
        }
    }

    /// Waits until it has taken so many listens, without what only plays now.
    fn until(&self, count: usize) -> Vec<Value> {
        let begin = std::time::Instant::now();
        loop {
            let state = self.state.lock();
            let real = state.taken.iter().filter(|(kind, _)| kind != "playing_now");
            let listens: Vec<_> = real.flat_map(|(_, listens)| listens.clone()).collect();
            drop(state);
            if listens.len() >= count {
                assert_eq!(listens.len(), count, "{listens:?}");
                return listens;
            }
            assert!(begin.elapsed() < PATIENCE, "never came: {listens:?}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

fn answer(stream: &mut TcpStream, state: &Mutex<State>) -> std::io::Result<()> {
    let mut reader = BufReader::new(&*stream);
    let mut lines = Vec::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let line = line.trim_end().to_owned();
        if line.is_empty() {
            break;
        }
        lines.push(line);
    }
    let header = |name: &str| {
        lines.iter().find_map(|line| {
            let (is, value) = line.split_once(": ")?;
            is.eq_ignore_ascii_case(name).then(|| value.to_owned())
        })
    };
    let length = header("content-length").map_or(0, |length| length.parse().unwrap());
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    let mut state = state.lock();
    state.asked += 1;
    let known = header("authorization").as_deref() == Some(&*format!("Token {TOKEN}"));
    let known = known && !state.is_strict;
    let (status, body) = match lines.first().map_or("", |line| line) {
        _ if state.is_down => ("503 Service Unavailable", String::new()),
        // This is how the real one says it, with a 200.
        "GET /apis/1/validate-token HTTP/1.1" if !known => (
            "200 OK",
            r#"{"code":200,"message":"Token invalid.","valid":false}"#.to_owned(),
        ),
        "GET /apis/1/validate-token HTTP/1.1" => (
            "200 OK",
            format!(
                r#"{{"code":200,"message":"Token valid.","valid":true,"user_name":"{PERSON}"}}"#
            ),
        ),
        "POST /apis/1/submit-listens HTTP/1.1" if !known => (
            "401 Unauthorized",
            r#"{"code":401,"error":"Invalid authorization token."}"#.to_owned(),
        ),
        "POST /apis/1/submit-listens HTTP/1.1" => {
            let body: Value = serde_json::from_slice(&body).unwrap();
            let kind = body["listen_type"].as_str().unwrap().to_owned();
            let listens = body["payload"].as_array().unwrap().clone();
            if is_fine(&kind, &listens, state.spoilt) {
                state.taken.push((kind, listens));
                ("200 OK", r#"{"status":"ok"}"#.to_owned())
            } else {
                ("400 Bad Request", r#"{"code":400,"error":"no"}"#.to_owned())
            }
        }
        _ => ("404 Not Found", String::new()),
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// The rules that its documents name.
fn is_fine(kind: &str, listens: &[Value], spoilt: &str) -> bool {
    let count = match kind {
        "single" | "playing_now" => listens.len() == 1,
        "import" => (1..=1000).contains(&listens.len()),
        _ => false,
    };
    count
        && listens.iter().all(|listen| {
            let song = &listen["track_metadata"];
            let has = |name: &str| song[name].as_str().is_some_and(|text| !text.is_empty());
            listen["listened_at"].is_u64() != (kind == "playing_now")
                && has("track_name")
                && has("artist_name")
                && song["track_name"] != spoilt
        })
}

fn listens(now: &Snapshot) -> &Listens {
    &now.sources.listens
}

fn connected() -> (Rig, Site) {
    let (mut rig, site) = (Rig::new(), Site::new());
    rig.send(site.connect(TOKEN));
    rig.until(|now| listens(now).link == Link::Ready);
    (rig, site)
}

/// Closes the program and opens it again, with these songs heard and nobody told of them.
fn reopen_with(rig: &mut Rig, titles: &[&str]) {
    rig.close();
    let paths = rig.paths();
    let dirs = Dirs {
        config: paths.config,
        data: paths.data,
        old: None,
    };
    let (store, saved) = Store::open(&dirs, |_| {}).unwrap();
    let mut waiting = saved.listens;
    waiting.extend(titles.iter().zip(1_700_000_000..).map(|(title, at)| {
        let (title, artist) = (String::from(*title), "Tester".to_owned());
        SavedListen {
            at,
            title,
            artist,
            album: None,
            seconds: None,
        }
    }));
    store.save_listens(&waiting);
    drop(store);
    rig.open();
}

fn titles(listens: &[Value]) -> Vec<&str> {
    let titles = listens.iter();
    let titles = titles.map(|listen| listen["track_metadata"]["track_name"].as_str().unwrap());
    titles.collect()
}

#[test]
fn a_song_is_told_when_it_begins_and_when_it_was_heard() {
    let (mut rig, site) = connected();
    assert_eq!(&*listens(&rig.now()).user, PERSON);
    // Twice as fast as it is, half of a long song takes eight seconds.
    rig.listener.set_speed(1);
    rig.send(Command::Set(Setting::Speed(200)));
    // A short one is not worth counting, and one that is heard in private is nobody's business.
    rig.play(&["tone-1"]);
    rig.until_playing("tone-1");
    rig.until(|now| now.player.status == Status::Paused);
    rig.send(Command::Private(true));
    rig.play(&["tone-2"]);
    rig.until_playing("tone-2");
    rig.send(Command::Private(false));
    let since = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap();
    rig.play(&["long-1"]);
    rig.listener.let_run();
    let heard = site.until(1);
    let song = &heard[0]["track_metadata"];
    assert_eq!(song["track_name"], "Long-1");
    assert_eq!(song["artist_name"], "Tester");
    assert_eq!(song["release_name"], "Album");
    assert_eq!(song["additional_info"]["duration"], 30);
    let at = heard[0]["listened_at"].as_u64().unwrap();
    assert!((since.as_secs()..since.as_secs() + 5).contains(&at));
    let now = rig.until(|now| listens(now).waiting == 0);
    assert_eq!(now.player.status, Status::Playing);
    let state = site.state.lock();
    let began = state
        .taken
        .iter()
        .filter(|(kind, _)| kind == "playing_now")
        .flat_map(|(_, listens)| titles(listens));
    assert_eq!(began.collect::<Vec<_>>(), ["Tone-1", "Long-1"]);
}

#[test]
fn what_was_heard_waits_for_the_server_also_over_a_restart() {
    let (mut rig, site) = connected();
    site.state.lock().is_down = true;
    reopen_with(&mut rig, &["One", "Two"]);
    let now = rig.now();
    assert_eq!(listens(&now).waiting, 2);
    assert_eq!(&*listens(&now).user, PERSON);
    rig.until(|now| listens(now).link == Link::Absent);
    site.state.lock().is_down = false;
    rig.send(Command::SendListens);
    let now = rig.until(|now| listens(now).waiting == 0);
    assert_eq!(listens(&now).link, Link::Ready);
    assert_eq!(titles(&site.until(2)), ["One", "Two"]);
    reopen_with(&mut rig, &[]);
    rig.until(|now| listens(now).link == Link::Ready);
    assert_eq!(listens(&rig.now()).waiting, 0);
    site.until(2);
}

#[test]
fn one_that_is_never_taken_does_not_hold_up_the_others() {
    let (mut rig, site) = connected();
    site.state.lock().spoilt = "7";
    let names: Vec<_> = (0..120).map(|name| name.to_string()).collect();
    let mut names: Vec<_> = names.iter().map(String::as_str).collect();
    reopen_with(&mut rig, &names);
    rig.until(|now| listens(now).link == Link::Ready && listens(now).waiting == 0);
    names.remove(7);
    assert_eq!(titles(&site.until(119)), names);
    // It is looked for by halves, not one by one.
    let asked = site.state.lock().asked;
    assert!(asked < 25, "{asked}");
}

#[test]
fn a_token_that_is_not_known_is_refused_and_the_one_before_goes_on() {
    let mut rig = Rig::new();
    let site = Site::new();
    rig.send(site.connect("wrong-word"));
    rig.until(|now| listens(now).link == Link::Refused);
    let kept = rig.paths().data.join("secrets/listens.json");
    assert!(!kept.exists());
    rig.send(site.connect(TOKEN));
    rig.until(|now| listens(now).link == Link::Ready);
    site.state.lock().is_down = true;
    reopen_with(&mut rig, &["One"]);
    rig.until(|now| listens(now).link == Link::Absent);
    site.state.lock().is_down = false;
    // Another one is tried, and does not count.
    rig.send(site.connect("wrong-word"));
    site.until(1);
    let now = rig.until(|now| listens(now).waiting == 0);
    assert_eq!(listens(&now).link, Link::Refused);
    assert!(std::fs::read_to_string(&kept).unwrap().contains(TOKEN));
    // It is taken back there. Nobody goes on knocking.
    site.state.lock().is_strict = true;
    reopen_with(&mut rig, &["Two"]);
    rig.until(|now| listens(now).link == Link::Refused && listens(now).waiting == 1);
    let asked = site.state.lock().asked;
    rig.send(Command::SendListens);
    rig.play(&["tone-1"]);
    rig.until_playing("tone-1");
    rig.pass(Duration::from_millis(200));
    assert_eq!(site.state.lock().asked, asked);
    // Forgetting it forgets everything.
    rig.send(Command::DisconnectListens);
    let now = rig.until(|now| listens(now).link == Link::Off);
    assert_eq!(*listens(&now), Listens::default());
    assert!(!kept.exists());
    reopen_with(&mut rig, &[]);
    assert_eq!(*listens(&rig.now()), Listens::default());
}

#[test]
fn a_token_does_not_go_out_in_the_open() {
    let mut rig = Rig::new();
    rig.send(Command::ConnectListens {
        address: Some("http://listens.example.org".into()),
        token: Some(Secret::new(TOKEN)),
    });
    let now = rig.until(|now| matches!(listens(now).link, Link::Failed(_)));
    let Link::Failed(problem) = &listens(&now).link else {
        panic!("{:?}", listens(&now).link);
    };
    assert!(format!("{problem:?}").contains("https"));
    // The word is in nothing that can be printed.
    assert!(!format!("{now:?}").contains(TOKEN));
}
