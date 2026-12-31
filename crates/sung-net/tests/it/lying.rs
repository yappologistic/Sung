//! Servers, proxies and redirects that are not what one hopes for.

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::process::Command;
use std::thread;
use std::time::Duration;

use sung_net::{Cancel, Client, Download, Error, Limits, Method, Question};
use sung_testkit::Dice;

use crate::client::{body, fetch};
use crate::server::{Request, part, read, serve, status, whole};

const LIMITS: Limits = Limits {
    bytes: 1000,
    time: Duration::from_secs(5),
};

/// Answers in one of the ways servers go wrong, or as it should.
fn misbehave(kind: usize, song: &[u8], request: &Request, stream: &mut TcpStream) {
    let (from, to) = request.range().unwrap();
    let to = to.min(song.len() - 1);
    let mut say = |range: &str, bytes: &[u8]| {
        let head = format!(
            "HTTP/1.1 206 Partial Content\r\nContent-Range: {range}\r\nContent-Length: {}\r\n\
             Connection: close\r\n\r\n",
            bytes.len()
        );
        stream.write_all(head.as_bytes()).ok();
        stream.write_all(bytes).ok();
    };
    let (long, piece) = (song.len(), song.get(from..=to).unwrap_or_default());
    match kind {
        0 => say("bytes 0-0/0", b""),
        1 => say(&format!("bytes {from}-{to}/0"), piece),
        2 => say(&format!("bytes {}-{to}/{long}", from + 1), piece),
        3 => say(&format!("bytes {from}-{to}/{}", long + 7), piece),
        4 => say(&format!("bytes {from}-{to}/{long}"), &song[from..]),
        5 => say("bytes 18446744073709551615-1/2", piece),
        6 => say(&format!("bytes {from}-{to}/18446744073709551615"), piece),
        7 => say(&format!("bytes {from}-{to}/*"), piece),
        8 => status(stream, "503 Busy"),
        9 => status(stream, "416 No Such Range"),
        10 => {
            stream.write_all(b"\0\xff not HTTP at all\r\n\r\n").ok();
        }
        11 => whole(stream, song),
        12 => part(stream, song, request, 1_000),
        // It says how much comes, and goes away after a part of it.
        13 | 14 => {
            let all = if kind == 13 { 0 } else { long };
            let head = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {from}-{to}/{all}\r\n\
                 Content-Length: {}\r\n\r\n",
                piece.len()
            );
            stream.write_all(head.as_bytes()).ok();
            stream.write_all(&piece[..piece.len() / 2]).ok();
        }
        _ => part(stream, song, request, usize::MAX),
    }
}

/// Whatever goes wrong on the way, a file that is said to be whole is the one that was meant.
#[test]
fn a_song_is_whole_or_an_error() {
    let song = body(1_200_000);
    let mut runs = Vec::new();
    for seed in 0..8_u64 {
        let song = song.clone();
        runs.push(thread::spawn(move || {
            let mut whole = 0;
            for run in 0..12 {
                let kept = song.clone();
                let (url, _) = serve(move |number, request, stream| {
                    let mut dice = Dice(seed * 1_000 + run * 40 + number as u64);
                    let kind = dice.below(28);
                    misbehave(kind, &kept, request, stream);
                });
                let (answer, steps) = fetch(&url, 2_000_000, &Cancel::new());
                if let Ok(got) = answer {
                    // Nothing came, and the server says that nothing is what there is.
                    let is_empty = got.is_empty() && steps.is_empty();
                    assert!(got == *song || is_empty, "{seed} {run}: {}", got.len());
                    whole += usize::from(got == *song);
                }
            }
            whole
        }));
    }
    let whole: usize = runs.into_iter().map(|run| run.join().unwrap()).sum();
    assert!(whole > 10, "only {whole} came");
}

/// A server may send a download on to another place. That one is not told who we are.
#[test]
fn what_lets_us_in_does_not_go_to_another_address() {
    let song = body(1_000);
    let (elsewhere, others) = serve(move |_, request, stream| {
        part(stream, &song, request, usize::MAX);
    });
    let (url, requests) = serve(move |_, _, stream| {
        status(stream, &format!("302 Found\r\nLocation: {elsewhere}"));
    });
    let dir = tempfile::tempdir().unwrap();
    let headers = ["Authorization", "Cookie"].map(|name| (name.to_owned(), "a-secret".to_owned()));
    let what = Download {
        url: &url,
        headers: &headers,
        max_bytes: 10_000,
    };
    let done = Client::new("test").download(&what, &dir.path().join("a"), &Cancel::new(), |_| {});
    assert_eq!(done.unwrap().bytes, 1_000);
    assert_eq!(requests.recv().unwrap().header("cookie"), Some("a-secret"));
    let there = others.recv().unwrap();
    assert!(!format!("{there:?}").contains("a-secret"), "{there:?}");
}

