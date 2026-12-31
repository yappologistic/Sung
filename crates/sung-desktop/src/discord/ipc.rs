//! Discord's own connection on this computer: frames over a socket or a named pipe, and the few
//! commands Sung sends over it.

use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::activity::Activity;

/// The opcodes of the protocol.
const HANDSHAKE: u32 = 0;
pub(crate) const FRAME: u32 = 1;
const CLOSE: u32 = 2;
const PING: u32 = 3;
const PONG: u32 = 4;
/// The most bytes of a frame from Discord that is read. Anything longer is not believed.
const LARGEST: usize = 64 * 1024;
/// The most frames read while waiting for one answer.
const ANSWERS: usize = 16;

/// One end of the connection. Every call ends by `until`, so a Discord that does not answer never
/// holds a thread of Sung for long.
pub(crate) trait Wire: Send {
    /// Reads what there is, waiting no longer than `until`. Zero at the end of the connection.
    fn read(&mut self, into: &mut [u8], until: Instant) -> io::Result<usize>;
    /// Writes all of `bytes`, waiting no longer than `until`.
    fn write(&mut self, bytes: &[u8], until: Instant) -> io::Result<()>;
    /// Whether something is there to be read, or an error once the other side has gone. Does not
    /// wait and takes nothing.
    fn waiting(&mut self) -> io::Result<bool>;
}

fn late(until: Instant) -> io::Result<()> {
    if Instant::now() >= until {
        Err(io::ErrorKind::TimedOut.into())
    } else {
        Ok(())
    }
}

fn broken(what: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::ConnectionAborted, what)
}

#[cfg(unix)]
mod platform {
    use std::io::{ErrorKind, Read as _, Write as _};
    use std::mem::MaybeUninit;
    use std::os::fd::OwnedFd;
    use std::os::unix::fs::MetadataExt as _;
    use std::os::unix::net::UnixStream;
    use std::time::Instant;

    use socket2::{Domain, SockAddr, SockRef, Socket, Type};

    use super::{Path, Wire, io, late};

    /// A socket of Discord. Nothing it does waits by itself for longer than it is given.
    #[derive(Debug)]
    pub(crate) struct Pipe {
        stream: UnixStream,
    }

    impl Wire for Pipe {
        fn read(&mut self, into: &mut [u8], until: Instant) -> io::Result<usize> {
            loop {
                late(until)?;
                let left = until.saturating_duration_since(Instant::now());
                self.stream.set_read_timeout(Some(left))?;
                match self.stream.read(into) {
                    Err(error) if error.kind() == ErrorKind::Interrupted => {}
                    other => return other,
                }
            }
        }

        fn write(&mut self, bytes: &[u8], until: Instant) -> io::Result<()> {
            let mut rest = bytes;
            while !rest.is_empty() {
                late(until)?;
                let left = until.saturating_duration_since(Instant::now());
                self.stream.set_write_timeout(Some(left))?;
                match (&self.stream).write(rest) {
                    Ok(0) => return Err(ErrorKind::WriteZero.into()),
                    Ok(sent) => rest = rest.get(sent..).unwrap_or_default(),
                    Err(error) if error.kind() == ErrorKind::Interrupted => {}
                    Err(error) => return Err(error),
                }
            }
            Ok(())
        }

        fn waiting(&mut self) -> io::Result<bool> {
            self.stream.set_nonblocking(true)?;
            let seen = SockRef::from(&self.stream).peek(&mut [MaybeUninit::uninit()]);
            self.stream.set_nonblocking(false)?;
            match seen {
                Ok(0) => Err(ErrorKind::UnexpectedEof.into()),
                Ok(_) => Ok(true),
                Err(error) => match error.kind() {
                    ErrorKind::WouldBlock | ErrorKind::Interrupted => Ok(false),
                    _ => Err(error),
                },
            }
        }
    }

    pub(crate) fn open(path: &Path, until: Instant) -> io::Result<Box<dyn Wire>> {
        late(until)?;
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        // Some of the places are in a folder that everybody on this computer may write to. Only
        // the person's own Discord is told what they listen to.
        if std::fs::metadata(path)?.uid() != rustix::process::geteuid().as_raw() {
            return Err(ErrorKind::PermissionDenied.into());
        }
        let socket = Socket::new(Domain::UNIX, Type::STREAM, None)?;
        let address = SockAddr::unix(path)?;
        socket.connect_timeout(&address, left)?;
        let fd: OwnedFd = socket.into();
        Ok(Box::new(Pipe {
            stream: UnixStream::from(fd),
        }))
    }
}

