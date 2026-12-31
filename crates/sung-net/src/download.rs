//! Fetching a large file in ranges.
//!
//! The catalogue's servers slow a plain request for a whole song down to about playing speed: one
//! 2.1 MB song took 0.08 s when asked for with `Range: bytes=0-N` and ran at 30 KiB/s without. So
//! every request names a range. The ranges start small, so that playing can begin, and grow, so
//! that the pauses between them stop mattering.

use std::fs::File;
use std::io::{Read as _, Write as _};
use std::path::Path;

use ureq::Body;
use ureq::http::{Response, StatusCode};

use crate::client::{PIECE, header, with_tries};
use crate::patient::during;
use crate::{Cancel, Client, Error};

const FIRST_RANGE: u64 = 512 * 1024;
const LARGEST_RANGE: u64 = 8 * 1024 * 1024;

/// What to fetch.
#[derive(Clone, Debug)]
pub struct Download<'a> {
    /// The address.
    pub url: &'a str,
    /// Headers the server wants to see, beside those every request has.
    pub headers: &'a [(String, String)],
    /// The most bytes to accept.
    pub max_bytes: u64,
}

/// How far a download is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    /// Bytes in the file, readable by anyone who opens it.
    pub have: u64,
    /// The whole length, when the server said.
    pub total: Option<u64>,
}

/// A finished download.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Downloaded {
    /// The length of the file.
    pub bytes: u64,
}

impl Client {
    /// Fetches `what` into a new file at `path`, calling `progress` after each write. A broken
    /// connection is taken up where it stopped. On an error the file is left as it is; the caller
    /// chose its name and removes it.
    pub fn download(
        &self,
        what: &Download<'_>,
        path: &Path,
        cancel: &Cancel,
        mut progress: impl FnMut(Progress),
    ) -> Result<Downloaded, Error> {
        during(cancel, || self.fetch(what, path, cancel, &mut progress))
    }

    fn fetch(
        &self,
        what: &Download<'_>,
        path: &Path,
        cancel: &Cancel,
        progress: &mut impl FnMut(Progress),
    ) -> Result<Downloaded, Error> {
        let mut state = State {
            file: File::create(path)?,
            have: 0,
            total: None,
            tag: None,
            range: FIRST_RANGE,
        };
        loop {
            // A try that brought something is not a failure of the next one: a slow or a flaky
            // line gets fresh tries as long as it moves.
            let done = loop {
                let step = with_tries(cancel, || {
                    let start = state.have;
                    match self.step(what, &mut state, cancel, progress) {
                        Err(error) if error.is_temporary() && state.have > start => Ok(None),
                        other => other.map(Some),
                    }
                })?;
                if let Some(done) = step {
                    break done;
                }
            };
            if done {
                state.file.flush()?;
                return Ok(Downloaded { bytes: state.have });
            }
        }
    }

