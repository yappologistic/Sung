use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use sung_lyrics::Lrclib;
use sung_model::{AlbumRef, ArtistRef, Source, Track, TrackId};
use sung_net::{Cancel, Client};

/// A site that gives these answers in turn, and the paths it was asked for.
fn site(answers: Vec<(&'static str, String)>) -> (Lrclib, Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (asked, paths) = channel();
    std::thread::spawn(move || {
        for (status, body) in answers {
            let (mut stream, _) = listener.accept().unwrap();
            let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
            let _ = asked.send(lines.next().unwrap().unwrap());
            while !lines.next().unwrap().unwrap().is_empty() {}
            let length = body.len();
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
            )
            .unwrap();
        }
    });
    let site = Lrclib::at(Client::new("test"), &format!("http://{address}/"));
    (site, paths)
}

fn song(title: &str, artist: &str) -> Track {
    Track {
        id: TrackId("x".into()),
        source: Source::YouTube,
        remote: "x".into(),
        title: title.into(),
        artists: vec![ArtistRef {
            name: artist.into(),
            id: None,
        }],
        album: Some(AlbumRef {
            title: "One & Two".into(),
            id: None,
        }),
        duration: Some(Duration::from_secs(200)),
        art: None,
        explicit: false,
    }
}

fn entry(title: &str, artist: &str, seconds: u32, synced: Option<&str>) -> String {
    let synced = synced.map_or("null".into(), |words| format!("\"{words}\""));
    format!(
        r#"{{"id":1,"trackName":"{title}","artistName":"{artist}","albumName":"x",
        "duration":{seconds}.0,"instrumental":false,"plainLyrics":"plain","syncedLyrics":{synced}}}"#
    )
}

#[test]
fn an_exact_answer_is_used_and_names_are_encoded() {
    let answer = entry("don't", "ANN", 201, Some("[00:01.00]la"));
    let (site, paths) = site(vec![("200 OK", answer)]);
    let lyrics = site
        .find(&song("Don’t", "Ann"), &Cancel::new())
        .unwrap()
        .unwrap();
    assert!(lyrics.timed());
    assert_eq!(&*lyrics.lines[0].text, "la");
    let asked = paths.recv().unwrap();
    assert!(
        asked.starts_with(
            "GET /api/get?track_name=Don%E2%80%99t&artist_name=Ann&duration=200&album_name=One%20%26%20Two "
        ),
        "{asked}"
    );
}

#[test]
fn a_search_finds_the_bare_names_but_only_the_same_recording() {
    let found = format!(
        "[{},{},{},{}]",
        entry("Song", "Ann", 260, Some("[00:01.00]long version")),
        entry("Song", "Someone", 200, Some("[00:01.00]another artist")),
        entry("Song", "Ann", 200, None),
        entry("Song", "Ann feat. Bob", 202, Some("[00:01.00]this one")),
    );
    let (site, paths) = site(vec![("404 Not Found", "{}".into()), ("200 OK", found)]);
    let track = song("Song (feat. Bob)", "Ann, Bob");
    let lyrics = site.find(&track, &Cancel::new()).unwrap().unwrap();
    assert_eq!(&*lyrics.lines[0].text, "this one");
    paths.recv().unwrap();
    let asked = paths.recv().unwrap();
    assert!(
        asked.starts_with("GET /api/search?track_name=Song&artist_name=Ann "),
        "{asked}"
    );
}

