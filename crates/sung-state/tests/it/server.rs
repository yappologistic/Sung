//! A server with songs and lyrics that behaves as the real ones do, also when they behave badly:
//! it never answers a request for `mute-*`, and stops in the middle of `stall-*`.

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::ops::RangeInclusive;
use std::process::Command;
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde_json::json;
use sung_testkit::Film;

/// Every path that was asked for, in order.
pub(crate) type Requests = Arc<Mutex<Vec<String>>>;

/// Longer than any test waits.
const FOREVER: Duration = Duration::from_secs(60);

/// What is asked for only to open a connection.
const GREETING: &str = "/generate_204";
/// How many connections a search has opened before its covers.
pub(crate) const GREETED: usize = 8;

/// How many greetings came.
pub(crate) fn greetings(seen: &Requests) -> usize {
    seen.lock().iter().filter(|path| *path == GREETING).count()
}

/// Serves until the test process ends.
pub(crate) fn serve() -> (String, Requests) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let requests = Requests::default();
    let seen = Arc::clone(&requests);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let seen = Arc::clone(&seen);
            thread::spawn(move || {
                let mut stream = stream.unwrap();
                // A client that hangs up is part of the game.
                let _ = answer(&mut stream, &seen);
                stream.shutdown(Shutdown::Both).ok();
            });
        }
    });
    (address, requests)
}

fn answer(stream: &mut TcpStream, seen: &Requests) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let lines: Vec<String> = reader
        .by_ref()
        .lines()
        .map_while(Result::ok)
        .take_while(|line| !line.is_empty())
        .collect();
    let Some(path) = lines.first().and_then(|line| line.split(' ').nth(1)) else {
        return Ok(());
    };
    seen.lock().push(path.to_owned());
    if path == GREETING {
        // One that is answered would serve the next greeting too, and the site is further away.
        let begun = Instant::now();
        while greetings(seen) < GREETED && begun.elapsed() < Duration::from_secs(5) {
            thread::sleep(Duration::from_millis(5));
        }
    }
    if path.to_lowercase().contains("mute") {
        thread::sleep(FOREVER);
        return Ok(());
    }
    let has = |header: &str| lines.iter().any(|line| line.eq_ignore_ascii_case(header));
    if path.starts_with("/api/") {
        return lyrics(stream, path);
    }
    if let Some(page) = path.strip_prefix("/shop/") {
        let host = lines.iter().find_map(|line| line.strip_prefix("Host: "));
        let host = host.or_else(|| lines.iter().find_map(|line| line.strip_prefix("host: ")));
        return shop(stream, page, host.unwrap());
    }
    if path.starts_with("/watch") {
        let page = r#"<html>{"VISITOR_DATA":"somebody"}"#;
        return whole(stream, page);
    }
    if path.starts_with("/youtubei/") {
        let lengths = lines.iter().map(|line| line.to_lowercase());
        let mut lengths = lengths
            .filter_map(|line| Some(line.strip_prefix("content-length: ")?.parse().unwrap()));
        let mut question = vec![0; lengths.next().unwrap()];
        // To hang up on what was not read may take the answer away from who asked.
        reader.read_exact(&mut question)?;
        if path.starts_with("/youtubei/v1/search") {
            return whole(stream, &videos());
        }
        let question = String::from_utf8(question).unwrap();
        let (_, name) = question.split_once(r#""videoId":""#).unwrap();
        let (name, _) = name.split_once('"').unwrap();
        let host = lines.iter().find_map(|line| {
            Some(line.split_once(": ")?).filter(|(name, _)| name.eq_ignore_ascii_case("host"))
        });
        let host = host.unwrap().1;
        if name.contains("film") {
            return whole(stream, &pictures(name, host));
        }
        let answer = format!(
            r#"{{"playabilityStatus":{{"status":"OK"}},"videoDetails":{{"videoId":"{name}"}},
            "streamingData":{{"adaptiveFormats":[{{"mimeType":"audio/webm; codecs=\"opus\"",
            "url":"http://{host}/site/{name}.webm"}}]}}}}"#
        );
        return whole(stream, &answer);
    }
    // The first address of this one has stopped working.
    let is_worn = path.contains("film-worn.mp4") && {
        let asked = |path: &&String| path.starts_with("/watch?v=longfilm-worn");
        seen.lock().iter().filter(asked).count() < 2
    };
    let is_known = !is_worn && path.starts_with("/site/") || has("X-Player: yes");
    if path.starts_with("/old/") || !is_known {
        return write!(
            stream,
            "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n"
        );
    }
    let name = path.rsplit('/').next().unwrap_or_default();
    let body: &[u8] = if name.starts_with("noise") && name.ends_with("webm") {
        b"this is not sound, whatever its name says"
    } else if name.ends_with("mp4") {
        &sung_testkit::film().bytes
    } else if name.starts_with("long") {
        song(30)
    } else if name.starts_with("fades") {
        fading()
    } else {
        song(3)
    };
    let range = lines.iter().find_map(|line| {
        line.to_lowercase()
            .strip_prefix("range: bytes=")
            .map(str::to_owned)
    });
    let (from, to) = range
        .as_deref()
        .and_then(|range| range.split_once('-'))
        .map(|(from, to)| (from.parse().unwrap(), to.parse().unwrap_or(usize::MAX)))
        .unwrap();
    let to = body.len().min(to.saturating_add(1));
    write!(
        stream,
        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {from}-{}/{}\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n",
        to - 1,
        body.len(),
        to - from
    )?;
    if name.starts_with("stall") {
        stream.write_all(&body[from..to.min(from + 5000)])?;
        thread::sleep(FOREVER);
        return Ok(());
    }
    stream.write_all(&body[from..to])
}

