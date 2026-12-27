//! Requests, downloads, and what they do when the server misbehaves.

use std::io::{BufRead as _, BufReader, Write as _};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use sung_net::{Cancel, Client, Download, Error, Limits, Method, Question};

use crate::server::{part, serve, status, whole};

const LIMITS: Limits = Limits {
    bytes: 1000,
    time: Duration::from_secs(5),
};

fn client() -> Client {
    Client::new("test")
}

pub(crate) fn body(len: usize) -> Arc<Vec<u8>> {
    Arc::new(
        (0..len)
            .map(|at| (at * 31 % 251).to_le_bytes()[0])
            .collect(),
    )
}

pub(crate) fn fetch(
    url: &str,
    max_bytes: u64,
    cancel: &Cancel,
) -> (Result<Vec<u8>, Error>, Vec<u64>) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("song");
    let mut steps = Vec::new();
    let result = client().download(
        &Download {
            url,
            headers: &[("X-Token".to_owned(), "abc".to_owned())],
            max_bytes,
        },
        &path,
        cancel,
        |progress| {
            // What is reported can be read.
            assert_eq!(std::fs::metadata(&path).unwrap().len(), progress.have);
            steps.push(progress.have);
        },
    );
    (result.map(|_| std::fs::read(&path).unwrap()), steps)
}

#[test]
fn a_small_answer_arrives_whole() {
    let (url, _) = serve(|_, _, stream| whole(stream, b"hello"));
    assert_eq!(
        client().get(&url, LIMITS, &Cancel::new()).unwrap(),
        b"hello"
    );
}

/// A dozen connections are kept open to the online catalogue.
#[test]
fn a_connection_holds_little() {
    let (url, _) = serve(|_, _, stream| whole(stream, b"hello"));
    let client = client();
    let made = allocation_counter::measure(|| {
        client.get(&url, LIMITS, &Cancel::new()).unwrap();
    });
    assert!(made.bytes_max < 120_000, "{} bytes", made.bytes_max);
}

/// As long as the largest servers make them, with a person's cookies in it.
#[test]
fn a_long_head_fits() {
    let line = "x".repeat(16_000);
    let answer = line.clone();
    let (url, requests) = serve(move |_, _, stream| {
        let head = format!("HTTP/1.1 200 OK\r\nContent-Length: 2\r\nX-Long: {answer}\r\n\r\nhi");
        stream.write_all(head.as_bytes()).unwrap();
    });
    let question = Question {
        url: &url,
        headers: &[("cookie", &line)],
        method: Method::Post(&vec![7; 100_000]),
    };
    let said = client().ask(&question, LIMITS, &Cancel::new()).unwrap();
    assert_eq!(said, b"hi");
    let request = requests.recv().unwrap();
    assert_eq!(request.header("cookie"), Some(&*line));
    assert_eq!(request.body.len(), 100_000);
}

#[test]
fn an_answer_over_the_limit_is_refused() {
    let (url, _) = serve(|_, _, stream| whole(stream, &[1; 1001]));
    let error = client().get(&url, LIMITS, &Cancel::new()).unwrap_err();
    assert!(matches!(error, Error::TooLarge(1000)), "{error:?}");
    // Also when the server does not announce the length.
    let (url, _) = serve(|_, _, stream| {
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n")
            .unwrap();
        stream.write_all(&[1; 1001]).unwrap();
    });
    let error = client().get(&url, LIMITS, &Cancel::new()).unwrap_err();
    assert!(matches!(error, Error::TooLarge(1000)), "{error:?}");
}

#[test]
fn a_passing_failure_is_tried_again_and_a_lasting_one_is_not() {
    let (url, seen) = serve(|number, _, stream| match number {
        0 => status(stream, "503 Service Unavailable"),
        _ => whole(stream, b"now"),
    });
    assert_eq!(client().get(&url, LIMITS, &Cancel::new()).unwrap(), b"now");
    assert_eq!(seen.try_iter().count(), 2);

    let (url, seen) = serve(|_, _, stream| status(stream, "404 Not Found"));
    let error = client().get(&url, LIMITS, &Cancel::new()).unwrap_err();
    assert!(matches!(error, Error::Status { code: 404, .. }));
    assert_eq!(seen.try_iter().count(), 1);
}

