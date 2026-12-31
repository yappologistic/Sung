//! The way to a bus from inside a Flatpak, where a program stands between the two. Before its
//! version 0.1.6, which Ubuntu 24.04 and Debian 12 do not have, it takes the bus's first answer for
//! a message and hangs up when a client says its whole greeting at once, as zbus does.
//! <https://github.com/flatpak/xdg-dbus-proxy>

use std::io::{self, BufRead, BufReader, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::thread::{self, Builder};

use zbus::address::transport::UnixSocket;
use zbus::address::{Address, Transport};
use zbus::connection;

/// How to reach the bus at `address` from inside a Flatpak, and nothing outside of one.
pub(super) fn way(address: zbus::Result<Address>) -> Option<connection::Builder<'static>> {
    // <https://docs.flatpak.org/en/latest/flatpak-command-reference.html#flatpak-metadata>
    if !Path::new("/.flatpak-info").exists() {
        return None;
    }
    let address = address.ok()?;
    let Transport::Unix(socket) = address.transport() else {
        return None;
    };
    let UnixSocket::File(path) = socket.path() else {
        return None;
    };
    Some(connection::Builder::unix_stream(relay(path).ok()?))
}

/// A connection to the bus at `path` over which everything may be said at once.
fn relay(path: &Path) -> io::Result<UnixStream> {
    let bus = UnixStream::connect(path)?;
    let (ours, theirs) = UnixStream::pair()?;
    Builder::new().name("bus".into()).spawn(move || {
        // When either end is gone, so is the other.
        let _ = pass(&theirs, &bus);
    })?;
    Ok(ours)
}

/// Says each line of the greeting once the one before is answered, and then passes on what comes
/// from either side until one of them ends.
/// <https://dbus.freedesktop.org/doc/dbus-specification.html#auth-protocol>
fn pass(mut client: &UnixStream, mut bus: &UnixStream) -> io::Result<()> {
    let mut words = BufReader::new(client);
    let mut answers = BufReader::new(bus);
    let mut line = Vec::new();
    loop {
        line.clear();
        if words.read_until(b'\n', &mut line)? == 0 {
            return Ok(());
        }
        // Files would be lost on the way, so the bus is not to send any.
        if line == b"NEGOTIATE_UNIX_FD\r\n" {
            client.write_all(b"ERROR\r\n")?;
            continue;
        }
        bus.write_all(&line)?;
        if line == b"BEGIN\r\n" {
            break;
        }
        line.clear();
        answers.read_until(b'\n', &mut line)?;
        client.write_all(&line)?;
    }
    thread::scope(|both| {
        Builder::new().name("bus".into()).spawn_scoped(both, || {
            let _ = io::copy(&mut answers, &mut client);
            let _ = client.shutdown(Shutdown::Both);
        })?;
        let _ = io::copy(&mut words, &mut bus);
        let _ = bus.shutdown(Shutdown::Both);
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use std::io::Read;
    use std::os::unix::net::UnixListener;
    use std::time::Duration;

    use super::*;

    fn read(stream: &mut UnixStream) -> Vec<u8> {
        let mut bytes = [0; 64];
        let count = stream.read(&mut bytes).unwrap();
        bytes[..count].to_vec()
    }

    #[test]
    fn a_greeting_said_at_once_arrives_line_by_line() {
        let place = tempfile::tempdir().unwrap();
        let path = place.path().join("bus");
        let door = UnixListener::bind(&path).unwrap();
        let mut client = relay(&path).unwrap();
        let (mut bus, _) = door.accept().unwrap();
        for stream in [&client, &bus] {
            let wait = Some(Duration::from_secs(10));
            stream.set_read_timeout(wait).unwrap();
        }

        client
            .write_all(b"\0AUTH EXTERNAL 30\r\nNEGOTIATE_UNIX_FD\r\nBEGIN\r\nhello")
            .unwrap();
        assert_eq!(read(&mut bus), b"\0AUTH EXTERNAL 30\r\n");
        bus.write_all(b"OK 1234\r\n").unwrap();
        let mut rest = [0; 12];
        bus.read_exact(&mut rest).unwrap();
        assert_eq!(&rest, b"BEGIN\r\nhello");
        let mut answers = [0; 16];
        client.read_exact(&mut answers).unwrap();
        assert_eq!(&answers, b"OK 1234\r\nERROR\r\n");

        bus.write_all(b"welcome").unwrap();
        assert_eq!(read(&mut client), b"welcome");
        drop(client);
        assert_eq!(read(&mut bus), b"", "the bus is told that the client left");
    }

    #[test]
    fn a_bus_that_hangs_up_is_gone_for_the_client() {
        let place = tempfile::tempdir().unwrap();
        let path = place.path().join("bus");
        let door = UnixListener::bind(&path).unwrap();
        let mut client = relay(&path).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        client
            .write_all(b"\0AUTH EXTERNAL 30\r\nBEGIN\r\n")
            .unwrap();
        let (mut bus, _) = door.accept().unwrap();
        assert_eq!(read(&mut bus), b"\0AUTH EXTERNAL 30\r\n");
        bus.write_all(b"OK 1234\r\n").unwrap();
        assert_eq!(read(&mut client), b"OK 1234\r\n");
        assert_eq!(read(&mut bus), b"BEGIN\r\n");
        drop(bus);
        assert_eq!(read(&mut client), b"");
    }
}
