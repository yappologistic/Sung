//! Waiting for the network in a way that can be ended.
//!
//! A blocked read, a slow name server and a host that never answers are waited for in short
//! turns, and between two turns the [`Cancel`] of the call is looked at. A call runs from its
//! start to its end on the thread that made it, so the thread carries the switch: the layers
//! below have no other way to be told, because a connection outlives the call that opened it.
//!
//! Looking up a name and connecting are single system calls without an end of their own choosing.
//! Each runs on a thread that is left behind when the call gives up first. It holds nothing but
//! the name or the address, and the system ends it within its own limit.

use std::cell::RefCell;
use std::io::{self, ErrorKind, Read as _, Write as _};
use std::net::{SocketAddr, TcpStream};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use ureq::config::Config;
use ureq::http::Uri;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{
    Buffers, ConnectProxyConnector, ConnectionDetails, Connector, Either, LazyBuffers, NextTimeout,
    RustlsConnector, SocksConnector, Transport,
};
use ureq::{Agent, Error};

use crate::Cancel;

/// How long a wait goes on before the switch is looked at again. Only waits that last wake up.
const TURN: Duration = Duration::from_millis(100);
/// The threads that wait need no more than the resolver of the C library.
const STACK: usize = 256 * 1024;

thread_local! {
    static CURRENT: RefCell<Option<Cancel>> = const { RefCell::new(None) };
}

/// Runs `call`, whose waits end when `cancel` is turned on.
pub(crate) fn during<T>(cancel: &Cancel, call: impl FnOnce() -> T) -> T {
    /// Puts the switch of the call around this one back, also if this one panics.
    struct Back(Option<Cancel>);
    impl Drop for Back {
        fn drop(&mut self) {
            CURRENT.set(self.0.take());
        }
    }
    let _back = Back(CURRENT.replace(Some(cancel.clone())));
    call()
}

fn cancelled() -> bool {
    CURRENT.with_borrow(|cancel| cancel.as_ref().is_some_and(Cancel::is_cancelled))
}

/// The caller turns this into `Cancelled`. The kind is not `Interrupted`, which readers retry.
fn stopped() -> Error {
    Error::Io(io::Error::new(ErrorKind::ConnectionAborted, "cancelled"))
}

/// An agent whose waits end with the call they belong to.
pub(crate) fn agent(config: Config, resolver: impl Resolver + Clone) -> Agent {
    let connector =
        ().chain(SocksConnector::default())
            .chain(ConnectProxyConnector::default())
            .chain(Dial)
            .chain(RustlsConnector::default());
    Agent::with_parts(config, connector, Lookup(resolver))
}

