//! The person's music server, with a stand-in that speaks what Subsonic and Jellyfin speak.

use std::fs;
use std::io::{BufRead as _, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::Value;
use sung_model::{
    CollectionId, CollectionKind, Command, Edit, Fact, Link, Loadable, LyricsSource, NoticeKind,
    PageBody, PageRequest, Question, SearchFilter, Secret, ServerQuality, Setting, Snapshot,
    Source, Status, Track, View,
};
use sung_net::{Cancel, Client, Limits};

use crate::rig::{PATIENCE, Rig, current, queued, texts, track};

pub(crate) const PASSWORD: &str = "sësame & 1=1";
const BOTH: [Source; 2] = [Source::Subsonic, Source::Jellyfin];

/// On Windows a file belongs to whom its folder belongs to, which lies in the person's own.
pub(crate) fn is_nobody_elses(file: &Path) {
    assert!(file.is_file());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = fs::metadata(file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

pub(crate) struct Server {
    program: Child,
    address: Arc<str>,
    source: Source,
}

impl Server {
    pub(crate) fn start(source: Source) -> Self {
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../sung-server/tests/music.py");
        let kind = if source == Source::Jellyfin {
            "jellyfin"
        } else {
            "subsonic"
        };
        let mut program = std::process::Command::new(sung_process::python())
            .args([script, kind])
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
    fn state(&self, change: &str) -> Value {
        let url = format!("{}/test/state?{change}", self.address);
        let limits = Limits {
            bytes: 1 << 24,
            time: PATIENCE,
        };
        let answer = Client::new("test").get(&url, limits, &Cancel::new());
        serde_json::from_slice(&answer.unwrap()).unwrap()
    }

    #[track_caller]
    fn until(&self, wanted: impl Fn(&Value) -> bool) -> Value {
        let begin = Instant::now();
        loop {
            let state = self.state("");
            if wanted(&state) {
                return state;
            }
            assert!(begin.elapsed() < PATIENCE, "{state}");
            std::thread::park_timeout(Duration::from_millis(10));
        }
    }

    pub(crate) fn sign_in(&self, rig: &Rig, password: Option<&str>) {
        rig.send(Command::ConnectServer {
            source: self.source,
            address: Arc::clone(&self.address),
            user: "ann".into(),
            password: password.map(Secret::new),
        });
    }

    pub(crate) fn browse(&self, view: View) -> PageRequest {
        let source = self.source;
        PageRequest::Browse { source, view }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.program.kill().ok();
        self.program.wait().ok();
    }
}

/// An engine that is signed in, and knows what the server holds.
fn connected(source: Source) -> (Server, Rig) {
    let server = Server::start(source);
    let mut rig = Rig::new();
    server.sign_in(&rig, Some(PASSWORD));
    rig.until(|now| !now.sources.server.folders.is_empty());
    (server, rig)
}

fn body<'a>(now: &'a Snapshot, request: &PageRequest) -> Option<&'a PageBody> {
    match &**now.pages.get(request)? {
        Loadable::Ready(body) => Some(body),
        _ => None,
    }
}

fn is_failed(now: &Snapshot, request: &PageRequest) -> bool {
    let page = now.pages.get(request).map(|page| &**page);
    matches!(page, Some(Loadable::Failed(_)))
}

fn songs(body: &PageBody) -> &[Arc<Track>] {
    match body {
        PageBody::Search(found) => &found.tracks,
        PageBody::Playlist(list) => &list.tracks,
        _ => &[],
    }
}

fn titles(body: Option<&PageBody>) -> Vec<&str> {
    let songs = body.map_or(&[][..], songs);
    songs.iter().map(|song| &*song.title).collect()
}

/// Songs of the server by their titles.
pub(crate) fn found(server: &Server, rig: &mut Rig, wanted: &[&str]) -> Vec<Arc<Track>> {
    let request = server.browse(View::Discover);
    rig.send(Command::Open(request.clone()));
    let now = rig.until(|now| body(now, &request).is_some());
    let all = songs(body(&now, &request).unwrap());
    let song = |title: &&str| all.iter().find(|song| *song.title == **title);
    wanted
        .iter()
        .map(|title| Arc::clone(song(title).unwrap()))
        .collect()
}

/// The files under a directory that hold these bytes.
fn holding(directory: &Path, bytes: &[u8]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(holding(&path, bytes));
            continue;
        }
        let read = match fs::read(&path) {
            // It was only there while something was written.
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            read => read.unwrap(),
        };
        if read.windows(bytes.len()).any(|part| part == bytes) {
            found.push(path);
        }
    }
    found
}

