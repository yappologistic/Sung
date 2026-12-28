//! A stand-in for the site: a small HTTP server on this computer that keeps its connections open.

use std::collections::HashSet;
use std::io::{self, BufReader, Write as _};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use parking_lot::{Condvar, Mutex};
use serde_json::{Value, json};

use crate::PATIENCE;

/// A question as it arrived.
pub(crate) struct Ask {
    /// What it is about, in short: "hint miles", "songs miles", "more token", "browse id",
    /// "play id" or "greet".
    pub(crate) name: String,
    pub(crate) visitor: Option<String>,
    /// Who is said to ask.
    pub(crate) client: String,
    /// Whether it is about what plays after a song and not about the song.
    pub(crate) is_radio: bool,
}

/// What the site does with it.
pub(crate) enum Reply {
    Json(String),
    Status(u16),
    /// Closes the connection instead.
    Cut,
}

#[derive(Default)]
struct State {
    seen: Vec<String>,
    held: HashSet<String>,
    lines: Vec<TcpStream>,
    readers: Vec<JoinHandle<()>>,
    is_over: bool,
}

struct Shared {
    state: Mutex<State>,
    bell: Condvar,
    answer: Box<dyn Fn(&Ask) -> Reply + Send + Sync>,
}

/// The stand-in. Ends when it is dropped.
pub(crate) struct Site {
    pub(crate) address: String,
    shared: Arc<Shared>,
    listener: TcpListener,
    door: Option<JoinHandle<()>>,
}

impl Site {
    pub(crate) fn new(answer: impl Fn(&Ask) -> Reply + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let shared = Arc::new(Shared {
            state: Mutex::default(),
            bell: Condvar::new(),
            answer: Box::new(answer),
        });
        let (of, incoming) = (Arc::clone(&shared), listener.try_clone().unwrap());
        let door = thread::spawn(move || {
            for line in incoming.incoming() {
                let mut state = of.state.lock();
                if state.is_over {
                    break;
                }
                let line: TcpStream = line.unwrap();
                state.lines.push(line.try_clone().unwrap());
                let of = Arc::clone(&of);
                let reader = thread::spawn(move || of.serve(&line).unwrap_or_default());
                state.readers.push(reader);
            }
        });
        Self {
            address: format!("http://{}", listener.local_addr().unwrap()),
            shared,
            listener,
            door: Some(door),
        }
    }

    /// Has questions of this name wait until they are let go.
    pub(crate) fn hold(&self, name: &str) {
        self.shared.state.lock().held.insert(name.into());
    }

    pub(crate) fn let_go(&self, name: &str) {
        self.shared.state.lock().held.remove(name);
        self.shared.bell.notify_all();
    }

    /// What was asked until now, except for greetings.
    pub(crate) fn seen(&self) -> Vec<String> {
        let state = self.shared.state.lock();
        let seen = state.seen.iter().filter(|name| *name != "greet");
        seen.cloned().collect()
    }

    /// The same, in the order of the alphabet, and forgets it.
    pub(crate) fn take(&self) -> Vec<String> {
        let mut seen = self.seen();
        seen.sort();
        self.shared.state.lock().seen.clear();
        seen
    }

    /// Waits until this was asked.
    pub(crate) fn wait_for(&self, name: &str) {
        let mut state = self.shared.state.lock();
        let is_missing = |state: &mut State| !state.seen.iter().any(|seen| seen == name);
        let bell = &self.shared.bell;
        let waited = bell.wait_while_for(&mut state, is_missing, PATIENCE);
        assert!(
            !waited.timed_out(),
            "{name} was not asked: {:?}",
            state.seen
        );
    }

    /// How many connections were opened.
    pub(crate) fn connections(&self) -> usize {
        self.shared.state.lock().lines.len()
    }

    /// Waits until the other side has closed every connection.
    pub(crate) fn wait_until_left(&self) {
        let until = Instant::now() + PATIENCE;
        let is_open = |reader: &JoinHandle<()>| !reader.is_finished();
        while self.shared.state.lock().readers.iter().any(is_open) {
            assert!(Instant::now() < until, "a connection was left open");
            thread::park_timeout(Duration::from_millis(1));
        }
    }

    /// Closes every connection, as the site does after some idle minutes.
    pub(crate) fn hang_up(&self) {
        for line in &self.shared.state.lock().lines {
            line.shutdown(Shutdown::Both).ok();
        }
    }
}

impl Drop for Site {
    fn drop(&mut self) {
        self.shared.state.lock().is_over = true;
        self.shared.bell.notify_all();
        self.hang_up();
        TcpStream::connect(self.listener.local_addr().unwrap()).ok();
        self.door.take().unwrap().join().unwrap();
        let readers = std::mem::take(&mut self.shared.state.lock().readers);
        for reader in readers {
            reader.join().unwrap();
        }
    }
}

impl Shared {
    fn serve(&self, line: &TcpStream) -> io::Result<()> {
        let mut from = BufReader::new(line);
        while let Some(ask) = read(&mut from)? {
            let mut state = self.state.lock();
            state.seen.push(ask.name.clone());
            self.bell.notify_all();
            let is_held = |state: &mut State| state.held.contains(&ask.name) && !state.is_over;
            self.bell.wait_while(&mut state, is_held);
            drop(state);
            let mut line = line;
            match (self.answer)(&ask) {
                Reply::Json(body) => write!(
                    line,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                )?,
                Reply::Status(code) => {
                    write!(line, "HTTP/1.1 {code} No\r\nContent-Length: 0\r\n\r\n")?;
                }
                Reply::Cut => break,
            }
        }
        line.shutdown(Shutdown::Both)
    }
}

