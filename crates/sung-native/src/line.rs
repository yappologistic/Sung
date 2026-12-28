//! Lines of text between two programs of the same person on the same computer: a socket on macOS
//! and a named pipe on Windows. No other person can reach either.

use std::io;
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
use crate::macos::{process::Process, socket as system};
#[cfg(windows)]
use crate::windows::{pipe as system, process::Process};

pub use system::{Closer, Door, Opening};

/// How much is read at a time.
const PART: usize = 4096;

/// One end of a connection.
#[derive(Debug)]
pub struct Line {
    stream: system::Stream,
    /// What came after the last whole line.
    rest: Vec<u8>,
}

impl Line {
    /// Calls the program that has opened a [`Door`] of this name. Fails at once when there is none,
    /// and after `within` when it does not answer.
    pub fn call(name: &str, within: Duration) -> io::Result<Self> {
        system::Stream::connect(name, Instant::now() + within).map(Self::over)
    }

    pub(crate) fn over(stream: system::Stream) -> Self {
        Self {
            stream,
            rest: Vec::new(),
        }
    }

    /// Sends a line. A time of zero sends what the system takes at once or fails.
    pub fn send(&mut self, line: &str, within: Duration) -> io::Result<()> {
        let until = Instant::now() + within;
        let whole = [line.as_bytes(), b"\n"].concat();
        let mut left = whole.as_slice();
        while !left.is_empty() {
            let sent = self.stream.write(left, until)?;
            left = left.get(sent..).unwrap_or_default();
        }
        Ok(())
    }

    /// Waits for a line of at most `limit` bytes, as long as it takes or for the time given.
    /// `None` when the other side has gone, also in the middle of one.
    pub fn receive(
        &mut self,
        limit: usize,
        within: Option<Duration>,
    ) -> io::Result<Option<String>> {
        let until = within.map(|within| Instant::now() + within);
        let mut seen = 0;
        loop {
            let new = self.rest.get(seen..).unwrap_or_default();
            if let Some(end) = new.iter().position(|byte| *byte == b'\n') {
                let after = self.rest.split_off(seen + end + 1);
                let mut line = std::mem::replace(&mut self.rest, after);
                line.pop();
                return String::from_utf8(line).map(Some).map_err(io::Error::other);
            }
            seen = self.rest.len();
            if seen > limit {
                return Err(io::ErrorKind::FileTooLarge.into());
            }
            self.rest.resize(seen + PART, 0);
            let part = self.rest.get_mut(seen..).unwrap_or_default();
            let read = self.stream.read(part, until);
            self.rest
                .truncate(seen + read.as_ref().copied().unwrap_or(0));
            if read? == 0 {
                return Ok(None);
            }
        }
    }

    /// The program that has opened the door. For whoever has called.
    pub fn answerer(&self) -> io::Result<Process> {
        self.stream.answerer()
    }

    /// Whether the other side is still there.
    pub fn is_open(&self) -> bool {
        self.stream.is_open()
    }
}
