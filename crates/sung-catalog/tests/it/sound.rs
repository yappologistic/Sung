//! Looking for sound at the site itself, which is a small server here: what it is told, what is
//! made of its answers, and who is asked when it gives none.

use std::collections::HashMap;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use parking_lot::{Condvar, Mutex};
use serde_json::{Value, json};
use sung_catalog::{Catalog, Config, Error, IDLE, Sound, Want};
use sung_model::SearchFilter;
use sung_net::{Cancel, Client, Download};

use crate::{Answer, PATIENCE, begin, modules, wait};

/// One request.
#[derive(Clone, Debug)]
struct Asked {
    /// Counts connections.
    connection: usize,
    path: String,
    /// The names in lower case.
    headers: HashMap<String, String>,
    body: String,
}

/// How the site behaves.
#[derive(Clone, Copy, Default, PartialEq)]
enum Mood {
    #[default]
    Good,
    /// It takes requests and does not answer.
    Slow,
    /// It ends each connection after an answer, without having said so.
    HangsUp,
    /// It takes the next request, hangs up without an answer, and is good again.
    DropsOne,
    /// It sends the end of a page when the question after it has come.
    HoldsPage,
}

#[derive(Default)]
struct State {
    asked: Vec<Asked>,
    /// What is said about a song, instead of [`song`].
    answers: HashMap<String, Vec<u8>>,
    mood: Mood,
    now: usize,
    most: usize,
}

/// The site, until the test process ends.
#[derive(Clone)]
struct Site {
    address: String,
    state: Arc<(Mutex<State>, Condvar)>,
}

impl Site {
    fn open() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let site = Self {
            address: format!("http://{}", listener.local_addr().unwrap()),
            state: Arc::default(),
        };
        let this = site.clone();
        thread::spawn(move || {
            for (connection, stream) in listener.incoming().enumerate() {
                let this = this.clone();
                // Whoever hangs up is done.
                thread::spawn(move || this.serve(connection, stream.unwrap()).ok());
            }
        });
        site
    }

    fn state(&self) -> parking_lot::MutexGuard<'_, State> {
        self.state.0.lock()
    }

    fn say(&self, song: &str, answer: impl Into<Vec<u8>>) {
        self.state().answers.insert(song.to_owned(), answer.into());
    }

    fn asked(&self) -> Vec<Asked> {
        self.state().asked.clone()
    }

    fn set(&self, mood: Mood) {
        self.state().mood = mood;
        self.state.1.notify_all();
    }

    fn serve(&self, connection: usize, mut stream: TcpStream) -> std::io::Result<()> {
        let mut lines = BufReader::new(stream.try_clone()?);
        loop {
            let mut head = Vec::new();
            loop {
                let mut line = String::new();
                if lines.read_line(&mut line)? == 0 {
                    return Ok(());
                }
                if line.trim_end().is_empty() {
                    break;
                }
                head.push(line.trim_end().to_owned());
            }
            let path = head[0].split(' ').nth(1).unwrap().to_owned();
            let headers = head[1..].iter().filter_map(|line| line.split_once(": "));
            let headers: HashMap<_, _> = headers
                .map(|(name, value)| (name.to_lowercase(), value.to_owned()))
                .collect();
            let length = headers
                .get("content-length")
                .map_or(0, |it| it.parse().unwrap());
            let mut body = vec![0; length];
            lines.read_exact(&mut body)?;
            let body = String::from_utf8(body).unwrap();
            let mut state = self.state();
            state.asked.push(Asked {
                connection,
                path: path.clone(),
                headers,
                body: body.clone(),
            });
            if state.mood == Mood::DropsOne {
                state.mood = Mood::Good;
                return stream.shutdown(std::net::Shutdown::Both);
            }
            state.now += 1;
            state.most = state.most.max(state.now);
            self.state
                .1
                .wait_while(&mut state, |state| state.mood == Mood::Slow);
            state.now -= 1;
            let is_page = path.starts_with("/watch?v=");
            let (extra, answer) = if is_page {
                let count = state.asked.len();
                let page = format!(
                    "<html>{0}<script>ytcfg.set({{\"VISITOR_DATA\":\"visitor%3D\",\"X\":1}})</script>{0}",
                    " ".repeat(300_000)
                );
                let cookies = format!(
                    "Set-Cookie: VISITOR={count}; Path=/; Secure\r\nSet-Cookie: YSC=abc; HttpOnly\r\n"
                );
                (cookies, page.into_bytes())
            } else {
                let question: Value = serde_json::from_str(&body).unwrap();
                let name = question["videoId"].as_str().unwrap();
                let known = state.answers.get(name).cloned();
                let answer =
                    known.unwrap_or_else(|| song(name, &[offer("good", 160)]).to_string().into());
                (String::new(), answer)
            };
            let (hangs_up, holds) = (
                state.mood == Mood::HangsUp,
                is_page && state.mood == Mood::HoldsPage,
            );
            let count = state.asked.len();
            drop(state);
            self.state.1.notify_all();
            let status = if answer.is_empty() {
                "403 Forbidden"
            } else {
                "200 OK"
            };
            write!(
                stream,
                "HTTP/1.1 {status}\r\n{extra}Content-Length: {}\r\n\r\n",
                answer.len()
            )?;
            let (start, end) = answer.split_at(if holds { 400_000 } else { 0 });
            stream.write_all(start)?;
            if holds {
                let is_alone = |state: &mut State| state.asked.len() == count;
                self.state.1.wait_while(&mut self.state(), is_alone);
            }
            stream.write_all(end)?;
            if hangs_up {
                return stream.shutdown(std::net::Shutdown::Both);
            }
        }
    }
}