/// Runs `work` on a thread of its own and waits for it.
fn wait_for<T: Send + 'static>(
    limit: NextTimeout,
    work: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> Result<T, Error> {
    let until = Instant::now().checked_add(*limit.after);
    let (done, result) = channel();
    std::thread::Builder::new()
        .name("network".into())
        .stack_size(STACK)
        .spawn(move || {
            // Nobody listens any more when the call gave up.
            let _ = done.send(work());
        })?;
    loop {
        let left = until.map_or(TURN, |until| {
            until.saturating_duration_since(Instant::now())
        });
        match result.recv_timeout(left.min(TURN)) {
            Ok(result) => return Ok(result?),
            Err(RecvTimeoutError::Disconnected) => return Err(Error::ConnectionFailed),
            Err(RecvTimeoutError::Timeout) if cancelled() => return Err(stopped()),
            Err(RecvTimeoutError::Timeout) if left.is_zero() => {
                return Err(Error::Timeout(limit.reason));
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

/// Finds the addresses of a host.
#[derive(Debug)]
struct Lookup<R>(R);

/// The system's own resolver.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct System;

impl Resolver for System {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        _: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, Error> {
        // Without a limit it does not start a thread of its own: this one may take its time.
        DefaultResolver::default().resolve(uri, config, NextTimeout::default())
    }
}

impl<R: Resolver + Clone> Resolver for Lookup<R> {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, Error> {
        let (resolver, uri, config) = (self.0.clone(), uri.clone(), config.clone());
        wait_for(timeout, move || {
            resolver
                .resolve(&uri, &config, NextTimeout::default())
                .map_err(Error::into_io)
        })
    }
}

/// Opens connections.
#[derive(Debug)]
struct Dial;

impl<In: Transport> Connector<In> for Dial {
    type Out = Either<In, Watched>;

    fn connect(
        &self,
        details: &ConnectionDetails<'_>,
        chained: Option<In>,
    ) -> Result<Option<Self::Out>, Error> {
        // A proxy has connected already.
        if let Some(chained) = chained {
            return Ok(Some(Either::A(chained)));
        }
        let stream = dial(&details.addrs, details.timeout)?;
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(TURN))?;
        let buffers = LazyBuffers::new(
            details.config.input_buffer_size(),
            details.config.output_buffer_size(),
        );
        Ok(Some(Either::B(Watched { stream, buffers })))
    }
}

/// Tries the addresses in turn. Each but the last gets half of the time that is left, so that one
/// that never answers does not use up the time of the next.
fn dial(addresses: &[SocketAddr], limit: NextTimeout) -> Result<TcpStream, Error> {
    let started = Instant::now();
    let mut failure = Error::HostNotFound;
    for (index, address) in addresses.iter().copied().enumerate() {
        let left = limit.after.saturating_sub(started.elapsed());
        if left.is_zero() {
            return Err(Error::Timeout(limit.reason));
        }
        let share = if index + 1 == addresses.len() {
            left
        } else {
            left / 2
        };
        let turn = NextTimeout {
            after: share.into(),
            ..limit
        };
        match wait_for(turn, move || TcpStream::connect_timeout(&address, share)) {
            Ok(stream) => return Ok(stream),
            Err(_) if cancelled() => return Err(stopped()),
            Err(error) => failure = error,
        }
    }
    Err(failure)
}

/// A connection whose reads can be ended.
#[derive(Debug)]
struct Watched {
    /// Its reads give up after a [`TURN`].
    stream: TcpStream,
    buffers: LazyBuffers,
}

/// Whether a socket gave up because of its time limit.
fn is_timeout(error: &io::Error) -> bool {
    matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
}

impl Transport for Watched {
    fn buffers(&mut self) -> &mut dyn Buffers {
        &mut self.buffers
    }

    /// Requests are small and fit the system's buffer, so writing does not wait in turns.
    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), Error> {
        let limit = timeout.for_write();
        self.stream
            .set_write_timeout(limit.not_zero().map(|time| *time))?;
        let output = self.buffers.output().get(..amount).unwrap_or_default();
        self.stream.write_all(output).map_err(|error| {
            if is_timeout(&error) {
                Error::Timeout(limit.reason)
            } else {
                error.into()
            }
        })
    }

    fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, Error> {
        let limit = timeout.for_read();
        let started = Instant::now();
        loop {
            if cancelled() {
                return Err(stopped());
            }
            match self.stream.read(self.buffers.input_append_buf()) {
                Ok(read) => {
                    self.buffers.input_appended(read);
                    return Ok(read > 0);
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) if is_timeout(&error) => {}
                Err(error) => return Err(error.into()),
            }
            if started.elapsed() >= *limit.after {
                return Err(Error::Timeout(limit.reason));
            }
        }
    }

    /// An idle connection has nothing to say. One that has is closed or confused.
    fn is_open(&mut self) -> bool {
        let quiet = |stream: &TcpStream| {
            stream.set_nonblocking(true)?;
            let quiet = stream
                .peek(&mut [0])
                .is_err_and(|error| error.kind() == ErrorKind::WouldBlock);
            stream.set_nonblocking(false)?;
            io::Result::Ok(quiet)
        };
        quiet(&self.stream).unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::thread;

    use super::*;
    use crate::client::Limits;
    use crate::{Client, Error as NetError};

    /// Answers after the given time with this address.
    #[derive(Clone, Copy, Debug)]
    struct Slow(Duration, SocketAddr);

    impl Resolver for Slow {
        #[expect(clippy::disallowed_methods, reason = "a name server that is slow")]
        fn resolve(
            &self,
            _: &Uri,
            _: &Config,
            _: NextTimeout,
        ) -> Result<ResolvedSocketAddrs, Error> {
            thread::sleep(self.0);
            let mut found = self.empty();
            found.push(self.1);
            Ok(found)
        }
    }

    const LIMITS: Limits = Limits {
        bytes: 100,
        time: Duration::from_secs(20),
    };

    /// How long a call takes that is cancelled after 200 ms.
    fn cancelled_after(client: &Client, url: &str) -> Duration {
        let cancel = Cancel::new();
        let stop = cancel.clone();
        let begin = Instant::now();
        let stopper = thread::spawn(move || {
            Cancel::new().wait(Duration::from_millis(200));
            stop.cancel();
        });
        let result = client.get(url, LIMITS, &cancel);
        stopper.join().unwrap();
        assert!(matches!(result, Err(NetError::Cancelled)), "{result:?}");
        begin.elapsed()
    }

    #[test]
    fn a_slow_name_server_does_not_hold_a_cancelled_call() {
        let nobody = "127.0.0.1:9".parse().unwrap();
        let client = Client::with_resolver("test", Slow(Duration::from_secs(6), nobody));
        let took = cancelled_after(&client, "http://music.test/");
        assert!(took < Duration::from_millis(600), "{took:?}");
    }

    #[test]
    fn a_host_that_never_picks_up_does_not_hold_a_cancelled_call() {
        // A listener whose queue is full ignores further connections.
        let full = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = full.local_addr().unwrap();
        let mut queue = Vec::new();
        while let Ok(stream) = TcpStream::connect_timeout(&address, Duration::from_millis(50)) {
            queue.push(stream);
            assert!(queue.len() < 10_000);
        }
        let client = Client::with_resolver("test", Slow(Duration::ZERO, address));
        let took = cancelled_after(&client, "http://music.test/");
        assert!(took < Duration::from_millis(600), "{took:?}");
    }

    #[test]
    fn an_address_that_does_not_answer_leaves_time_for_the_next() {
        let full = TcpListener::bind("127.0.0.1:0").unwrap();
        let dead = full.local_addr().unwrap();
        let mut queue = Vec::new();
        while let Ok(stream) = TcpStream::connect_timeout(&dead, Duration::from_millis(50)) {
            queue.push(stream);
        }
        let good = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = good.local_addr().unwrap();
        let limit = NextTimeout {
            after: Duration::from_millis(600).into(),
            ..NextTimeout::default()
        };
        let stream = dial(&[dead, address], limit).unwrap();
        assert_eq!(stream.peer_addr().unwrap(), address);
    }
}