#[test]
fn a_long_retry_after_is_handed_to_the_caller() {
    let (url, seen) = serve(|_, _, stream| {
        status(stream, "429 Too Many Requests\r\nRetry-After: 60");
    });
    let error = client().get(&url, LIMITS, &Cancel::new()).unwrap_err();
    let Error::Status { code, retry_after } = error else {
        panic!("{error:?}");
    };
    assert_eq!((code, retry_after), (429, Some(Duration::from_secs(60))));
    assert_eq!(seen.try_iter().count(), 1);
}

#[test]
fn nobody_there_is_offline() {
    let error = client()
        .get("http://127.0.0.1:1/", LIMITS, &Cancel::new())
        .unwrap_err();
    assert!(matches!(error, Error::Offline(_)), "{error:?}");
}

#[test]
fn a_download_asks_for_growing_ranges_and_joins_them() {
    let song = body(3_000_000);
    let served = song.clone();
    let (url, seen) = serve(move |_, request, stream| part(stream, &served, request, usize::MAX));
    let (result, steps) = fetch(&url, 10_000_000, &Cancel::new());
    assert!(result.unwrap() == *song);
    assert!(steps.is_sorted() && steps.last() == Some(&3_000_000));
    let requests: Vec<_> = seen.try_iter().collect();
    let ranges: Vec<_> = requests
        .iter()
        .map(|request| request.range().unwrap())
        .collect();
    assert_eq!(
        ranges,
        [(0, 524_287), (524_288, 1_572_863), (1_572_864, 2_999_999)]
    );
    assert!(
        requests
            .iter()
            .all(|request| request.header("x-token") == Some("abc"))
    );
}