/// One form of a song, with so many thousands of bits per second.
fn offer(name: &str, rate: u32) -> Value {
    json!({
        "url": format!("https://sound.test/{name}?expire=1&id=2"),
        "mimeType": "audio/webm; codecs=\"opus\"",
        "averageBitrate": rate * 1000,
        "contentLength": (rate * 1000).to_string(),
        "approxDurationMs": "212000",
        "audioQuality": "AUDIO_QUALITY_MEDIUM",
        "audioChannels": 2,
        "loudnessDb": -1.99,
    })
}

/// The same with something else about it.
#[expect(clippy::needless_pass_by_value, reason = "it is made where it is said")]
fn but(offer: &Value, change: Value) -> Value {
    let mut offer = offer.clone();
    let change = change.as_object().unwrap().clone();
    offer.as_object_mut().unwrap().extend(change);
    offer
}

fn song(name: &str, offers: &[Value]) -> Value {
    json!({
        "playabilityStatus": {"status": "OK"},
        "videoDetails": {"videoId": name, "lengthSeconds": "212"},
        "streamingData": {"adaptiveFormats": offers},
    })
}

/// A catalogue that asks this site. Without a helper there is nobody else to ask.
fn open(directory: &Path, site: &Site, has_helper: bool) -> Catalog {
    let python = if has_helper { "python3" } else { "/no/helper" };
    Catalog::new(Config {
        client: Client::new("test"),
        site: None,
        sound_site: Some(site.address.clone()),
        python: python.into(),
        directory: directory.to_owned(),
        modules: Some(modules()),
        renewed: None,
        idle: IDLE,
    })
    .unwrap()
}

fn find(catalog: &Catalog, song: &str, want: Want) -> Answer<Sound> {
    wait(|done| catalog.resolve(song, want, done))
}

#[test]
fn two_questions_lead_to_the_sound() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::open();
    let catalog = open(dir.path(), &site, false);
    let sound = find(&catalog, "song0000001", Want::default()).unwrap();
    assert_eq!(sound.url, "https://sound.test/good?expire=1&id=2");
    assert_eq!(sound.duration, Some(Duration::from_secs(212)));
    let loud = sound.loudness.unwrap();
    assert!((loud - -15.99).abs() < 0.001, "{loud}");
    let agent = sound.headers.iter().find(|(name, _)| name == "User-Agent");
    assert!(agent.unwrap().1.starts_with("Mozilla/5.0"));
    let asked = site.asked();
    let paths: Vec<_> = asked.iter().map(|asked| &*asked.path).collect();
    let page = "/watch?v=song0000001&bpctr=9999999999&has_verified=1";
    assert_eq!(paths, [page, "/youtubei/v1/player?prettyPrint=false"]);
    // The page names the visitor and gives them cookies, and both come back.
    assert_eq!(asked[1].headers["x-goog-visitor-id"], "visitor%3D");
    assert_eq!(
        asked[1].headers["cookie"],
        "PREF=hl=en&tz=UTC; SOCS=CAI; VISITOR=1; YSC=abc"
    );
    assert!(asked[0].headers["cookie"].starts_with("PREF=hl=en&tz=UTC; SOCS=CAI"));
    let question: Value = serde_json::from_str(&asked[1].body).unwrap();
    let client = &question["context"]["client"];
    assert_eq!(client["clientName"], "VISIONOS");
    assert_eq!(
        client["clientVersion"],
        asked[1].headers["x-youtube-client-version"]
    );
    assert_eq!(client["userAgent"], asked[1].headers["user-agent"]);
}

