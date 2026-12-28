//! A small HTTP server whose behaviour each test decides.

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::thread;

/// A request as it arrived.
#[derive(Clone, Debug)]
pub(crate) struct Request {
    /// As in "GET /song HTTP/1.1".
    pub(crate) line: String,
    pub(crate) body: Vec<u8>,
    pub(crate) headers: Vec<(String, String)>,
}

impl Request {
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// The first and last byte asked for.
    pub(crate) fn range(&self) -> Option<(usize, usize)> {
        let (from, to) = self
            .header("range")?
            .strip_prefix("bytes=")?
            .split_once('-')?;
        Some((from.parse().ok()?, to.parse().ok()?))
    }
}

/// Serves until the test process ends. `answer` writes the whole response.
pub(crate) fn serve(
    answer: impl Fn(usize, &Request, &mut TcpStream) + Send + Sync + 'static,
) -> (String, Receiver<Request>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/song", listener.local_addr().unwrap());
    let (seen, requests) = mpsc::channel();
    let answer = Arc::new(answer);
    thread::spawn(move || {
        for (number, stream) in listener.incoming().enumerate() {
            let (answer, seen) = (answer.clone(), seen.clone());
            thread::spawn(move || {
                let mut stream = stream.unwrap();
                let request = read(&stream);
                seen.send(request.clone()).ok();
                answer(number, &request, &mut stream);
                stream.shutdown(Shutdown::Both).ok();
            });
        }
    });
    (url, requests)
}

pub(crate) fn read(stream: &TcpStream) -> Request {
    let mut reader = BufReader::new(stream);
    let mut lines = (&mut reader).lines().map(Result::unwrap);
    let line = lines.next().unwrap_or_default();
    let headers = lines
        .take_while(|line| !line.is_empty())
        .filter_map(|line| {
            let (name, value) = line.split_once(": ")?;
            Some((name.to_owned(), value.to_owned()))
        })
        .collect();
    let mut request = Request {
        line,
        body: Vec::new(),
        headers,
    };
    let length = request.header("content-length");
    let length = length.map_or(0, |length| length.parse().unwrap());
    request.body.resize(length, 0);
    reader.read_exact(&mut request.body).unwrap();
    request
}

pub(crate) fn whole(stream: &mut TcpStream, body: &[u8]) {
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .unwrap();
    stream.write_all(body).ok();
}

pub(crate) fn status(stream: &mut TcpStream, line: &str) {
    write!(
        stream,
        "HTTP/1.1 {line}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
}

/// Answers a range, sending only the first `send` bytes of it.
pub(crate) fn part(stream: &mut TcpStream, body: &[u8], request: &Request, send: usize) {
    let (from, to) = request.range().unwrap();
    let to = to.min(body.len() - 1);
    write!(
        stream,
        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {from}-{to}/{}\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len(),
        to + 1 - from
    )
    .unwrap();
    let piece = &body[from..=to];
    stream.write_all(&piece[..send.min(piece.len())]).ok();
}