#[cfg(windows)]
mod platform {
    use super::{Path, Wire, io, late};

    /// A named pipe of Discord. Every read and write has an end, through the system's own
    /// overlapped calls in `sung-native`.
    #[derive(Debug)]
    pub(crate) struct Pipe(sung_native::pipe::Pipe);

    impl Wire for Pipe {
        fn read(&mut self, into: &mut [u8], until: std::time::Instant) -> io::Result<usize> {
            late(until)?;
            self.0.read(
                into,
                until.saturating_duration_since(std::time::Instant::now()),
            )
        }

        fn write(&mut self, bytes: &[u8], until: std::time::Instant) -> io::Result<()> {
            let mut rest = bytes;
            while !rest.is_empty() {
                late(until)?;
                let wait = until.saturating_duration_since(std::time::Instant::now());
                let sent = self.0.write(rest, wait)?;
                if sent == 0 {
                    return Err(io::ErrorKind::WriteZero.into());
                }
                rest = rest.get(sent..).unwrap_or_default();
            }
            Ok(())
        }

        fn waiting(&mut self) -> io::Result<bool> {
            self.0.waiting()
        }
    }

    pub(crate) fn open(path: &Path, until: std::time::Instant) -> io::Result<Box<dyn Wire>> {
        late(until)?;
        let wait = until.saturating_duration_since(std::time::Instant::now());
        Ok(Box::new(Pipe(sung_native::pipe::Pipe::call(path, wait)?)))
    }
}

pub(crate) use platform::open;

/// Writes one frame: its opcode, its length, and its body.
pub(crate) fn write_frame(
    wire: &mut dyn Wire,
    opcode: u32,
    body: &[u8],
    until: Instant,
) -> io::Result<()> {
    let length = u32::try_from(body.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "a frame is too long"))?;
    let mut frame = Vec::with_capacity(8 + body.len());
    frame.extend_from_slice(&opcode.to_le_bytes());
    frame.extend_from_slice(&length.to_le_bytes());
    frame.extend_from_slice(body);
    wire.write(&frame, until)
}

/// Reads one frame, up to the bound of what is believed.
pub(crate) fn read_frame(wire: &mut dyn Wire, until: Instant) -> io::Result<(u32, Vec<u8>)> {
    let mut head = [0_u8; 8];
    read_exact(wire, &mut head, until)?;
    let (opcode, length) = head.split_at(4);
    let opcode = u32::from_le_bytes(opcode.try_into().map_err(|_| broken("a frame is cut"))?);
    let length = u32::from_le_bytes(length.try_into().map_err(|_| broken("a frame is cut"))?);
    let length = usize::try_from(length).map_err(|_| broken("a frame is too long"))?;
    if length > LARGEST {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "a frame from Discord is too long to believe",
        ));
    }
    let mut body = vec![0_u8; length];
    read_exact(wire, &mut body, until)?;
    Ok((opcode, body))
}

fn read_exact(wire: &mut dyn Wire, into: &mut [u8], until: Instant) -> io::Result<()> {
    let mut has = 0;
    while has < into.len() {
        let rest = into
            .get_mut(has..)
            .ok_or_else(|| broken("a frame is cut"))?;
        match wire.read(rest, until)? {
            0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            read => has += read,
        }
    }
    Ok(())
}

/// The connection, with what is needed to handshake and to send one activity or clear it.
pub(crate) struct Link {
    wire: Box<dyn Wire>,
    nonce: u64,
}

impl std::fmt::Debug for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Link")
            .field("nonce", &self.nonce)
            .finish_non_exhaustive()
    }
}

impl Link {
    pub(crate) fn over(wire: Box<dyn Wire>) -> Self {
        Self { wire, nonce: 0 }
    }

    fn next(&mut self) -> String {
        self.nonce = self.nonce.wrapping_add(1);
        format!("sung-{}-{}", std::process::id(), self.nonce)
    }

    fn pong(&mut self, body: &[u8], until: Instant) -> io::Result<()> {
        write_frame(self.wire.as_mut(), PONG, body, until)
    }

    fn event(body: &[u8]) -> io::Result<Value> {
        serde_json::from_slice(body)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Discord said what is no JSON"))
    }