    /// Fetches the next range. Returns whether the file is complete.
    fn step(
        &self,
        what: &Download<'_>,
        state: &mut State,
        cancel: &Cancel,
        progress: &mut impl FnMut(Progress),
    ) -> Result<bool, Error> {
        let last = state.have + state.range - 1;
        let last = state
            .total
            .map_or(last, |total| last.min(total.saturating_sub(1)));
        let range = format!("bytes={}-{last}", state.have);
        let mut headers: Vec<(&str, &str)> = what
            .headers
            .iter()
            // Ours decide the range, and a compressed answer would not match it.
            .filter(|(name, _)| {
                !name.eq_ignore_ascii_case("range") && !name.eq_ignore_ascii_case("accept-encoding")
            })
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        headers.push(("Range", &range));
        headers.push(("Accept-Encoding", "identity"));
        let response = match self.send(what.url, &headers, None, cancel) {
            // An empty file has no first byte to ask for.
            Err(Error::Status { code: 416, .. }) if state.have == 0 => return Ok(true),
            other => other?,
        };
        // Servers of music say in words that they cannot send a song, or the rest of it, and call
        // that a success.
        let kind = header(&response, "content-type").unwrap_or_default();
        let is_text = ["text/", "application/json", "application/xml"];
        if is_text
            .iter()
            .any(|text| kind.trim_start().starts_with(text))
        {
            return Err(Error::Protocol("words and not a file".to_owned()));
        }
        let ranged = response.status() == StatusCode::PARTIAL_CONTENT;
        if ranged {
            state.check_range(&response)?;
        } else {
            // The server ignores ranges and sends everything from the start.
            state.restart()?;
            state.total = response.body().content_length();
        }
        if state.total.is_some_and(|total| total > what.max_bytes) {
            return Err(Error::TooLarge(what.max_bytes));
        }
        let mut reader = response.into_body().into_reader();
        let mut piece = vec![0; PIECE];
        loop {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let read = reader
                .read(&mut piece)
                .map_err(|error| Error::from_read(error).unless(cancel))?;
            let Some(new) = piece.get(..read).filter(|new| !new.is_empty()) else {
                break;
            };
            state.file.write_all(new)?;
            state.have += read as u64;
            if state.have > what.max_bytes {
                return Err(Error::TooLarge(what.max_bytes));
            }
            progress(Progress {
                have: state.have,
                total: state.total,
            });
        }
        match state.total {
            Some(total) if state.have > total => Err(Error::Protocol("too many bytes".to_owned())),
            Some(total) if state.have == total => Ok(true),
            // Without ranges the end of the body is the end of the file, unless it was announced
            // to be longer.
            None if !ranged => Ok(true),
            Some(_) if !ranged => Err(Error::Offline("the answer stopped early".to_owned())),
            _ if state.have <= last => Err(Error::Offline("the range stopped early".to_owned())),
            _ => {
                state.range = (state.range * 2).min(LARGEST_RANGE);
                Ok(false)
            }
        }
    }
}

/// A download under way.
struct State {
    file: File,
    have: u64,
    total: Option<u64>,
    /// The version of the file the first range came from.
    tag: Option<String>,
    range: u64,
}

impl State {
    /// Checks that a range is the one asked for, from the same file as the ranges before.
    fn check_range(&mut self, response: &Response<Body>) -> Result<(), Error> {
        let wrong = |what: &str| Error::Protocol(what.to_owned());
        let range = header(response, "content-range").ok_or_else(|| wrong("no Content-Range"))?;
        let (start, total) =
            parse_content_range(range).ok_or_else(|| wrong("bad Content-Range"))?;
        if start != self.have {
            return Err(wrong("another range than asked for"));
        }
        let tag = header(response, "etag").map(str::to_owned);
        if self.have > 0 && (tag != self.tag || (self.total.is_some() && total != self.total)) {
            return Err(wrong("the file changed while it was fetched"));
        }
        self.tag = tag;
        self.total = total;
        Ok(())
    }

    fn restart(&mut self) -> Result<(), Error> {
        use std::io::Seek as _;
        self.file.rewind()?;
        self.file.set_len(0)?;
        self.have = 0;
        Ok(())
    }
}

/// Reads `bytes 0-99/1000` or `bytes 0-99/*` as the start and the whole length.
fn parse_content_range(value: &str) -> Option<(u64, Option<u64>)> {
    let (range, total) = value.trim().strip_prefix("bytes")?.trim().split_once('/')?;
    let (start, _) = range.split_once('-')?;
    let total = match total.trim() {
        "*" => None,
        number => Some(number.parse().ok()?),
    };
    Some((start.trim().parse().ok()?, total))
}

#[cfg(test)]
mod tests {
    use super::parse_content_range;

    #[test]
    fn content_ranges() {
        assert_eq!(
            parse_content_range("bytes 0-99/1000"),
            Some((0, Some(1000)))
        );
        assert_eq!(parse_content_range("bytes 100-199/*"), Some((100, None)));
        assert_eq!(parse_content_range("bytes */1000"), None);
        assert_eq!(parse_content_range("items 0-1/2"), None);
    }
}