#[test]
fn an_account_is_kept_where_only_the_person_reads_it() {
    for source in BOTH {
        let server = Server::start(source);
        let mut rig = Rig::new();
        assert_eq!(rig.now().sources.server.link, Link::Off);
        server.sign_in(&rig, None);
        rig.until(|now| matches!(now.sources.server.link, Link::Failed(_)));
        server.sign_in(&rig, Some("wrong"));
        let now = rig.until(|now| now.sources.server.link == Link::Refused);
        let view = &now.sources.server;
        // What was typed stays in the fields, and nothing was kept.
        assert_eq!((&view.address, &*view.user), (&server.address, "ann"));
        assert_eq!(
            holding(&rig.home, server.address.as_bytes()),
            Vec::<PathBuf>::new()
        );

        server.sign_in(&rig, Some(PASSWORD));
        let now = rig.until(|now| !now.sources.server.folders.is_empty());
        let view = &now.sources.server;
        assert_eq!(view.link, Link::Ready);
        assert_eq!(view.source, source);
        assert_eq!(view.rates, source == Source::Subsonic);
        assert!(!view.name.is_empty());
        assert_eq!(view.liked.len(), 1);
        let secret = if source == Source::Jellyfin {
            "key-of-ann"
        } else {
            PASSWORD
        };
        assert!(!format!("{now:?} {:?}", rig.engine()).contains(secret));
        let files = holding(&rig.home, secret.as_bytes());
        assert_eq!(files.len(), 1, "{files:?}");
        is_nobody_elses(&files[0]);
        if source == Source::Jellyfin {
            assert_eq!(
                holding(&rig.home, PASSWORD.as_bytes()),
                Vec::<PathBuf>::new()
            );
        }

        // The next start connects by itself, and says from its first moment on what it connects
        // to: a start page on the server has to know that there is one.
        rig.close();
        rig.open();
        let first = Arc::clone(&rig.now().sources);
        assert_ne!(first.server.link, Link::Off);
        assert_eq!(first.server.source, source);
        rig.until(|now| !now.sources.server.playlists.is_empty());
        rig.send(Command::DisconnectServer);
        let now = rig.until(|now| now.sources.server.link == Link::Off);
        assert_eq!(now.sources.server, sung_model::Server::default());
        assert!(!files[0].exists());
        rig.close();
        rig.open();
        assert_eq!(rig.now().sources.server.link, Link::Off);
    }
}

#[test]
fn a_server_works_on_until_another_one_lets_us_in() {
    let (server, mut rig) = connected(Source::Subsonic);
    let other = Server::start(Source::Jellyfin);
    other.sign_in(&rig, Some("wrong"));
    rig.until(|now| now.sources.server.link == Link::Refused);
    let song = found(&server, &mut rig, &["Song 0-0"]).remove(0);
    rig.play_tracks(vec![song]);
    rig.until(|now| now.player.status == Status::Playing);
    // How that one does is not what the fields with the other one are about.
    server.state("away=1");
    let request = server.browse(View::Artists);
    rig.send(Command::Open(request.clone()));
    let now = rig.until(|now| is_failed(now, &request));
    assert_eq!(now.sources.server.link, Link::Refused);
    server.state("away=0");
    // It is the one that is there at the next start.
    rig.close();
    rig.open();
    let now = rig.until(|now| now.sources.server.link == Link::Ready);
    assert_eq!(now.sources.server.address, server.address);

    // Now the other one. The pages of the first are gone, and its songs say why they do not play.
    let request = server.browse(View::Albums);
    rig.send(Command::Open(request.clone()));
    rig.until(|now| body(now, &request).is_some());
    other.sign_in(&rig, Some(PASSWORD));
    rig.until(|now| now.sources.server.source == Source::Jellyfin && is_failed(now, &request));
    let now = rig.until(|now| now.sources.server.link == Link::Ready);
    assert_eq!(now.sources.server.address, other.address);
}