/// Two are there at once, for the page and for the question that is asked while that comes. A third
/// is needed if the next song is looked for before the page is done.
#[test]
fn the_next_songs_use_the_same_connections() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::open();
    let catalog = open(dir.path(), &site, false);
    for number in 0..10 {
        find(&catalog, &format!("song{number}"), Want::default()).unwrap();
    }
    let asked = site.asked();
    assert_eq!(asked.len(), 20);
    let last = asked.iter().map(|asked| asked.connection).max().unwrap();
    assert!(last < 3, "{last}");
}

/// The page takes the longest of all, and only its beginning is needed.
#[test]
fn the_second_question_does_not_wait_for_all_of_the_page() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::open();
    // Which ends only once that question was asked.
    site.set(Mood::HoldsPage);
    let catalog = open(dir.path(), &site, false);
    find(&catalog, "song1", Want::default()).unwrap();
}

/// The site closes a connection that nobody used for a while, and that may show only when it is
/// used again.
#[test]
fn a_connection_that_was_closed_meanwhile_costs_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::open();
    let catalog = open(dir.path(), &site, false);
    find(&catalog, "a", Want::default()).unwrap();
    site.set(Mood::DropsOne);
    find(&catalog, "b", Want::default()).unwrap();
    assert_eq!(site.asked().len(), 5);
    site.set(Mood::HangsUp);
    for song in ["c", "d"] {
        find(&catalog, song, Want::default()).unwrap();
    }
}