/// An answer that is all there is on this connection.
fn whole(stream: &mut TcpStream, body: &str) -> std::io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// lrclib.net, which knows one song, and by a search two sets of words for it, and the time of each
/// word for others.
fn lyrics(stream: &mut TcpStream, path: &str) -> std::io::Result<()> {
    let known = path.starts_with("/api/get") && path.contains("track_name=Lrc");
    let (status, body) = if known {
        let body = r#"{"trackName":"Lrc-1","artistName":"Tester","duration":3,
            "instrumental":false,"plainLyrics":"one","syncedLyrics":"[00:01.00]one"}"#;
        ("200 OK", body)
    } else if path.starts_with("/api/get") {
        ("404 Not Found", "{}")
    } else if path.contains("track_name=Lrc-1&") {
        let body = r#"[{"trackName":"Lrc-1","artistName":"Tester","duration":3,
            "instrumental":false,"plainLyrics":null,"syncedLyrics":"[00:01.00]one"},
            {"trackName":"Lrc-1","artistName":"Tester","duration":3,"instrumental":false,
            "plainLyrics":null,"syncedLyrics":"[00:02.00]<00:02.00>Да <00:02.50>нет"}]"#;
        ("200 OK", body)
    } else if path.contains("track_name=Timed") && !path.contains("Timed-none") {
        // A time for each word, of the catalogue's words or of others.
        let body = if path.contains("Timed-1&") {
            r#"[{"trackName":"Timed-1","artistName":"Tester","duration":3,"hasWordSync":true,
            "lyricsfile":"lines:\n- text: one two\n  start_ms: 1100\n  words:\n  - text: one\n    start_ms: 1100\n  - text: ' two'\n    start_ms: 1500\n"}]"#
        } else {
            r#"[{"trackName":"Timed-other","artistName":"Tester","duration":3,"hasWordSync":true,
            "lyricsfile":"lines:\n- text: a b\n  start_ms: 1100\n  words:\n  - text: a\n    start_ms: 1100\n  - text: ' b'\n    start_ms: 1500\n"}]"#
        };
        ("200 OK", body)
    } else {
        ("200 OK", "[]")
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// The shop with the covers of albums. It has every song by Tester whose name begins with
/// "Film", each on an album of its own, and the album of the first has a film. It has the songs
/// whose names begin with "Scene" too, and no film for them.
fn shop(stream: &mut TcpStream, page: &str, host: &str) -> std::io::Result<()> {
    let body = if let Some(question) = page.strip_prefix("search?term=Tester%20") {
        let words = question.split('&').next().unwrap().replace("%20", "-");
        let number = u32::from(!words.starts_with("film-1"));
        let is_known = words.starts_with("film") || words.starts_with("scene");
        let song = format!(
            r#"{{"trackName":"{words}","artistName":"Tester","collectionName":"Album",
            "collectionId":{number},"trackTimeMillis":3000,"artworkUrl100":
            "https://is1-ssl.mzstatic.com/image/thumb/{words}.jpg/100x100bb.jpg"}}"#
        );
        let songs = if is_known { &*song } else { "" };
        format!(r#"{{"results":[{songs}]}}"#).into_bytes()
    } else if page == "us/album/0" {
        format!(
            r#"<script id="serialized-server-data">{{"data":[{{"data":{{"sections":[{{"items":[{{
            "id":"album-detail-header - 0","title":"Album","subtitleLinks":[{{"title":"Tester"}}],
            "videoArtwork":{{"dictionary":{{"motionDetailSquare":{{"video":
            "http://{host}/shop/films/all.m3u8"}}}}}}}}]}}]}}}}]}}</script>"#
        )
        .into_bytes()
    } else if page == "films/all.m3u8" {
        b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=900000,CODECS=\"avc1\",RESOLUTION=128x128\none.m3u8"
            .to_vec()
    } else if page == "films/one.m3u8" {
        b"#EXTM3U\n#EXTINF:1,\none.mp4\n#EXT-X-ENDLIST".to_vec()
    } else if page == "films/one.mp4" {
        film().to_vec()
    } else {
        return write!(
            stream,
            "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n"
        );
    };
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(&body)
}