#[test]
fn its_songs_play_and_are_kept() {
    for source in BOTH {
        let (server, mut rig) = connected(source);
        let song = found(&server, &mut rig, &["Song 0-0"]).remove(0);
        rig.play_tracks(vec![Arc::clone(&song)]);
        rig.until_playing(&song.id.0);
        rig.until(|now| now.player.status == Status::Paused);
        // Three seconds, as the server has them.
        let heard = rig.listener.sound().len();
        assert!((143_000..=144_100).contains(&heard), "{heard}");
        let count = |state: &Value| {
            let log = state["log"].as_array().unwrap();
            let is_sound = |one: &&Value| {
                let path = one[1].as_str().unwrap();
                path.contains("/stream")
            };
            log.iter().filter(is_sound).count()
        };
        let asked = |server: &Server| count(&server.state(""));
        let before = asked(&server);
        assert!(before >= 1);
        // Once more from the disk, with nobody there.
        server.state("away=1");
        rig.send(Command::Resume);
        rig.until(|now| now.player.status == Status::Playing);
        rig.until(|now| now.player.status == Status::Paused);
        server.state("away=0");
        assert_eq!(asked(&server), before);

        // Smaller: the one that is here is better, another one is fetched as wanted.
        rig.send(Command::Set(Setting::ServerQuality(ServerQuality::Medium)));
        let other = found(&server, &mut rig, &["Song 0-1"]).remove(0);
        rig.play_tracks(vec![song, Arc::clone(&other)]);
        rig.until_playing(&other.id.0);
        let log = server.state("")["log"].to_string();
        assert!(log.contains("192"), "{log}");
        // Who wants the whole one does not get the small one that is here.
        let before = asked(&server);
        rig.send(Command::Set(Setting::ServerQuality(
            ServerQuality::Original,
        )));
        rig.play_tracks(vec![Arc::clone(&other)]);
        server.until(|state| count(state) > before);
        rig.until_playing(&other.id.0);
        // The one file is where the account is kept.
        let knowing = holding(&rig.home, PASSWORD.as_bytes()).len();
        assert_eq!(knowing, usize::from(source == Source::Subsonic));
    }
}

#[test]
fn a_song_that_is_gone_or_from_elsewhere_says_so() {
    let (server, mut rig) = connected(Source::Subsonic);
    let song = found(&server, &mut rig, &["Song 0-0"]).remove(0);
    rig.send(Command::DisconnectServer);
    rig.play_tracks(vec![song]);
    let now = rig.until(|now| matches!(now.player.status, Status::Failed(_)));
    let said = format!("{:?}", now.player.status);
    assert!(
        said.contains("music server that is not connected"),
        "{said}"
    );
}

#[test]
fn covers_come_from_the_server_and_are_kept_without_its_address() {
    for source in BOTH {
        let (server, mut rig) = connected(source);
        let song = found(&server, &mut rig, &["Song 0-0"]).remove(0);
        let art = song.art.clone().unwrap();
        let bytes = rig.engine().art().bytes(&art, 200, 1 << 20).unwrap();
        // The width, as a PNG says it.
        assert_eq!(bytes[16..20], 226_u32.to_be_bytes());
        server.state("away=1");
        let again = rig.engine().art().bytes(&art, 200, 1 << 20).unwrap();
        assert_eq!(bytes, again);
        // Nobody waits long for the pictures of a server that is away.
        let begin = Instant::now();
        for pixels in [300, 500, 700, 1000] {
            assert!(rig.engine().art().bytes(&art, pixels, 1 << 20).is_err());
        }
        assert!(begin.elapsed() < Duration::from_secs(5));
        server.state("away=0&words=1");
        rig.send(Command::Retry(server.browse(View::Albums)));
        rig.send(Command::Private(true));
        rig.until(|now| now.player.private);
        assert!(rig.engine().art().bytes(&art, 300, 1 << 20).is_err());
    }
}