/// The proxy of the network would be told the token for a program on this computer, and cannot
/// reach it.
#[test]
fn a_program_on_this_computer_is_not_asked_through_a_proxy() {
    const NAME: &str = "lying::a_program_on_this_computer_is_not_asked_through_a_proxy";
    let words: Vec<String> = std::env::args().collect();
    // In a program of its own, because what it is told about proxies counts for all of it.
    if let Some(url) = words.iter().find(|word| word.starts_with("http://")) {
        let question = Question {
            url,
            headers: &[("apptoken", "a-secret")],
            method: Method::Get,
        };
        let client = Client::new("test");
        let answer = client.ask(&question, LIMITS, &Cancel::new()).unwrap();
        assert_eq!(answer, b"here");
        assert_eq!(client.get(url, LIMITS, &Cancel::new()).unwrap(), b"here");
        // Any other goes there.
        let far = client.get("http://music.invalid/", LIMITS, &Cancel::new());
        assert_eq!(far.unwrap(), b"proxy");
        return;
    }
    let (proxy, asked) = serve(|_, request, stream| {
        if request.line.starts_with("CONNECT") {
            stream.write_all(b"HTTP/1.1 200 OK\r\n\r\n").ok();
            read(stream);
        }
        whole(stream, b"proxy");
    });
    let (url, _) = serve(|_, _, stream| whole(stream, b"here"));
    let mut program = Command::new(std::env::current_exe().unwrap());
    program.args(["--exact", NAME, &url]);
    for name in ["ALL_PROXY", "all_proxy", "HTTPS_PROXY", "https_proxy"] {
        program.env_remove(name);
    }
    program.env("HTTP_PROXY", proxy.trim_end_matches("/song"));
    program.env_remove("NO_PROXY").env_remove("no_proxy");
    let ended = program.output().unwrap();
    assert!(ended.status.success(), "{ended:?}");
    let asked = format!("{:?}", asked.try_iter().collect::<Vec<_>>());
    assert!(!asked.contains("a-secret"), "{asked}");
}

/// An address may hold a token, and what is said about an error may be shown or written down.
#[test]
fn an_address_that_cannot_be_used_is_not_quoted() {
    for url in [
        "/rest/ping?t=a-secret",
        "http:///x?t=a-secret",
        "x y?t=a-secret",
    ] {
        let error = Client::new("test")
            .get(url, LIMITS, &Cancel::new())
            .unwrap_err();
        assert!(
            matches!(error, Error::Invalid(_) | Error::Offline(_)),
            "{error:?}"
        );
        assert!(
            !format!("{error} {error:?}").contains("a-secret"),
            "{error:?}"
        );
    }
}

/// A proxy that knows nothing of HTTP: it is told where to, and hands over what is said then
/// (RFC 1928).
#[test]
fn everything_goes_through_a_socks_proxy_too() {
    const NAME: &str = "lying::everything_goes_through_a_socks_proxy_too";
    const URL: &str = "http://music.invalid/song";
    if std::env::args().any(|word| word == URL) {
        let far = Client::new("test").get(URL, LIMITS, &Cancel::new());
        assert_eq!(far.unwrap(), b"through");
        return;
    }
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let place = listener.local_addr().unwrap();
    let asked = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut greeting = [0; 2];
        stream.read_exact(&mut greeting).unwrap();
        let mut ways = vec![0; usize::from(greeting[1])];
        stream.read_exact(&mut ways).unwrap();
        stream.write_all(&[5, 0]).unwrap();
        let mut wish = [0; 5];
        stream.read_exact(&mut wish).unwrap();
        assert_eq!(wish[..4], [5, 1, 0, 3], "a name to connect to");
        let mut name = vec![0; usize::from(wish[4]) + 2];
        stream.read_exact(&mut name).unwrap();
        stream.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).unwrap();
        let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
        while lines.next().unwrap().unwrap() != "" {}
        whole(&mut stream, b"through");
        name
    });
    let mut program = Command::new(std::env::current_exe().unwrap());
    program.args(["--exact", NAME, URL]);
    program.env("ALL_PROXY", format!("socks5h://{place}"));
    program.env_remove("NO_PROXY").env_remove("no_proxy");
    let ended = program.output().unwrap();
    assert!(ended.status.success(), "{ended:?}");
    assert_eq!(asked.join().unwrap(), b"music.invalid\x00\x50");
}
