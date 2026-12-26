//! A server in a program of its own, and a connection to it.

use std::io::{BufRead as _, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde_json::Value;
use sung_model::{Link, PageBody, PageRequest, SearchResults, Secret, Source, Track, View};
use sung_net::{Cancel, Client, Limits};
use sung_server::{Account, Answer, Connection, Key, Trouble};

/// Longer than anything here takes, also on a busy machine.
pub(crate) const PATIENCE: Duration = Duration::from_secs(20);
pub(crate) const PASSWORD: &str = "sësame & 1=1";
pub(crate) const BOTH: [Source; 2] = [Source::Subsonic, Source::Jellyfin];

/// The program that plays a server.
pub(crate) struct Server {
    program: Child,
    pub(crate) address: Arc<str>,
    pub(crate) source: Source,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.program.kill().ok();
        self.program.wait().ok();
    }
}

impl Server {
    pub(crate) fn start(source: Source, more: &[&str]) -> Self {
        let kind = if source == Source::Jellyfin {
            "jellyfin"
        } else {
            "subsonic"
        };
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/music.py");
        let mut program = Command::new("python3")
            .args([script, kind])
            .args(more)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut port = String::new();
        let mut output = BufReader::new(program.stdout.take().unwrap());
        output.read_line(&mut port).unwrap();
        let address = format!("http://127.0.0.1:{}", port.trim()).into();
        Self {
            program,
            address,
            source,
        }
    }

    /// What it holds and has heard, after a change like `away=1`.
    pub(crate) fn state(&self, change: &str) -> Value {
        let url = format!("{}/test/state?{change}", self.address);
        let limits = Limits {
            bytes: 1 << 24,
            time: PATIENCE,
        };
        let answer = Client::new("test").get(&url, limits, &Cancel::new());
        serde_json::from_slice(&answer.unwrap()).unwrap()
    }

    pub(crate) fn account(&self) -> Account {
        Account {
            source: self.source,
            address: Arc::clone(&self.address),
            user: "ann".into(),
            key: Key::Password(Secret::new(PASSWORD)),
            device: "".into(),
        }
    }

    /// Everything that was asked, as one text.
    pub(crate) fn log(&self) -> String {
        self.state("")["log"].to_string()
    }
}

/// Somebody who has signed in.
pub(crate) struct Rig {
    pub(crate) server: Server,
    pub(crate) connection: Connection,
    pub(crate) links: Arc<Mutex<Vec<Link>>>,
    pub(crate) cancel: Cancel,
}

impl Rig {
    pub(crate) fn new(source: Source) -> Self {
        Self::with(Server::start(source, &[]))
    }

    pub(crate) fn with(server: Server) -> Self {
        let links = Arc::<Mutex<Vec<Link>>>::default();
        let heard = Arc::clone(&links);
        let tell = move |link| heard.lock().push(link);
        let connection = Connection::new(Client::new("test"), tell);
        let cancel = Cancel::new();
        let account = connection.sign_in(server.account(), &cancel).unwrap();
        connection.set(Some(account));
        Self {
            server,
            connection,
            links,
            cancel,
        }
    }

    pub(crate) fn page(
        &self,
        request: &PageRequest,
        next: Option<&str>,
        folder: Option<&str>,
    ) -> Result<Answer, Trouble> {
        self.connection.page(request, next, folder, &self.cancel)
    }

    /// A view from the start, all of the music.
    pub(crate) fn view(&self, view: View) -> SearchResults {
        let request = self.request(view);
        found(self.page(&request, None, None).unwrap())
    }

    pub(crate) fn request(&self, view: View) -> PageRequest {
        PageRequest::Browse {
            source: self.server.source,
            view,
        }
    }

    /// The song with this title.
    pub(crate) fn song(&self, title: &str) -> Arc<Track> {
        let all = self.view(View::Discover).tracks;
        let song = all.iter().find(|track| &*track.title == title);
        Arc::clone(song.unwrap())
    }

    /// The titles of the songs of a playlist of the server.
    pub(crate) fn list(&self, name: &str) -> Vec<String> {
        let songs = self.server.state("")["lists"][name]["songs"].clone();
        serde_json::from_value(songs).unwrap()
    }
}

pub(crate) fn found(answer: Answer) -> SearchResults {
    match answer.body {
        PageBody::Search(found) => found,
        other => panic!("{other:?}"),
    }
}

pub(crate) fn titles(tracks: &[Arc<Track>]) -> Vec<&str> {
    tracks.iter().map(|track| &*track.title).collect()
}

/// Waits until this is so.
#[track_caller]
pub(crate) fn until(wanted: impl Fn() -> bool) {
    let begin = Instant::now();
    while !wanted() {
        assert!(begin.elapsed() < PATIENCE, "never came");
        std::thread::sleep(Duration::from_millis(5));
    }
}