#[test]
fn a_like_is_seen_at_once_and_goes_back_if_it_is_refused() {
    for source in BOTH {
        let (server, mut rig) = connected(source);
        let liked = server.browse(View::Liked);
        rig.send(Command::Open(liked.clone()));
        rig.until(|now| titles(body(now, &liked)) == ["Song 0-1"]);
        let song = found(&server, &mut rig, &["Song 0-0"]).remove(0);
        // As fast as somebody clicks. The last one counts.
        for on in [true, false, true, false, true] {
            rig.send(Command::Edit(Edit::Like(Arc::clone(&song), on)));
        }
        rig.until(|now| now.likes(&song.id));
        rig.until(|now| body(now, &liked).is_some_and(|body| songs(body).len() == 2));
        let likes = |state: &Value| {
            let log = state["log"].as_array().unwrap().iter();
            let log = log.map(|one| one[1].as_str().unwrap());
            let is_like =
                |path: &&str| path.contains("star.view") || path.contains("FavoriteItems/");
            log.filter(is_like).count()
        };
        let state = server.until(|state| likes(state) == 5);
        assert_eq!(state["liked"][1], "s0-0");
        // It is the server's like, not one of ours.
        assert!(rig.now().library.liked.is_empty());

        server.state("away=1");
        // Two that are both refused leave it as it was before the first.
        rig.send(Command::Edit(Edit::Like(Arc::clone(&song), false)));
        rig.send(Command::Edit(Edit::Like(Arc::clone(&song), true)));
        let now = rig.until(|now| now.notices.len() == 2);
        let said = texts(&now)[0].to_owned();
        assert!(said.starts_with("Could not unlike “Song 0-0”: "), "{said}");
        assert!(now.likes(&song.id));
    }
}

#[test]
fn liking_several_goes_where_each_is_from() {
    let (server, mut rig) = connected(Source::Subsonic);
    let mut both = found(&server, &mut rig, &["Song 0-0", "Song 0-2"]);
    both.push(track("tone-1"));
    rig.send(Command::Edit(Edit::LikeAll(both, true)));
    let now = rig.until(|now| now.notices.len() == 2);
    let mut said = texts(&now);
    said.sort_unstable();
    assert_eq!(said, ["Liked 1 song", "Liked 2 songs"]);
    assert_eq!(server.state("")["liked"].as_array().unwrap().len(), 3);
    assert_eq!(now.library.liked.len(), 1);

    // Where it cannot go on, what was done until then is done.
    let mut stranger = (*track("sub_x")).clone();
    stranger.source = Source::Subsonic;
    let mut some = found(&server, &mut rig, &["Song 0-1", "Song 1-0", "Song 1-1"]);
    let [had, first, last] = [0, 1, 2].map(|at| some[at].id.clone());
    some.insert(2, Arc::new(stranger));
    rig.send(Command::Edit(Edit::LikeAll(some, true)));
    let said = "Could not like 2 songs: it is on a music server that is not connected";
    let now = rig.until(|now| texts(now).contains(&said));
    assert!(now.likes(&had) && now.likes(&first) && !now.likes(&last));
    assert!(!now.sources.server.liked.contains(&stranger_id()));
}

fn stranger_id() -> sung_model::TrackId {
    sung_model::TrackId("sub_x".into())
}