#[test]
fn an_entry_that_makes_no_sense_costs_only_itself() {
    let good = entry("Song", "Ann", 200, Some("[00:01.00]la"));
    let found = format!(r#"[{{"trackName":"Song","artistName":"Ann","duration":null}},7,{good}]"#);
    let (site, _paths) = site(vec![("404 Not Found", "{}".into()), ("200 OK", found)]);
    let lyrics = site.find(&song("Song", "Ann"), &Cancel::new()).unwrap();
    assert!(lyrics.is_some());
}

#[test]
fn a_live_version_is_not_the_song() {
    let found = format!(
        "[{}]",
        entry("Song (Live)", "Ann", 200, Some("[00:01.00]la"))
    );
    let (site, _paths) = site(vec![("404 Not Found", "{}".into()), ("200 OK", found)]);
    assert_eq!(
        site.find(&song("Song", "Ann"), &Cancel::new()).unwrap(),
        None
    );
}

#[test]
fn a_site_that_asks_for_quiet_is_left_alone() {
    // One answer only: a second request would fail to connect and show as an error.
    let (site, paths) = site(vec![(
        "429 Too Many Requests\r\nRetry-After: 60",
        String::new(),
    )]);
    let track = song("Song", "Ann");
    assert!(site.find(&track, &Cancel::new()).is_err());
    assert_eq!(site.find(&track, &Cancel::new()).unwrap(), None);
    assert_eq!(paths.iter().count(), 1);
}

#[test]
fn a_song_without_a_length_is_not_asked_for() {
    let (site, paths) = site(Vec::new());
    let track = Track {
        duration: None,
        ..song("Song", "Ann")
    };
    assert_eq!(site.find(&track, &Cancel::new()).unwrap(), None);
    assert_eq!(paths.iter().count(), 0);
}

#[test]
fn others_are_all_there_are_the_likeliest_first() {
    let long = entry("Song", "A", 260, Some("[00:01.00]long"));
    let plain = entry("Song", "A", 200, None);
    let timed = entry("Song (Radio)", "A & B", 201, Some("[00:01.00]timed"));
    let by_word = entry(
        "Song",
        "A",
        202,
        Some("[00:01.00]<00:01.00>by <00:02.00>word"),
    );
    // The same words on another album are there once, and what has no length is left out.
    let list = format!("[{long},{plain},{timed},{timed},{{\"id\":2}},{by_word}]");
    let (site, paths) = site(vec![("200 OK", list)]);
    let song = song("Song (feat. B)", "A, B");
    let others = site.others(&song, &Cancel::new()).unwrap();
    let said: Vec<&str> = others.iter().map(|other| &*other.lines[0].text).collect();
    assert_eq!(said, ["by word", "timed", "plain", "long"]);
    assert_eq!(&*others[1].title, "Song (Radio)");
    assert_eq!(others[1].length, Duration::from_secs(201));
    assert_eq!(&*others[1].text, "[00:01.00]timed");
    let asked = paths.recv().unwrap();
    assert!(asked.contains("track_name=Song&artist_name=A "), "{asked}");
}

/// The site has a time for each word in a form of its own, beside the words with a time per line.
#[test]
fn a_time_for_each_word_is_taken_where_the_site_has_one() {
    let file = "lines:\\n- text: one two\\n  start_ms: 1000\\n  end_ms: 3000\\n  words:\\n\
                \x20 - text: 'one '\\n    start_ms: 1000\\n  - text: two\\n    start_ms: 1500\\n";
    let rough = entry("Song", "A", 200, Some("[00:01.00]one two"));
    let fine = rough.replace("202.0", "201.0").replacen(
        "\"instrumental\"",
        &format!("\"hasWordSync\":true,\"lyricsfile\":\"{file}\",\"instrumental\""),
        1,
    );
    let (site, _paths) = site(vec![
        ("404 Not Found", String::new()),
        ("200 OK", format!("[{rough},{fine}]")),
    ]);
    let found = site
        .find(&song("Song", "A"), &Cancel::new())
        .unwrap()
        .unwrap();
    let beats: Vec<(u128, usize)> = found.lines[0]
        .beats
        .iter()
        .map(|beat| (beat.start.as_millis(), beat.end))
        .collect();
    assert_eq!(beats, [(1000, 4), (1500, 7)]);
    assert_eq!(found.lines[0].beats[1].stop, Some(Duration::from_secs(3)));
}

#[test]
fn others_are_none_for_a_song_nobody_sings() {
    let (site, paths) = site(Vec::new());
    let mut song = song("Song", "A");
    song.artists.clear();
    assert_eq!(site.others(&song, &Cancel::new()).unwrap(), []);
    assert!(paths.try_recv().is_err(), "nobody is asked");
}

/// Only words with a time for each are of use to who has the others already. The site is asked no
/// more often than it wants, whichever of the two is asked for.
#[test]
fn finer_times_are_asked_for_as_considerately_as_words() {
    let rough = entry("Song", "A", 200, Some("[00:01.00]one two"));
    let (site, paths) = site(vec![
        ("200 OK", rough.clone()),
        ("200 OK", format!("[{rough}]")),
        ("429 Too Many Requests\r\nRetry-After: 60", String::new()),
    ]);
    let track = song("Song", "A");
    let ask = || site.find_by_word(&track, &Cancel::new());
    assert_eq!(ask().unwrap(), None, "it has none");
    assert!(ask().is_err(), "it asks for quiet");
    assert_eq!(ask().unwrap(), None);
    assert_eq!(site.find(&track, &Cancel::new()).unwrap(), None);
    assert_eq!(paths.try_iter().count(), 3);
}