    /// Introduces Sung under its application, and waits until Discord says it is ready.
    pub(crate) fn handshake(&mut self, app: &str, until: Instant) -> io::Result<()> {
        let body = json!({"v": 1, "client_id": app}).to_string();
        write_frame(self.wire.as_mut(), HANDSHAKE, body.as_bytes(), until)?;
        let mut read = 0;
        while read < ANSWERS {
            read += 1;
            let (opcode, body) = read_frame(self.wire.as_mut(), until)?;
            match opcode {
                FRAME => {
                    let value = Self::event(&body)?;
                    match value.get("evt").and_then(Value::as_str) {
                        Some("READY") => return Ok(()),
                        Some("ERROR") => {
                            return Err(io::Error::other("Discord refused the connection"));
                        }
                        _ => {}
                    }
                }
                PING => self.pong(&body, until)?,
                CLOSE => return Err(broken("Discord closed the connection")),
                _ => {}
            }
        }
        Err(io::ErrorKind::TimedOut.into())
    }

    /// Shows `activity`, and waits until Discord answers this very request.
    pub(crate) fn set(&mut self, activity: &Activity, pid: u32, until: Instant) -> io::Result<()> {
        let nonce = self.next();
        let body = json!({
            "cmd": "SET_ACTIVITY",
            "args": {"pid": pid, "activity": activity},
            "nonce": nonce,
        })
        .to_string();
        write_frame(self.wire.as_mut(), FRAME, body.as_bytes(), until)?;
        let mut read = 0;
        while read < ANSWERS {
            read += 1;
            let (opcode, body) = read_frame(self.wire.as_mut(), until)?;
            match opcode {
                FRAME => {
                    let value = Self::event(&body)?;
                    if value.get("nonce").and_then(Value::as_str) == Some(nonce.as_str()) {
                        if value.get("evt").and_then(Value::as_str) == Some("ERROR") {
                            return Err(io::Error::other("Discord refused the activity update"));
                        }
                        return Ok(());
                    }
                }
                PING => self.pong(&body, until)?,
                CLOSE => return Err(broken("Discord closed the connection")),
                _ => {}
            }
        }
        Err(io::ErrorKind::TimedOut.into())
    }

    /// Clears what is shown. Discord also clears it when the connection closes, so no answer is
    /// waited for here.
    pub(crate) fn clear(&mut self, pid: u32, until: Instant) -> io::Result<()> {
        let nonce = self.next();
        let body = json!({
            "cmd": "SET_ACTIVITY",
            "args": {"pid": pid, "activity": Value::Null},
            "nonce": nonce,
        })
        .to_string();
        write_frame(self.wire.as_mut(), FRAME, body.as_bytes(), until)
    }

    /// Says goodbye. Best effort, since dropping the connection does the same.
    pub(crate) fn leave(&mut self, until: Instant) -> io::Result<()> {
        write_frame(self.wire.as_mut(), CLOSE, b"{}", until)
    }

    /// Whether Discord is still there. What it said meanwhile is read, and a ping answered, so
    /// nothing piles up while a long song plays. Waits only for the rest of what has begun to come.
    pub(crate) fn alive(&mut self, until: Instant) -> bool {
        self.listen(until).is_ok()
    }

    fn listen(&mut self, until: Instant) -> io::Result<()> {
        let mut read = 0;
        while read < ANSWERS && self.wire.waiting()? {
            read += 1;
            match read_frame(self.wire.as_mut(), until)? {
                (PING, body) => self.pong(&body, until)?,
                (CLOSE, _) => return Err(broken("Discord closed the connection")),
                _ => {}
            }
        }
        Ok(())
    }
}

/// How long a connection may take, in one place so that a test may shorten it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Allow {
    /// From the first attempt at a place to the end of the handshake.
    pub(crate) connect: Duration,
    /// For one place, while others are still to be tried.
    pub(crate) place: Duration,
    /// For one read or write while connected.
    pub(crate) io: Duration,
    /// For the last clear and goodbye, when the worker ends.
    pub(crate) goodbye: Duration,
}

impl Allow {
    pub(crate) const USUAL: Self = Self {
        connect: Duration::from_millis(1500),
        place: Duration::from_millis(400),
        io: Duration::from_millis(1000),
        goodbye: Duration::from_millis(400),
    };
}

#[cfg(test)]
pub(crate) mod mock {
    use std::collections::VecDeque;
    use std::io;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Instant;

    use parking_lot::{Condvar, Mutex};

    use super::Wire;

    /// The most bytes that wait in one direction of the pair before the writer is refused.
    const FULL: usize = 1 << 20;

    #[derive(Debug, Default)]
    struct Channel {
        bytes: Mutex<VecDeque<u8>>,
        ready: Condvar,
        closed: AtomicBool,
    }

