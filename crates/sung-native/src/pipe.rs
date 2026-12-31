//! A named pipe that another program opened, with an end to every wait.
//!
//! Windows only. The desktop uses it for Discord's connection, which is a named pipe like any
//! other there.

use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

use windows::core::HSTRING;

use crate::windows::pipe::Stream;

/// One end of the connection.
#[derive(Debug)]
pub struct Pipe(Stream);

impl Pipe {
    /// Calls the named pipe at `path`. Waits no longer than `within` for it to be there or to be
    /// free, and every read and write has a limit of its own.
    pub fn call(path: &Path, within: Duration) -> io::Result<Self> {
        let name = path.to_str().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "the name of a pipe is not text",
            )
        })?;
        let name = HSTRING::from(name);
        let until = Instant::now() + within;
        Ok(Self(Stream::at(&name, until)?))
    }

    /// How many bytes were read. Zero once the other side has gone.
    pub fn read(&mut self, into: &mut [u8], within: Duration) -> io::Result<usize> {
        self.0.read(into, Some(Instant::now() + within))
    }

    /// How many bytes were written.
    pub fn write(&mut self, bytes: &[u8], within: Duration) -> io::Result<usize> {
        self.0.write(bytes, Instant::now() + within)
    }

    /// Whether something is there to be read, or an error once the other side has gone. Does not
    /// wait and takes nothing.
    pub fn waiting(&self) -> io::Result<bool> {
        self.0.waiting().map(|bytes| bytes > 0)
    }
}