#[test]
fn playlists_are_made_and_changed_there() {
    for source in BOTH {
        let (server, mut rig) = connected(source);
        let lists = server.browse(View::Playlists);
        rig.send(Command::Open(lists.clone()));
        let mut tracks = found(&server, &mut rig, &["Song 0-0", "Song 0-1", "Song 0-2"]);
        let [one, two, three] = [0, 1, 2].map(|at| Arc::clone(&tracks[at]));
        tracks.push(track("tone-1"));
        rig.send(Command::Edit(Edit::CreateServerPlaylist {
            title: "Evening".into(),
            tracks,
        }));
        let named = |now: &Snapshot, title: &str| {
            let mut lists = now.sources.server.playlists.iter();
            let list = lists.find(|list| *list.title == *title);
            list.map(|list| list.id.clone())
        };
        let now = rig.until(|now| named(now, "Evening").is_some() && !now.notices.is_empty());
        let said = "Made “Evening” on the music server. 1 song is not from there";
        assert_eq!(texts(&now), [said]);
        let id = named(&now, "Evening").unwrap();
        // The page with all of them has it too.
        rig.until(|now| match body(now, &lists) {
            Some(PageBody::Search(found)) => found.playlists.iter().any(|list| list.id == id),
            _ => false,
        });
        let page = PageRequest::Collection(id.clone());
        rig.send(Command::Open(page.clone()));
        rig.until(|now| titles(body(now, &page)) == ["Song 0-0", "Song 0-1", "Song 0-2"]);

        // One that is in it already is only added again when somebody wants that.
        rig.send(Command::Edit(Edit::AddToPlaylist {
            id: id.clone(),
            tracks: vec![Arc::clone(&two)],
        }));
        let said = "It is in “Evening” already";
        let now = rig.until(|now| texts(now).contains(&said));
        let notice = now.notices.iter().find(|notice| *notice.text == *said);
        let offer = notice.unwrap().offer.clone().unwrap();
        rig.send(*offer.command);
        rig.until(|now| songs(body(now, &page).unwrap()).len() == 4);

        rig.send(Command::Edit(Edit::MoveInPlaylist {
            id: id.clone(),
            from: 2,
            to: 0,
        }));
        rig.until(|now| {
            titles(body(now, &page)) == ["Song 0-2", "Song 0-0", "Song 0-1", "Song 0-1"]
        });
        rig.send(Command::Edit(Edit::RemoveRows {
            id: id.clone(),
            rows: vec![(0, three.id.clone()), (2, two.id.clone())],
        }));
        rig.until(|now| titles(body(now, &page)) == ["Song 0-0", "Song 0-1"]);
        // Somebody who saw an older list changes nothing.
        rig.send(Command::Edit(Edit::RemoveFromPlaylist {
            id: id.clone(),
            index: 1,
            track: one.id.clone(),
        }));
        rig.until(|now| {
            let mut texts = texts(now).into_iter();
            texts.any(|text| text.starts_with("Could not change “Evening”: the playlist was"))
        });
        assert_eq!(songs(body(&rig.now(), &page).unwrap()).len(), 2);

        rig.send(Command::Edit(Edit::RenamePlaylist {
            id: id.clone(),
            title: "Night".into(),
        }));
        rig.until(|now| named(now, "Night").as_ref() == Some(&id));
        rig.send(Command::Edit(Edit::DeletePlaylist(id.clone())));
        let now = rig.until(|now| named(now, "Night").is_none());
        let now = if is_failed(&now, &page) {
            now
        } else {
            rig.until(|now| is_failed(now, &page))
        };
        let last = now
            .notices
            .iter()
            .find(|notice| *notice.text == *"Deleted “Night”");
        // Nothing here promises to take it back.
        assert!(last.is_some_and(|notice| notice.kind == NoticeKind::Done));
        // None of it is among the person's own.
        assert!(now.library.playlists.is_empty());
    }
}

#[test]
fn a_part_of_the_music_is_chosen_and_stays_chosen() {
    for source in BOTH {
        let (server, mut rig) = connected(source);
        let request = PageRequest::Find {
            source,
            query: "song 64".into(),
            filter: SearchFilter::Songs,
        };
        rig.send(Command::Open(request.clone()));
        rig.until(|now| body(now, &request).is_some_and(|body| !songs(body).is_empty()));
        let folder = Arc::clone(&rig.now().sources.server.folders[0].id);
        rig.send(Command::ChooseServerFolder(Some(Arc::clone(&folder))));
        rig.until(|now| body(now, &request).is_some_and(|body| songs(body).is_empty()));
        rig.close();
        rig.open();
        let now = rig.until(|now| !now.sources.server.folders.is_empty());
        assert_eq!(now.sources.server.folder.as_ref(), Some(&folder));
        rig.send(Command::Open(request.clone()));
        rig.until(|now| body(now, &request).is_some_and(|body| songs(body).is_empty()));
        rig.send(Command::ChooseServerFolder(None));
        rig.until(|now| body(now, &request).is_some_and(|body| !songs(body).is_empty()));
        drop(server);
    }
}