    /// One end of two pipes that lead to one another, like a socket pair.
    #[derive(Debug)]
    pub(crate) struct End {
        input: Arc<Channel>,
        output: Arc<Channel>,
    }

    /// The two ends of a connection in memory. What one writes, the other reads.
    pub(crate) fn pair() -> (Box<dyn Wire>, Box<dyn Wire>) {
        let first = Arc::new(Channel::default());
        let second = Arc::new(Channel::default());
        let one = End {
            input: Arc::clone(&first),
            output: Arc::clone(&second),
        };
        let two = End {
            input: second,
            output: first,
        };
        (Box::new(one), Box::new(two))
    }

    impl Drop for End {
        fn drop(&mut self) {
            for channel in [&self.input, &self.output] {
                channel.closed.store(true, Ordering::Release);
                channel.ready.notify_all();
            }
        }
    }

    impl Wire for End {
        fn read(&mut self, into: &mut [u8], until: Instant) -> io::Result<usize> {
            let mut bytes = self.input.bytes.lock();
            loop {
                if !bytes.is_empty() {
                    let mut read = 0;
                    for slot in into.iter_mut() {
                        let Some(byte) = bytes.pop_front() else {
                            break;
                        };
                        *slot = byte;
                        read += 1;
                    }
                    return Ok(read);
                }
                if self.input.closed.load(Ordering::Acquire) {
                    return Ok(0);
                }
                let left = until.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return Err(io::ErrorKind::TimedOut.into());
                }
                let waited = self.input.ready.wait_for(&mut bytes, left);
                if waited.timed_out() && bytes.is_empty() {
                    return Err(io::ErrorKind::TimedOut.into());
                }
            }
        }