/// The order is that of `yt-dlp`, which looks at these one after the other.
#[test]
fn the_best_form_is_chosen_as_yt_dlp_chooses() {
    let good = offer("good", 130);
    let mp4 =
        json!({"mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "url": "https://sound.test/mp4"});
    let worse = |change: Value| but(&offer("bad", 900), change);
    let best = Want::default();
    let (saver, second) = (
        Want {
            saver: true,
            ..best
        },
        Want {
            second: true,
            ..best
        },
    );
    let voice = |name: &str, own: bool| json!({"audioTrack": {"displayName": name, "audioIsDefault": own, "id": "en.4"}});
    let cases: Vec<(&str, Want, Vec<Value>, &str)> = vec![
        ("larger", best, vec![offer("bad", 60), good.clone()], "good"),
        (
            "the container is first",
            best,
            vec![but(&offer("x", 900), mp4.clone()), good.clone()],
            "good",
        ),
        (
            "the second container",
            second,
            vec![good.clone(), but(&offer("x", 60), mp4.clone())],
            "mp4",
        ),
        (
            "the other container before none",
            second,
            vec![good.clone()],
            "good",
        ),
        (
            "neither container",
            best,
            vec![but(&good, json!({"mimeType": "audio/3gpp"}))],
            "good",
        ),
        (
            "quality",
            best,
            vec![
                worse(json!({"audioQuality": "AUDIO_QUALITY_LOW"})),
                good.clone(),
            ],
            "good",
        ),
        (
            "evened out",
            best,
            vec![worse(json!({"isDrc": true})), good.clone()],
            "good",
        ),
        (
            "channels",
            best,
            vec![worse(json!({"audioChannels": 1})), good.clone()],
            "good",
        ),
        (
            "codec",
            best,
            vec![
                worse(json!({"mimeType": "audio/webm; codecs=\"vorbis\""})),
                good.clone(),
            ],
            "good",
        ),
        (
            "broken",
            best,
            vec![worse(json!({"approxDurationMs": "90000"})), good.clone()],
            "good",
        ),
        (
            "dubbed",
            best,
            vec![
                worse(voice("English", false)),
                but(&good, voice("Danish original", true)),
            ],
            "good",
        ),
        (
            "described",
            best,
            vec![
                worse(voice("Descriptive", false)),
                but(&good, voice("English", false)),
            ],
            "good",
        ),
        (
            "video",
            best,
            vec![worse(json!({"mimeType": "video/webm"})), good.clone()],
            "good",
        ),
        (
            "no address",
            best,
            vec![worse(json!({"url": null})), good.clone()],
            "good",
        ),
        (
            "a riddle",
            best,
            vec![
                worse(json!({"url": "https://sound.test/x?a=1&n=abc"})),
                good.clone(),
            ],
            "good",
        ),
        (
            "in pieces",
            best,
            vec![worse(json!({"targetDurationSec": 5.0})), good.clone()],
            "good",
        ),
        (
            "in pieces too",
            best,
            vec![
                worse(json!({"type": "FORMAT_STREAM_TYPE_OTF"})),
                good.clone(),
            ],
            "good",
        ),
        (
            "locked",
            best,
            vec![worse(json!({"drmFamilies": ["WIDEVINE"]})), good.clone()],
            "good",
        ),
        (
            "of another shape",
            best,
            vec![
                json!(3),
                worse(json!({"audioChannels": "two"})),
                good.clone(),
            ],
            "good",
        ),
        (
            "small",
            saver,
            vec![good.clone(), offer("small", 60), offer("tiny", 30)],
            "small",
        ),
        (
            "small in the other container",
            saver,
            vec![good.clone(), but(&offer("x", 60), mp4)],
            "mp4",
        ),
        ("none is small", saver, vec![good.clone()], "good"),
    ];
    let dir = tempfile::tempdir().unwrap();
    let site = Site::open();
    let catalog = open(dir.path(), &site, false);
    for (at, (what, want, offers, wanted)) in cases.into_iter().enumerate() {
        // Either way round, so that no case holds because of where it stands.
        for turned in [false, true] {
            let mut offers = offers.clone();
            if turned {
                offers.reverse();
            }
            let name = format!("case-{at}-{turned}");
            site.say(&name, song(&name, &offers).to_string());
            let found = find(&catalog, &name, want).unwrap();
            let is_wanted = found
                .url
                .starts_with(&format!("https://sound.test/{wanted}"));
            assert!(is_wanted, "{what}: {}", found.url);
        }
    }
}

#[test]
fn who_gets_no_answer_there_asks_the_helper() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::open();
    site.say("songrefused", "");
    site.say(
        "songno",
        r#"{"playabilityStatus": {"status": "LOGIN_REQUIRED"}}"#,
    );
    site.say(
        "songother",
        song("another", &[offer("good", 130)]).to_string(),
    );
    site.say("songshape", "<html>");
    site.say("songempty", song("songempty", &[]).to_string());
    let riddle = but(
        &offer("x", 130),
        json!({"url": "https://sound.test/x?n=abc"}),
    );
    site.say("songriddle", song("songriddle", &[riddle]).to_string());
    let catalog = open(dir.path(), &site, true);
    // The stand-in fails a song that is asked for the slow way without a reason. Refused, the
    // quick way is not tried again, which is reason enough.
    for name in ["songshape", "songempty", "songriddle"] {
        let sound = find(&catalog, name, Want::default()).unwrap();
        assert!(sound.url.contains("bestaudio"), "{name}: {}", sound.url);
    }
    for name in ["songrefused", "songno", "songother"] {
        let error = find(&catalog, name, Want::default()).unwrap_err();
        assert!(matches!(error, Error::Other(_)), "{name}: {error:?}");
    }
    site.say("riddle", r#"{"playabilityStatus": {"status": "ERROR"}}"#);
    find(&catalog, "riddle", Want::default()).unwrap();
    // What is wrong is said by the helper, which knows what it is.
    site.say("private", r#"{"playabilityStatus": {"status": "ERROR"}}"#);
    assert_eq!(
        find(&catalog, "private", Want::default()).unwrap_err(),
        Error::Unavailable
    );
}

/// What the site said last did not lead to sound, so it is not asked again.
#[test]
fn another_address_comes_from_the_helper_and_a_new_visit_begins() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::open();
    let catalog = open(dir.path(), &site, true);
    find(&catalog, "song1", Want::default()).unwrap();
    let anew = Want {
        anew: true,
        ..Want::default()
    };
    assert!(
        find(&catalog, "song1", anew)
            .unwrap()
            .url
            .contains("bestaudio")
    );
    assert_eq!(site.asked().len(), 2);
    find(&catalog, "song2", Want::default()).unwrap();
    let asked = site.asked();
    assert_eq!(asked.len(), 4);
    assert_eq!(asked[2].headers["cookie"], asked[0].headers["cookie"]);
}

#[test]
fn a_visit_ends_after_fifty_songs() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::open();
    let catalog = open(dir.path(), &site, false);
    for number in 0..101 {
        find(&catalog, &format!("song{number}"), Want::default()).unwrap();
    }
    let pages = site.asked().into_iter().step_by(2);
    let first: Vec<_> = pages
        .enumerate()
        .filter(|(_, page)| !page.headers["cookie"].contains("VISITOR"))
        .map(|(at, _)| at)
        .collect();
    assert_eq!(first, [0, 50, 100]);
}

#[test]
fn without_a_connection_nobody_else_is_asked() {
    let dir = tempfile::tempdir().unwrap();
    let mut site = Site::open();
    // Nothing listens there any more.
    let gone = TcpListener::bind("127.0.0.1:0").unwrap();
    site.address = format!("http://{}", gone.local_addr().unwrap());
    drop(gone);
    let catalog = open(dir.path(), &site, true);
    assert_eq!(
        find(&catalog, "song1", Want::default()).unwrap_err(),
        Error::Offline
    );
}

#[test]
fn a_withdrawn_question_makes_room_for_the_next() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::open();
    site.set(Mood::Slow);
    let catalog = open(dir.path(), &site, false);
    let mut asked: Vec<_> = (0..5)
        .map(|number| {
            begin(|done| catalog.resolve(&format!("song{number}"), Want::default(), done))
        })
        .collect();
    let start = Instant::now();
    while site.asked().len() < 2 {
        assert!(start.elapsed() < PATIENCE);
        thread::yield_now();
    }
    let last = asked.pop().unwrap();
    let (findings, answers): (Vec<_>, Vec<_>) = asked.into_iter().unzip();
    drop(findings);
    for inbox in answers {
        assert!(inbox.recv_timeout(PATIENCE).is_err(), "never called");
    }
    site.set(Mood::Good);
    last.1.recv_timeout(PATIENCE).unwrap().unwrap();
    // The two that were under way, and the last. The others were never asked for.
    let paths = site.asked().into_iter().map(|asked| asked.path);
    let pages = paths.filter(|path| path.starts_with("/watch")).count();
    assert!(pages <= 3, "{pages}");
}