fn read(from: &mut impl io::BufRead) -> io::Result<Option<Ask>> {
    let mut first = String::new();
    if from.read_line(&mut first)? == 0 {
        return Ok(None);
    }
    let (mut length, mut visitor) = (0, None);
    loop {
        let mut line = String::new();
        from.read_line(&mut line)?;
        let Some((name, value)) = line.trim_end().split_once(": ") else {
            break;
        };
        match name.to_ascii_lowercase().as_str() {
            "content-length" => length = value.parse().unwrap(),
            "x-goog-visitor-id" => visitor = Some(value.to_owned()),
            _ => {}
        }
    }
    let mut body = vec![0; length];
    from.read_exact(&mut body)?;
    let body: Value = serde_json::from_slice(&body).unwrap_or_default();

    let client = body["context"]["client"]["clientName"].as_str();
    Ok(Some(Ask {
        name: named(&first, &body),
        visitor,
        client: client.unwrap_or_default().to_owned(),
        is_radio: body["params"] == "wAEB",
    }))
}

fn named(line: &str, body: &Value) -> String {
    let field = |name: &str| body[name].as_str();
    let (kind, about) = if line.contains("/generate_204") {
        return "greet".to_owned();
    } else if let Some(token) = field("continuation") {
        ("more", token)
    } else if let Some(words) = field("input") {
        ("hint", words)
    } else if let Some(words) = field("query") {
        // The letter for the kind is the only one that differs.
        let kind = match field("params") {
            None => "best",
            Some(params) if params.starts_with("EgWKAQII") => "songs",
            Some(params) if params.starts_with("EgWKAQIY") => "albums",
            Some(params) if params.starts_with("EgWKAQIg") => "artists",
            Some(params) if params.starts_with("EgWKAQIQ") => "videos",
            Some(params) if params.starts_with("Eg-KAQwI") => "playlists",
            Some(params) => params,
        };
        (kind, words)
    } else if let Some(id) = field("browseId") {
        ("browse", id)
    } else {
        ("play", field("videoId").or(field("playlistId")).unwrap())
    };
    format!("{kind} {about}")
}

/// One of the real answers in `tests/answers`.
pub(crate) fn real(name: &str) -> String {
    let place = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/answers");
    std::fs::read_to_string(format!("{place}/{name}.json")).unwrap()
}

/// What stands under the search field: likely words, and the best match if it is an artist.
pub(crate) fn hint(words: &[&str], best: Option<(&str, &str)>) -> String {
    let words = words.iter().map(|words| {
        json!({"searchSuggestionRenderer": {
            "navigationEndpoint": {"searchEndpoint": {"query": words}},
        }})
    });
    let best = best.map(|(id, name)| row(id, name));
    let section =
        |rows: Vec<Value>| json!({"searchSuggestionsSectionRenderer": {"contents": rows}});
    let sections = [
        section(words.collect()),
        section(best.into_iter().collect()),
    ];
    json!({"contents": sections}).to_string()
}

/// A row of a list: a song, or what an id with one of the known beginnings stands for.
fn row(id: &str, name: &str) -> Value {
    let runs = |text: &str| json!({"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": text}]}}});
    let mut row = json!({"flexColumns": [runs(name), runs("Somebody")]});
    if ["MPRE", "UC", "VL"].iter().any(|kind| id.starts_with(kind)) {
        row["navigationEndpoint"] = json!({"browseEndpoint": {"browseId": id}});
    } else {
        let plays = json!({"watchEndpoint": {"videoId": id}});
        row["overlay"] = json!({"musicItemThumbnailOverlayRenderer": {"content": {
            "musicPlayButtonRenderer": {"playNavigationEndpoint": plays},
        }}});
    }
    json!({"musicResponsiveListItemRenderer": row})
}

/// The first results of a kind, and what to say for more.
pub(crate) fn list(kind: &str, ids: &[String], next: Option<&str>) -> String {
    let rows: Vec<Value> = ids.iter().map(|id| row(id, id)).collect();
    let heading = match kind {
        "songs" => "Songs",
        "albums" => "Albums",
        "artists" => "Artists",
        "playlists" => "Community playlists",
        other => other,
    };
    let shelf = json!({
        "title": {"runs": [{"text": heading}]},
        "contents": rows,
        "continuations": token(next),
    });
    let sections = json!({"sectionListRenderer": {"contents": [{"musicShelfRenderer": shelf}]}});
    json!({"contents": {"tabbedSearchResultsRenderer": {
        "tabs": [{"tabRenderer": {"content": sections}}],
    }}})
    .to_string()
}

/// Those that follow.
pub(crate) fn more(ids: &[String], next: Option<&str>) -> String {
    let rows: Vec<Value> = ids.iter().map(|id| row(id, id)).collect();
    let shelf = json!({"contents": rows, "continuations": token(next)});
    json!({"continuationContents": {"musicShelfContinuation": shelf}}).to_string()
}

fn token(next: Option<&str>) -> Value {
    let next = next.map(|next| json!({"nextContinuationData": {"continuation": next}}));
    next.into_iter().collect()
}