        fn write(&mut self, bytes: &[u8], _until: Instant) -> io::Result<()> {
            let mut out = self.output.bytes.lock();
            if self.output.closed.load(Ordering::Acquire) {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            if out.len() + bytes.len() > FULL {
                return Err(io::Error::other("the fake pipe is full"));
            }
            out.extend(bytes);
            drop(out);
            self.output.ready.notify_all();
            Ok(())
        }

        fn waiting(&mut self) -> io::Result<bool> {
            if !self.input.bytes.lock().is_empty() {
                return Ok(true);
            }
            if self.input.closed.load(Ordering::Acquire) {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            Ok(false)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::time::Duration;

    use super::*;

    /// A wire where what is written may be read back.
    #[derive(Debug, Default)]
    struct Memory(VecDeque<u8>);

    impl Wire for Memory {
        fn read(&mut self, into: &mut [u8], _until: Instant) -> io::Result<usize> {
            let mut read = 0;
            for slot in into.iter_mut() {
                let Some(byte) = self.0.pop_front() else {
                    break;
                };
                *slot = byte;
                read += 1;
            }
            Ok(read)
        }

        fn write(&mut self, bytes: &[u8], _until: Instant) -> io::Result<()> {
            self.0.extend(bytes);
            Ok(())
        }

        fn waiting(&mut self) -> io::Result<bool> {
            Ok(!self.0.is_empty())
        }
    }

    #[test]
    fn a_frame_is_its_opcode_its_length_and_its_json() {
        let mut wire = Memory::default();
        let until = Instant::now() + Duration::from_secs(1);
        write_frame(&mut wire, FRAME, br#"{"cmd":"SET_ACTIVITY"}"#, until).unwrap();
        let (opcode, body) = read_frame(&mut wire, until).unwrap();
        assert_eq!(opcode, FRAME);
        assert_eq!(body, br#"{"cmd":"SET_ACTIVITY"}"#);
    }

    #[test]
    fn a_frame_that_claims_to_be_too_long_is_refused_without_reading_it() {
        let mut wire = Memory::default();
        let until = Instant::now() + Duration::from_secs(1);
        let mut head = Vec::new();
        head.extend_from_slice(&FRAME.to_le_bytes());
        head.extend_from_slice(&u32::try_from(LARGEST + 1).unwrap().to_le_bytes());
        wire.write(&head, until).unwrap();
        let error = read_frame(&mut wire, until).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn a_cut_frame_is_an_error_and_not_a_panic() {
        let mut wire = Memory::default();
        let until = Instant::now() + Duration::from_secs(1);
        wire.write(&[1, 0, 0, 0, 9, 0, 0, 0, b'{'], until).unwrap();
        let error = read_frame(&mut wire, until).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
    }

    #[test]
    fn the_handshake_waits_for_ready_and_skips_a_ping() {
        let (client, mut server) = mock::pair();
        let until = Instant::now() + Duration::from_secs(1);
        let answering = std::thread::spawn(move || {
            let (opcode, body) = read_frame(server.as_mut(), until).unwrap();
            assert_eq!(opcode, HANDSHAKE);
            let said: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(said["v"], 1);
            assert_eq!(said["client_id"], "1234");
            write_frame(server.as_mut(), PING, b"[]", until).unwrap();
            write_frame(
                server.as_mut(),
                FRAME,
                br#"{"cmd":"DISPATCH","evt":"READY","data":{}}"#,
                until,
            )
            .unwrap();
            let (opcode, body) = read_frame(server.as_mut(), until).unwrap();
            assert_eq!(opcode, PONG);
            assert_eq!(body, b"[]");
        });
        let mut link = Link::over(client);
        link.handshake("1234", until).unwrap();
        answering.join().unwrap();
    }

    /// Over a real socket, as Discord has one.
    #[cfg(unix)]
    #[test]
    fn a_ping_is_answered_while_nothing_changes_and_does_not_hide_the_end() {
        let home = tempfile::tempdir().unwrap();
        let place = home.path().join("discord-ipc-0");
        let listener = std::os::unix::net::UnixListener::bind(&place).unwrap();
        let until = Instant::now() + Duration::from_secs(5);
        let mut link = Link::over(open(&place, until).unwrap());
        let (mut discord, _) = listener.accept().unwrap();
        assert!(link.alive(until), "nothing was said yet");
        let ping = [&PING.to_le_bytes()[..], &2_u32.to_le_bytes(), b"[]"].concat();
        io::Write::write_all(&mut discord, &ping).unwrap();
        assert!(link.alive(until));
        let mut answer = vec![0; ping.len()];
        io::Read::read_exact(&mut discord, &mut answer).unwrap();
        assert_eq!(answer, [&PONG.to_le_bytes()[..], &ping[4..]].concat());
        // It asks once more and is gone before anybody looks.
        io::Write::write_all(&mut discord, &ping).unwrap();
        drop(discord);
        assert!(!link.alive(until));
    }

    /// Everybody may put a socket into `/tmp`, also one that is called as Discord's.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_socket_of_somebody_else_is_told_nothing() {
        let until = Instant::now() + Duration::from_secs(5);
        let mine = rustix::process::geteuid().as_raw();
        let others = std::fs::read_dir("/proc").unwrap().flatten().find(|one| {
            use std::os::unix::fs::MetadataExt as _;
            one.metadata().is_ok_and(|about| about.uid() != mine)
        });
        // Where a container has one person only there is nobody else to be.
        let Some(other) = others else { return };
        let error = open(&other.path(), until).map(drop).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    }

    #[test]
    fn a_refused_handshake_is_an_error() {
        let (client, mut server) = mock::pair();
        let until = Instant::now() + Duration::from_secs(1);
        let answering = std::thread::spawn(move || {
            let _ = read_frame(server.as_mut(), until).unwrap();
            write_frame(
                server.as_mut(),
                FRAME,
                br#"{"cmd":"DISPATCH","evt":"ERROR","data":{"message":"bad"}}"#,
                until,
            )
            .unwrap();
        });
        let mut link = Link::over(client);
        assert!(link.handshake("1234", until).is_err());
        answering.join().unwrap();
    }

    #[test]
    fn an_update_discord_refuses_is_an_error() {
        let (client, mut server) = mock::pair();
        let until = Instant::now() + Duration::from_secs(1);
        let answering = std::thread::spawn(move || {
            let (opcode, body) = read_frame(server.as_mut(), until).unwrap();
            assert_eq!(opcode, FRAME);
            let asked: Value = serde_json::from_slice(&body).unwrap();
            let nonce = asked["nonce"].as_str().unwrap();
            let answer = json!({
                "cmd": "SET_ACTIVITY",
                "evt": "ERROR",
                "nonce": nonce,
                "data": {"message": "no"},
            })
            .to_string();
            write_frame(server.as_mut(), FRAME, answer.as_bytes(), until).unwrap();
        });
        let mut link = Link::over(client);
        let activity = Activity {
            kind: 2,
            status_display_type: 2,
            details: "A Long Song".into(),
            state: None,
            timestamps: None,
            assets: None,
        };
        let error = link.set(&activity, 1, until).unwrap_err();
        assert!(error.to_string().contains("refused"), "{error}");
        answering.join().unwrap();
    }
}