#[test]
fn a_server_that_was_away_is_found_again() {
    for source in BOTH {
        let (server, mut rig) = connected(source);
        server.state("away=1");
        let request = server.browse(View::Artists);
        rig.send(Command::Open(request.clone()));
        rig.until(|now| now.sources.server.link == Link::Absent && is_failed(now, &request));
        server.state("away=0");
        rig.send(Command::Retry(request.clone()));
        rig.until(|now| body(now, &request).is_some());
        rig.until(|now| now.sources.server.link == Link::Ready);
    }
}

/// Sung may start before the network or the server does. Nobody has to press anything then, and what
/// is on screen comes by itself.
#[test]
fn a_server_that_comes_after_the_start_is_found_without_asking() {
    for source in BOTH {
        let (server, mut rig) = connected(source);
        rig.close();
        server.state("away=1");
        rig.open();
        let request = server.browse(View::Artists);
        rig.send(Command::Open(request.clone()));
        rig.until(|now| now.sources.server.link == Link::Absent && is_failed(now, &request));
        server.state("away=0");
        rig.until(|now| body(now, &request).is_some());
        rig.until(|now| !now.sources.server.playlists.is_empty());
        assert_eq!(rig.now().sources.server.link, Link::Ready);
    }
}

#[test]
fn what_is_played_is_told_unless_somebody_does_not_want_that() {
    for source in BOTH {
        let (server, mut rig) = connected(source);
        let songs = found(&server, &mut rig, &["Song 0-0", "Song 0-1"]);
        let reports = |state: &Value| state["reports"].as_array().unwrap().clone();
        rig.listener.set_speed(1);
        rig.play_tracks(vec![Arc::clone(&songs[0]), track("tone-1")]);
        rig.until_playing("tone-1");
        if source == Source::Subsonic {
            let state = server.until(|state| reports(state).len() == 2);
            assert_eq!(state["reports"][0][0], "false");
            assert_eq!(state["reports"][1][0], "true");
            // When it began, in milliseconds.
            assert!(state["reports"][1][2].as_u64() > Some(1_700_000_000_000));
        } else {
            let state = server.until(|state| {
                let reports = reports(state);
                reports.last().is_some_and(|last| last[0] == "Stopped")
            });
            assert_eq!(state["reports"][0][0], "Playing");
            assert_eq!(state["reports"][0][1]["ItemId"], "s0-0");
        }
        let before = reports(&server.state("")).len();
        for quiet in [
            Command::Private(true),
            Command::Set(Setting::ServerReports(false)),
        ] {
            rig.send(quiet);
            rig.play_tracks(vec![Arc::clone(&songs[1])]);
            rig.until_playing(&songs[1].id.0);
            rig.until(|now| now.player.status == Status::Paused);
            rig.send(Command::Private(false));
        }
        rig.close();
        assert_eq!(reports(&server.state("")).len(), before);
    }
}