#[test]
fn closing_does_not_wait_for_the_site() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::open();
    site.set(Mood::Slow);
    let catalog = open(dir.path(), &site, false);
    let (_finding, inbox) = begin(|done| catalog.resolve("song1", Want::default(), done));
    let start = Instant::now();
    while site.asked().is_empty() {
        assert!(start.elapsed() < PATIENCE);
        thread::yield_now();
    }
    let start = Instant::now();
    drop(catalog);
    assert!(start.elapsed() < Duration::from_secs(1));
    assert!(inbox.recv_timeout(PATIENCE).is_err(), "never called");
}

/// Two at a time, so that a list somebody hurries through is no storm of requests.
#[test]
fn two_songs_are_looked_for_at_a_time() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::open();
    let catalog = open(dir.path(), &site, false);
    let asked: Vec<_> = (0..8)
        .map(|number| {
            begin(|done| catalog.resolve(&format!("song{number}"), Want::default(), done))
        })
        .collect();
    for (_, inbox) in &asked {
        inbox.recv_timeout(PATIENCE).unwrap().unwrap();
    }
    assert!(site.state().most <= 2, "{}", site.state().most);
}

/// Whatever the site says, there is an answer, and it is never a wrong address.
#[test]
fn an_answer_that_is_damaged_is_no_answer() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::open();
    let catalog = open(dir.path(), &site, false);
    let whole = song("song1", &[offer("good", 130)]).to_string();
    let mut random = 7_u64;
    let mut next = |below: usize| {
        random = random
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(random >> 33).unwrap() % below
    };
    for round in 0..300 {
        let mut damaged = whole.clone().into_bytes();
        if round % 2 == 0 {
            damaged.truncate(next(whole.len()));
        } else {
            for _ in 0..3 {
                let at = next(whole.len());
                damaged[at] = b"0\"{}[],:x"[next(9)];
            }
        }
        let shown = String::from_utf8_lossy(&damaged).into_owned();
        site.say("song1", damaged);
        match find(&catalog, "song1", Want::default()) {
            Ok(sound) => assert!(sound.url.starts_with("http"), "{shown}"),
            Err(error) => assert!(matches!(error, Error::Missing(_)), "{error:?} for {shown}"),
        }
    }
    for name in ["", "a/b", "a&list=x", "a b", "\u{e4}"] {
        assert!(find(&catalog, name, Want::default()).is_err(), "{name}");
    }
    let asked = site.asked().into_iter();
    let is_ours = |asked: &Asked| {
        asked.path.starts_with("/watch?v=song1&") || asked.path.starts_with("/youtubei")
    };
    assert!(asked.into_iter().all(|asked| is_ours(&asked)));
}