/// A second of moving stripes, 128 pixels a side.
pub(crate) fn film() -> &'static [u8] {
    static FILM: OnceLock<Vec<u8>> = OnceLock::new();
    FILM.get_or_init(|| {
        let output = Command::new("ffmpeg")
            .args(["-nostdin", "-v", "error", "-f", "lavfi"])
            .args(["-i", "testsrc=size=128x128:rate=20:duration=1"])
            .args([
                "-pix_fmt",
                "yuv420p",
                "-movflags",
                "frag_keyframe+empty_moov",
            ])
            .args(["-f", "mp4", "-"])
            .output()
            .unwrap();
        assert!(output.status.success());
        output.stdout
    })
}

/// The same noise for eight seconds, of which the first and the last are silent, and the three
/// before that fade by 20 dB each.
fn fading() -> &'static [u8] {
    static SONG: OnceLock<Vec<u8>> = OnceLock::new();
    SONG.get_or_init(|| {
        let source = "anoisesrc=color=pink:amplitude=0.5:r=48000:d=8:seed=1,\
                      volume='if(lt(t,1)+gt(t,7),0,pow(10,-max(t-4,0)))':eval=frame";
        let args = ["-nostdin", "-v", "error", "-f", "lavfi", "-i", source];
        let output = Command::new("ffmpeg")
            .args(args)
            .args(["-ac", "2", "-c:a", "libopus", "-f", "webm", "-"])
            .output()
            .unwrap();
        assert!(output.status.success());
        output.stdout
    })
}

/// Pink noise of 3 or 30 seconds, in the format most songs come in. Never silent for a
/// millisecond.
pub(crate) fn song(seconds: u64) -> &'static [u8] {
    static SHORT: OnceLock<Vec<u8>> = OnceLock::new();
    static LONG: OnceLock<Vec<u8>> = OnceLock::new();
    let cell = if seconds == 3 { &SHORT } else { &LONG };
    cell.get_or_init(|| {
        let source = format!("anoisesrc=color=pink:amplitude=0.5:r=48000:d={seconds}:seed=1");
        let args = ["-nostdin", "-v", "error", "-f", "lavfi", "-i", &source];
        let output = Command::new("ffmpeg")
            .args(args)
            .args(["-ac", "2", "-c:a", "libopus", "-f", "webm", "-"])
            .output()
            .unwrap();
        assert!(output.status.success());
        output.stdout
    })
}

/// What a search for videos finds, whatever the words are.
fn videos() -> String {
    let rows = [
        ("Longsong (Official Video)", "longfilm", "0:30"),
        ("Longcut", "longfilm", "0:50"),
        ("Longgone", "longfilm-gone", "0:30"),
        ("Longother", "longfilm-other", "0:30"),
        ("Longworn", "longfilm-worn", "0:30"),
    ];
    let row = |(title, id, long): (&str, &str, &str)| {
        json!({"musicResponsiveListItemRenderer": {
            "overlay": {"musicItemThumbnailOverlayRenderer": {"content": {"musicPlayButtonRenderer": {
                "playNavigationEndpoint": {"watchEndpoint": {
                    "videoId": id,
                    "watchEndpointMusicSupportedConfigs": {"watchEndpointMusicConfig": {
                        "musicVideoType": "MUSIC_VIDEO_TYPE_OMV",
                    }},
                }},
            }}}},
            "flexColumns": [
                {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": title}]}}},
                {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [
                    {"text": "Tester", "navigationEndpoint": {"browseEndpoint": {"browseId": "UCtester"}}},
                    {"text": " \u{2022} "}, {"text": "2M views"}, {"text": " \u{2022} "}, {"text": long},
                ]}}},
            ],
        }})
    };
    json!({"contents": {"tabbedSearchResultsRenderer": {"tabs": [{"tabRenderer": {"content": {
        "sectionListRenderer": {"contents": [{"musicShelfRenderer": {
            "title": {"runs": [{"text": "Videos"}]},
            "contents": rows.map(row),
        }}]},
    }}}]}}})
    .to_string()
}

/// What is told about a video: its sound, and its pictures. One that is `gone` has none, and one
/// of another kind says in the end that it is longer than was said.
fn pictures(name: &str, host: &str) -> String {
    let range = |bytes: &RangeInclusive<u64>| json!({"start": bytes.start().to_string(), "end": bytes.end().to_string()});
    let (seconds, film) = (
        if name.ends_with("other") { "33" } else { "30" },
        sung_testkit::film(),
    );
    let mut offers = vec![json!({
        "mimeType": "audio/webm; codecs=\"opus\"", "url": format!("http://{host}/site/{name}.webm"),
    })];
    if !name.ends_with("gone") {
        offers.push(json!({
            "mimeType": "video/mp4; codecs=\"avc1.4D401F\"",
            "url": format!("http://{host}/site/{name}.mp4"),
            "width": Film::WIDTH, "height": Film::HEIGHT, "fps": Film::RATE,
            "initRange": range(&film.head), "indexRange": range(&film.index),
        }));
    }
    json!({
        "playabilityStatus": {"status": "OK"},
        "videoDetails": {"videoId": name, "lengthSeconds": seconds},
        "streamingData": {"adaptiveFormats": offers},
    })
    .to_string()
}
