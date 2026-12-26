//! Pages whose answers come in parts, from a site that says each of them when it is told to.

use std::collections::HashSet;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;

use parking_lot::{Condvar, Mutex};
use serde_json::{Value, json};
use sung_model::{
    CollectionId, CollectionKind, Command, Loadable, More, PageBody, PageRequest, SearchFilter,
    SearchResults, Snapshot,
};

use crate::rig::{PATIENCE, Rig, queued};

/// What the site has not said yet, by a word of the question.
#[derive(Default)]
struct Held {
    words: Mutex<HashSet<&'static str>>,
    bell: Condvar,
}

impl Held {
    fn hold(&self, word: &'static str) {
        self.words.lock().insert(word);
    }

    fn let_go(&self, word: &'static str) {
        self.words.lock().remove(word);
        self.bell.notify_all();
    }
}

/// A site with one artist, who is the best match for everything, and four lists of a row each.
fn site() -> (String, Arc<Held>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let held = Arc::new(Held::default());
    let of = Arc::clone(&held);
    thread::spawn(move || {
        for line in listener.incoming() {
            let of = Arc::clone(&of);
            thread::spawn(move || serve(&line.unwrap(), &of));
        }
    });
    (address, held)
}

fn serve(mut line: &TcpStream, held: &Held) {
    let mut from = BufReader::new(line);
    loop {
        let mut length = 0;
        loop {
            let mut header = String::new();
            // Whoever asks may hang up, which is part of the game.
            if !matches!(from.read_line(&mut header), Ok(1..)) {
                return;
            }
            if let Some(value) = header.to_lowercase().strip_prefix("content-length: ") {
                length = value.trim().parse().unwrap();
            }
            if header.trim().is_empty() {
                break;
            }
        }
        let mut body = vec![0; length];
        from.read_exact(&mut body).unwrap();
        let body: Value = serde_json::from_slice(&body).unwrap_or_default();
        let word = word(&body);
        let mut words = held.words.lock();
        held.bell
            .wait_while_for(&mut words, |words| words.contains(word), PATIENCE);
        drop(words);
        let answer = answer(word).to_string();
        let head = "HTTP/1.1 200 OK\r\nContent-Length:";
        if write!(line, "{head} {}\r\n\r\n{answer}", answer.len()).is_err() {
            return;
        }
    }
}

/// What a question is about.
fn word(body: &Value) -> &'static str {
    let params = body["params"].as_str().unwrap_or_default();
    match body["browseId"].as_str() {
        Some("VLlong") => "long",
        Some(_) => "artist",
        None if body["input"].is_string() => "hint",
        None if params.starts_with("EgWKAQII") => "Songs",
        None if params.starts_with("EgWKAQIY") => "Albums",
        None if params.starts_with("EgWKAQIg") => "Artists",
        None => "playlists",
    }
}

fn row(id: &str) -> Value {
    let text = json!({"text": {"runs": [{"text": id}]}});
    let plays = json!({"playNavigationEndpoint": {"watchEndpoint": {"videoId": id}}});
    let mut row = json!({"flexColumns": [{"musicResponsiveListItemFlexColumnRenderer": text}]});
    if id.starts_with("tone") {
        row["overlay"] = json!({"musicItemThumbnailOverlayRenderer": {"content": {
            "musicPlayButtonRenderer": plays,
        }}});
    } else {
        row["navigationEndpoint"] = json!({"browseEndpoint": {"browseId": id}});
    }
    json!({"musicResponsiveListItemRenderer": row})
}

fn tab(sections: &Value) -> Value {
    json!([{"tabRenderer": {"content": {"sectionListRenderer": {"contents": sections}}}}])
}