/// The parameter of an address.
fn parameter<'a>(address: &'a str, name: &str) -> Option<&'a str> {
    let mut all = address.split(['?', '&']).skip(1);
    all.find_map(|one| one.strip_prefix(name)?.strip_prefix('='))
}

/// The site itself says what `yt-dlp` is told, and what it hands out can be fetched to its end.
#[test]
#[ignore = "needs the network"]
fn real_songs_are_the_ones_that_yt_dlp_finds() {
    let dir = tempfile::tempdir().unwrap();
    let bundled = std::env::home_dir()
        .unwrap()
        .join(".local/lib/sung/runtime/bin/python");
    let catalog = |directory: &str, sound_site| {
        Catalog::new(Config {
            client: Client::new("test"),
            site: None,
            sound_site,
            python: bundled.clone(),
            directory: dir.path().join(directory),
            modules: None,
            renewed: None,
            idle: IDLE,
        })
        .unwrap()
    };
    let ours = catalog("ours", Some(sung_catalog::SOUND_SITE.to_owned()));
    let theirs = catalog("theirs", None);
    let want = Want {
        loudness: true,
        ..Want::default()
    };
    let client = Client::new("test");
    let mut late = Vec::new();
    for what in [
        "miles davis",
        "bach cello",
        "abba",
        "daft punk",
        "portishead",
    ] {
        let found = wait(|done| ours.search(what, SearchFilter::Songs, None, done)).unwrap();
        for track in found.what.tracks.iter().take(4) {
            let begun = Instant::now();
            let one = find(&ours, &track.remote, want).unwrap();
            late.push(begun.elapsed());
            let other = find(&theirs, &track.remote, want).unwrap();
            assert!(
                one.how.contains("page by"),
                "the helper was asked: {}",
                one.how
            );
            for name in ["itag", "clen"] {
                assert_eq!(parameter(&one.url, name), parameter(&other.url, name));
            }
            assert_eq!(one.duration, other.duration);
            if let (Some(one), Some(other)) = (one.loudness, other.loudness) {
                assert!((one - other).abs() < 0.05, "{one} and {other}");
            }
            let path = dir.path().join("song");
            let what = Download {
                url: &one.url,
                headers: &one.headers,
                max_bytes: 100 << 20,
            };
            client
                .download(&what, &path, &Cancel::new(), |_| {})
                .unwrap();
            let size = std::fs::metadata(&path).unwrap().len().to_string();
            assert_eq!(Some(&*size), parameter(&one.url, "clen"));
        }
    }
    late.sort();
    println!("{late:?}");
    assert!(late[late.len() / 2] < Duration::from_secs(1), "{late:?}");
}