#[test]
fn closing_tells_what_was_heard_until_then() {
    let (server, mut rig) = connected(Source::Jellyfin);
    let song = found(&server, &mut rig, &["Song 0-0"]).remove(0);
    rig.listener.set_speed(1);
    rig.play_tracks(vec![Arc::clone(&song)]);
    rig.until_playing(&song.id.0);
    // The last click counts as well.
    rig.send(Command::Edit(Edit::Like(song, true)));
    rig.close();
    let state = server.state("");
    let last = state["reports"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(last[0], "Stopped");
    assert_eq!(state["liked"].as_array().unwrap().len(), 2);
}

/// The last click before the window closes, on a server that takes a moment.
#[test]
fn closing_waits_a_moment_for_a_change() {
    let (server, mut rig) = connected(Source::Subsonic);
    let song = found(&server, &mut rig, &["Song 0-0"]).remove(0);
    server.state("slow=0.15");
    rig.send(Command::Edit(Edit::Like(song, true)));
    rig.close();
    let state = server.state("");
    assert_eq!(state["liked"].as_array().unwrap().len(), 2);
    // Nobody waits for one that takes for ever.
    server.state("slow=20");
    rig.open();
    let begin = Instant::now();
    rig.close();
    assert!(begin.elapsed() < Duration::from_secs(2));
}

#[test]
fn its_words_come_first_and_lrclib_has_what_it_has_not() {
    for source in BOTH {
        let (server, mut rig) = connected(source);
        let songs = found(&server, &mut rig, &["Song 0-0"]);
        rig.play_tracks(songs);
        let now = rig.until(|now| matches!(&*now.lyrics, Loadable::Ready(Some(_))));
        let Loadable::Ready(Some(lyrics)) = &*now.lyrics else {
            panic!("no words");
        };
        assert_eq!(lyrics.source, LyricsSource::Server);
        assert_eq!(&*lyrics.lines[0].text, "one");
        assert_eq!(lyrics.lines[0].start, Some(Duration::from_secs(1)));
        assert!(!rig.requests.lock().iter().any(|path| path.contains("Song")));
    }
}

#[test]
fn a_rating_is_kept_there_and_shown() {
    let (server, mut rig) = connected(Source::Subsonic);
    let song = found(&server, &mut rig, &["Song 0-0"]).remove(0);
    let question = Question::Details(song.id.clone());
    rig.send(Command::Ask(question.clone()));
    let rating = |now: &Snapshot| match now.facts.get(&question).map(|answer| &**answer) {
        Some(Loadable::Ready(Fact::Details(details))) => Some(details.rating),
        _ => None,
    };
    let now = rig.until(|now| rating(now).is_some());
    assert_eq!(rating(&now), Some(Some(0)));
    rig.send(Command::Edit(Edit::Rate(song, 4)));
    rig.until(|now| rating(now) == Some(Some(4)));
    assert_eq!(server.state("")["rated"]["s0-0"], 4);
}

#[test]
fn a_queue_goes_there_and_comes_back() {
    let (server, mut rig) = connected(Source::Subsonic);
    rig.send(Command::TakeQueue);
    rig.until(|now| texts(now) == ["There is no queue on the music server"]);
    let mut tracks = found(&server, &mut rig, &["Song 0-0", "Song 0-1"]);
    let ids: Vec<_> = tracks.iter().map(|track| track.id.0.to_string()).collect();
    tracks.insert(1, track("tone-1"));
    rig.play_tracks(tracks);
    rig.until_playing(&ids[0]);
    rig.send(Command::Next);
    rig.send(Command::Next);
    rig.until_playing(&ids[1]);
    rig.send(Command::Pause);
    rig.send(Command::Seek(Duration::from_secs(2)));
    rig.send(Command::SendQueue);
    let said = "Queue saved on the music server. 1 song is not from there";
    rig.until(|now| texts(now).contains(&said));
    assert_eq!(server.state("")["queue"]["position"], 2_000);

    rig.play(&["tone-2"]);
    rig.until_playing("tone-2");
    rig.send(Command::TakeQueue);
    let now = rig.until_playing(&ids[1]);
    assert_eq!(queued(&now), ids);
    assert!(current(&now) == ids[1] && crate::rig::position(&now) >= Duration::from_secs(2));
    // The queue it took the place of is one step back.
    rig.send(Command::Undo);
    rig.until(|now| queued(now) == ["tone-2"]);
}

#[test]
fn groups_of_a_server_play_as_a_whole() {
    let (server, mut rig) = connected(Source::Jellyfin);
    let request = server.browse(View::Playlists);
    rig.send(Command::Open(request.clone()));
    let now = rig.until(|now| body(now, &request).is_some());
    let Some(PageBody::Search(lists)) = body(&now, &request) else {
        panic!("no lists");
    };
    let mine = lists.playlists.iter().find(|list| &*list.title == "Mine");
    let id: CollectionId = mine.unwrap().id.clone();
    assert_eq!(id.kind, CollectionKind::OnlinePlaylist);
    rig.send(Command::PlayCollection { id, shuffle: false });
    let now = rig.until(|now| now.player.status == Status::Playing);
    assert_eq!(now.queue.items.len(), 3);
}