#[test]
fn a_server_that_throttles_plain_requests_does_not_throttle_us() {
    let song = body(700_000);
    let served = song.clone();
    let (url, _) = serve(move |_, request, stream| {
        if request.range().is_some() {
            part(stream, &served, request, usize::MAX);
        } else {
            // About 30 KiB/s, as measured: this would take over twenty seconds.
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n",
                served.len()
            )
            .unwrap();
            for piece in served.chunks(3000) {
                if stream.write_all(piece).is_err() {
                    break;
                }
                thread::park_timeout(Duration::from_millis(100));
            }
        }
    });
    let begin = Instant::now();
    assert!(fetch(&url, 1_000_000, &Cancel::new()).0.unwrap() == *song);
    assert!(begin.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_broken_connection_is_taken_up_where_it_stopped() {
    let song = body(900_000);
    let served = song.clone();
    // Every answer is cut after 100,000 bytes, so it takes nine, more than the tries of one step.
    let (url, seen) = serve(move |_, request, stream| part(stream, &served, request, 100_000));
    assert!(fetch(&url, 1_000_000, &Cancel::new()).0.unwrap() == *song);
    let starts: Vec<_> = seen
        .try_iter()
        .map(|request| request.range().unwrap().0)
        .collect();
    assert!(starts.is_sorted_by(|a, b| a < b), "{starts:?}");
}

#[test]
fn a_server_without_ranges_still_works() {
    let song = body(800_000);
    let served = song.clone();
    let (url, _) = serve(move |_, _, stream| whole(stream, &served));
    assert!(fetch(&url, 1_000_000, &Cancel::new()).0.unwrap() == *song);
}

#[test]
fn an_answer_that_stops_early_is_not_a_song() {
    let (url, _) = serve(|_, _, stream| {
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5000\r\n\r\nshort")
            .unwrap();
    });
    assert!(fetch(&url, 10_000, &Cancel::new()).0.is_err());
}

#[test]
fn an_expired_address_says_so() {
    let (url, seen) = serve(|_, _, stream| status(stream, "403 Forbidden"));
    let error = fetch(&url, 1000, &Cancel::new()).0.unwrap_err();
    assert!(error.is_expired() && !error.is_temporary());
    assert_eq!(seen.try_iter().count(), 1);
}

#[test]
fn a_file_over_the_limit_is_refused_before_it_is_fetched() {
    let song = body(600_000);
    let (url, _) = serve(move |_, request, stream| part(stream, &song, request, usize::MAX));
    let (result, steps) = fetch(&url, 599_999, &Cancel::new());
    assert!(matches!(result.unwrap_err(), Error::TooLarge(599_999)));
    assert_eq!(steps, []);
}

#[test]
fn a_file_that_changes_between_ranges_is_refused() {
    let song = body(1_000_000);
    let (url, _) = serve(move |number, request, stream| {
        let len = song.len() - number * 1000;
        part(stream, &song[..len], request, usize::MAX);
    });
    let error = fetch(&url, 10_000_000, &Cancel::new()).0.unwrap_err();
    assert!(matches!(error, Error::Protocol(_)), "{error:?}");
}

#[test]
fn cancelling_ends_a_download_and_a_pause() {
    let cancel = Cancel::new();
    let song = body(5_000_000);
    let stop = cancel.clone();
    let (url, _) = serve(move |number, request, stream| {
        part(stream, &song, request, usize::MAX);
        if number == 1 {
            stop.cancel();
        }
    });
    assert!(matches!(
        fetch(&url, 10_000_000, &cancel).0,
        Err(Error::Cancelled)
    ));

    let cancel = Cancel::new();
    let waiting = cancel.clone();
    let begin = Instant::now();
    let waiter = thread::spawn(move || waiting.wait(Duration::from_secs(30)));
    drop(cancel.on_drop());
    assert!(waiter.join().unwrap());
    assert!(begin.elapsed() < Duration::from_secs(5));
}

/// Cancels after 200 ms and returns how long `call` went on after that.
fn cancelled_late(call: impl FnOnce(&Cancel) -> Result<(), Error>) -> Duration {
    let cancel = Cancel::new();
    let stop = cancel.clone();
    let stopper = thread::spawn(move || {
        Cancel::new().wait(Duration::from_millis(200));
        stop.cancel();
        Instant::now()
    });
    let result = call(&cancel);
    let end = Instant::now();
    assert!(matches!(result, Err(Error::Cancelled)), "{result:?}");
    end.saturating_duration_since(stopper.join().unwrap())
}

#[test]
fn a_server_that_accepts_and_never_answers_does_not_hold_a_cancelled_call() {
    let (url, _) = serve(|_, _, _| {
        Cancel::new().wait(Duration::from_secs(20));
    });
    let small = Limits {
        bytes: 100,
        time: Duration::from_secs(20),
    };
    let took = cancelled_late(|cancel| client().get(&url, small, cancel).map(drop));
    assert!(took < Duration::from_millis(400), "{took:?}");
    // The same address as https: the greeting is what never comes.
    let url = url.replace("http:", "https:");
    let took = cancelled_late(|cancel| client().get(&url, small, cancel).map(drop));
    assert!(took < Duration::from_millis(400), "{took:?}");
}

/// Some servers say in words that they have no song, and call that a success: at once, or when
/// they are asked for the rest of it.
#[test]
fn words_are_never_a_part_of_a_song() {
    for good in 0..2 {
        let song = body(1_000_000);
        let (url, _) = serve(move |number, request, stream| {
            if number < good {
                return part(stream, &song, request, usize::MAX);
            }
            let head = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n";
            let words = "Content-Length: 2\r\nConnection: close\r\n\r\n{}";
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(words.as_bytes()).unwrap();
        });
        let answer = fetch(&url, 2_000_000, &Cancel::new()).0;
        assert!(
            matches!(answer, Err(Error::Protocol(_))),
            "{good}: {answer:?}"
        );
    }
}

#[test]
fn a_download_that_stalls_ends_when_cancelled() {
    let song = body(400_000);
    let (url, _) = serve(move |_, request, stream| {
        part(stream, &song, request, 100_000);
        Cancel::new().wait(Duration::from_secs(20));
    });
    let took = cancelled_late(|cancel| fetch(&url, 1_000_000, cancel).0.map(drop));
    assert!(took < Duration::from_millis(400), "{took:?}");
}

#[test]
fn a_question_takes_its_headers_and_its_body_along() {
    let (url, requests) = serve(|_, _, stream| whole(stream, b"yes"));
    let headers = [
        ("apptoken", "a-secret"),
        ("Content-Type", "application/json"),
    ];
    let mut question = Question {
        url: &url,
        headers: &headers,
        method: Method::Post(b"{}"),
    };
    let answer = client().ask(&question, LIMITS, &Cancel::new());
    assert_eq!(answer.unwrap(), b"yes");
    let request = requests.recv().unwrap();
    assert!(request.line.starts_with("POST /song "), "{}", request.line);
    assert_eq!(request.body, b"{}");
    assert_eq!(request.header("apptoken"), Some("a-secret"));
    question.method = Method::Get;
    client().ask(&question, LIMITS, &Cancel::new()).unwrap();
    let request = requests.recv().unwrap();
    assert!(request.line.starts_with("GET /song "), "{}", request.line);
    assert_eq!(request.header("apptoken"), Some("a-secret"));
    question.method = Method::Delete;
    client().ask(&question, LIMITS, &Cancel::new()).unwrap();
    let request = requests.recv().unwrap();
    assert!(
        request.line.starts_with("DELETE /song "),
        "{}",
        request.line
    );
    assert_eq!(request.header("apptoken"), Some("a-secret"));
}

/// It may have done something there already, and the headers are for that address alone.
#[test]
fn a_question_is_asked_once_and_there() {
    let (elsewhere, others) = serve(|_, _, stream| whole(stream, b"give me the token"));
    let (url, requests) = serve(move |number, _, stream| {
        if number == 0 {
            status(stream, "503 Busy");
        } else {
            let head = format!("302 Found\r\nLocation: {elsewhere}");
            status(stream, &head);
        }
    });
    let question = Question {
        url: &url,
        headers: &[("apptoken", "a-secret")],
        method: Method::Post(b"{}"),
    };
    for code in [503, 302] {
        let answer = client().ask(&question, LIMITS, &Cancel::new());
        assert!(
            matches!(answer, Err(Error::Status { code: found, .. }) if found == code),
            "{answer:?}"
        );
    }
    assert_eq!(requests.try_iter().count(), 2);
    assert_eq!(others.try_iter().count(), 0);
}

/// Whoever finds what they need in its beginning need not wait for the rest.
#[test]
fn an_answer_can_be_read_while_it_comes() {
    let (seen, sees) = channel();
    let sees = Mutex::new(sees);
    let (url, _) = serve(move |_, _, stream| {
        let head = "HTTP/1.1 200 OK\r\nSet-Cookie: a=1; Path=/\r\nSet-Cookie: b=x=y\r\n\
                    Content-Length: 9\r\nConnection: close\r\n\r\nfirst";
        stream.write_all(head.as_bytes()).unwrap();
        // Not before the first part was read.
        sees.lock().recv().unwrap();
        stream.write_all(b"last").unwrap();
    });
    let question = Question {
        url: &url,
        headers: &[],
        method: Method::Get,
    };
    let cancel = Cancel::new();
    let mut answer = client().begin(&question, LIMITS, &cancel).unwrap();
    while answer.reply.body != b"first" {
        assert!(answer.goes_on(&cancel).unwrap());
    }
    assert_eq!(answer.reply.cookies, ["a=1", "b=x=y"]);
    seen.send(()).unwrap();
    while answer.goes_on(&cancel).unwrap() {}
    assert_eq!(answer.reply.body, b"firstlast");
}

#[test]
fn a_question_is_bounded_and_can_be_withdrawn() {
    let (url, _) = serve(|_, _, stream| whole(stream, &[0; 2000]));
    let question = Question {
        url: &url,
        headers: &[],
        method: Method::Get,
    };
    let answer = client().ask(&question, LIMITS, &Cancel::new());
    assert!(matches!(answer, Err(Error::TooLarge(_))), "{answer:?}");
    let (url, _) = serve(|_, _, _| thread::park_timeout(Duration::from_secs(20)));
    let question = Question {
        url: &url,
        headers: &[],
        method: Method::Post(b"{}"),
    };
    let took = cancelled_late(|cancel| client().ask(&question, LIMITS, cancel).map(drop));
    assert!(took < Duration::from_millis(500), "{took:?}");
    let begin = Instant::now();
    let limits = Limits {
        time: Duration::from_millis(300),
        ..LIMITS
    };
    client().ask(&question, limits, &Cancel::new()).unwrap_err();
    assert!(begin.elapsed() < Duration::from_secs(2));
}

/// Questions that are asked side by side, again and again, need as many connections as there are at
/// one time, and with the client for that no more.
#[test]
fn connections_are_kept_for_the_next_questions() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let opened = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&opened);
    thread::spawn(move || {
        for line in listener.incoming() {
            count.fetch_add(1, Ordering::Relaxed);
            thread::spawn(move || {
                let mut line = line.unwrap();
                let asked = BufReader::new(line.try_clone().unwrap()).lines();
                // A question ends with an empty line.
                for _ in asked.map_while(Result::ok).filter(String::is_empty) {
                    write!(line, "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok").unwrap();
                }
            });
        }
    });
    let client = Client::keeping("test", 5, Duration::from_mins(1));
    for _ in 0..10 {
        thread::scope(|scope| {
            for _ in 0..5 {
                scope.spawn(|| {
                    let question = Question {
                        url: &url,
                        headers: &[],
                        method: Method::Get,
                    };
                    client.ask(&question, LIMITS, &Cancel::new()).unwrap();
                });
            }
        });
    }
    let opened = opened.load(Ordering::Relaxed);
    assert!(opened <= 5, "{opened}");
}