/// A form of a video with so many lines.
fn film(name: &str, lines: u32) -> Value {
    json!({
        "url": format!("https://films.test/{name}?expire=1"),
        "mimeType": "video/mp4; codecs=\"avc1.4d401f\"",
        "width": lines * 16 / 9,
        "height": lines,
        "fps": 25,
        "bitrate": 1_000_000,
        "initRange": {"start": "0", "end": "738"},
        "indexRange": {"start": "739", "end": "1230"},
    })
}

#[test]
fn the_pictures_of_a_video_are_chosen_and_never_its_sound() {
    let good = film("good", 720);
    let bad = |change: Value| but(&film("bad", 720), change);
    let cases: Vec<(&str, Vec<Value>, Option<&str>)> = vec![
        (
            "the largest",
            vec![film("bad", 360), good.clone(), film("bad", 480)],
            Some("good"),
        ),
        (
            "not a larger one",
            vec![film("bad", 1080), good.clone()],
            Some("good"),
        ),
        (
            "a smaller one if there is no other",
            vec![film("small", 240)],
            Some("small"),
        ),
        (
            "no more pictures than are seen",
            vec![good.clone(), bad(json!({"fps": 60}))],
            Some("good"),
        ),
        (
            "the form that is read with less work",
            vec![
                bad(json!({"mimeType": "video/mp4; codecs=\"av01.0.05M.08\""})),
                good.clone(),
            ],
            Some("good"),
        ),
        (
            "one that stands on its end",
            vec![
                film("bad", 480),
                but(&good, json!({"width": 720, "height": 1280})),
            ],
            Some("good"),
        ),
        (
            "another kind of file",
            vec![bad(json!({"mimeType": "video/webm; codecs=\"vp9\""}))],
            None,
        ),
        (
            "without an index",
            vec![bad(json!({"indexRange": null}))],
            None,
        ),
        (
            "an index that is none",
            vec![bad(json!({"indexRange": {"start": "9", "end": "1"}}))],
            None,
        ),
        (
            "a riddle",
            vec![bad(json!({"url": "https://films.test/bad?n=riddle"}))],
            None,
        ),
        ("only sound", vec![offer("bad", 160)], None),
        ("nothing", Vec::new(), None),
    ];
    let (dir, site) = (tempfile::tempdir().unwrap(), Site::open());
    let catalog = open(dir.path(), &site, false);
    for (what, offers, wanted) in cases {
        site.say("film", song("film", &offers).to_string());
        let found = wait(|done| catalog.pictures("film", 720, done)).unwrap();
        let name = found.as_ref().map(|found| {
            let (_, name) = found.url.split_once("test/").unwrap();
            name.split_once('?').unwrap().0
        });
        assert_eq!(name, wanted, "{what}");
        if let Some(found) = &found {
            assert_eq!(found.duration, Some(Duration::from_secs(212)), "{what}");
            assert_eq!(
                (&found.head, &found.index),
                (&(0..=738), &(739..=1230)),
                "{what}"
            );
            assert!(
                found.headers.iter().any(|(name, _)| name == "User-Agent"),
                "{what}"
            );
            assert_eq!(found.rate, 25, "{what}");
        }
    }
    // The sound of the same is what it was, whatever pictures there are.
    site.say(
        "film",
        song("film", &[good, offer("good", 160)]).to_string(),
    );
    let sound = find(&catalog, "film", Want::default()).unwrap();
    assert!(sound.url.starts_with("https://sound.test/"));
}

#[test]
fn a_video_that_is_refused_has_no_pictures() {
    let (dir, site) = (tempfile::tempdir().unwrap(), Site::open());
    // There is a helper, and it is not started for that.
    let catalog = open(dir.path(), &site, true);
    let refused = json!({"playabilityStatus": {"status": "LOGIN_REQUIRED"}}).to_string();
    for answer in [refused, "no answer at all".into(), String::new()] {
        site.say("film", answer.clone());
        let found = wait(|done| catalog.pictures("film", 720, done));
        assert_eq!(found, Ok(None), "{answer}");
    }
    assert_eq!(wait(|done| catalog.pictures("../x", 720, done)), Ok(None));
    // One that nobody waits for any more is not heard of.
    site.set(Mood::Slow);
    let (finding, inbox) = begin(|done| catalog.pictures("film", 720, done));
    drop(finding);
    assert!(inbox.recv_timeout(Duration::from_millis(500)).is_err());
    site.set(Mood::Good);
}