fn answer(word: &str) -> Value {
    let title = |text: &str| json!({"runs": [{"text": text}]});
    match word {
        "hint" => json!({"contents": [
            {"searchSuggestionsSectionRenderer": {"contents": [row("UCone")]}},
        ]}),
        "artist" => {
            let long = json!({"browseEndpoint": {"browseId": "VLlong"}});
            let shelf = json!({
                "title": {"runs": [{"text": "Songs", "navigationEndpoint": long}]},
                "contents": [row("tone-2")],
            });
            json!({
                "header": {"musicImmersiveHeaderRenderer": {"title": title("One")}},
                "contents": {"singleColumnBrowseResultsRenderer": {
                    "tabs": tab(&json!([{"musicShelfRenderer": shelf}])),
                }},
            })
        }
        "long" => {
            let head = json!([{"musicResponsiveHeaderRenderer": {"title": title("All")}}]);
            let rows = [row("tone-1"), row("tone-2"), row("tone-3")];
            let list = json!([{"musicPlaylistShelfRenderer": {"contents": rows}}]);
            json!({"contents": {"twoColumnBrowseResultsRenderer": {
                "tabs": tab(&head),
                "secondaryContents": {"sectionListRenderer": {"contents": list}},
            }}})
        }
        kind => {
            let id = match kind {
                "Songs" => "tone-1",
                "Albums" => "MPREone",
                "Artists" => "UCone",
                _ => "VLone",
            };
            let shelf = json!({"title": title(kind), "contents": [row(id)]});
            json!({"contents": {"tabbedSearchResultsRenderer": {
                "tabs": tab(&json!([{"musicShelfRenderer": shelf}])),
            }}})
        }
    }
}

fn open() -> (Rig, Arc<Held>) {
    let (address, held) = site();
    let mut rig = Rig::new();
    rig.open_with(|parts| parts.site = Some(address));
    (rig, held)
}

fn everything() -> PageRequest {
    PageRequest::Search {
        query: "one".into(),
        filter: SearchFilter::All,
    }
}

fn results<'a>(now: &'a Snapshot, request: &PageRequest) -> Option<&'a SearchResults> {
    match now.page(request) {
        Some(Loadable::Ready(PageBody::Search(found))) => Some(found),
        _ => None,
    }
}

fn one() -> CollectionId {
    CollectionId {
        kind: CollectionKind::Artist,
        id: "UCone".into(),
    }
}

#[test]
fn a_search_is_shown_while_it_fills_and_kept_only_when_it_is_whole() {
    let (mut rig, held) = open();
    held.hold("Songs");
    let request = everything();
    let is = |now: &Snapshot, more| results(now, &request).is_some_and(|found| found.more == more);
    rig.send(Command::Open(request.clone()));
    let now = rig.until(|now| is(now, More::Coming));
    let found = results(&now, &request).unwrap();
    assert!(found.top.is_some() && found.tracks.is_empty() && found.albums.is_empty());
    // Closed like this, it is begun again when it is opened, and becomes whole.
    rig.send(Command::Close(request.clone()));
    rig.until(|now| now.pages.is_empty());
    rig.send(Command::Open(request.clone()));
    let now = rig.until(|now| !now.pages.is_empty());
    assert!(!is(&now, More::End));
    held.let_go("Songs");
    let now = rig.until(|now| is(now, More::End));
    let found = results(&now, &request).unwrap();
    assert_eq!((found.tracks.len(), found.playlists.len()), (1, 1));
    // Closed when it is whole, it is there at once.
    rig.send(Command::Close(request.clone()));
    rig.until(|now| now.pages.is_empty());
    rig.send(Command::Open(request.clone()));
    let now = rig.until(|now| !now.pages.is_empty());
    assert!(is(&now, More::End));
}

#[test]
fn an_artist_is_played_with_all_the_songs() {
    let (mut rig, held) = open();
    held.hold("long");
    rig.send(Command::PlayCollection {
        id: one(),
        shuffle: false,
    });
    // The first part of the page has one song, which is not what was asked to be played.
    let request = PageRequest::Collection(one());
    rig.send(Command::Open(request.clone()));
    rig.until(|now| matches!(now.page(&request), Some(Loadable::Ready(_))));
    assert!(rig.now().queue.items.is_empty());
    held.let_go("long");
    let now = rig.until_playing("tone-2");
    assert_eq!(queued(&now), ["tone-2", "tone-1", "tone-3"]);
}

#[test]
fn a_whole_page_does_not_become_a_part_of_itself() {
    let (mut rig, held) = open();
    let request = PageRequest::Collection(one());
    let songs = |now: &Snapshot| match now.page(&request) {
        Some(Loadable::Ready(PageBody::Artist(artist))) => artist.popular.len(),
        _ => 0,
    };
    rig.send(Command::Open(request.clone()));
    rig.until(|now| songs(now) == 3);
    // Asked for again, it is there with fewer songs first. Another page shows that it was read.
    held.hold("long");
    rig.send(Command::Retry(request.clone()));
    let other = everything();
    rig.send(Command::Open(other.clone()));
    let now = rig.until(|now| results(now, &other).is_some_and(|found| found.more == More::End));
    assert_eq!(songs(&now), 3);
}
