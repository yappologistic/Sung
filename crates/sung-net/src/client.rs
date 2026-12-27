//! The connection pool and requests whose answer fits in memory.

use std::fmt;
use std::io::Read as _;
use std::net::IpAddr;
use std::time::Duration;

use ureq::http::{Response, Uri};
use ureq::unversioned::resolver::Resolver;
use ureq::{Agent, Body, BodyReader, RequestBuilder};

use crate::patient::{self, during};
use crate::{Cancel, Error};

/// How long a connection may stay silent before it counts as broken.
pub const READ_TIMEOUT: Duration = Duration::from_secs(8);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(8);
/// Tries for a request that failed in a way that may pass.
pub(crate) const TRIES: u32 = 3;
/// The pause before the second try. It doubles for the third.
const FIRST_PAUSE: Duration = Duration::from_millis(400);
/// A server that asks for a longer pause than this gets its way: the error is returned.
const LONGEST_PAUSE: Duration = Duration::from_secs(3);
/// How many idle connections stay open to one server and to all. These are what the library
/// recommends.
const CONNECTIONS: usize = 3;
const MOST_CONNECTIONS: usize = 10;
/// How long a connection without a request is kept. The next song is a few minutes away, and a new
/// connection costs three trips to the server. The large sites close theirs after four minutes, and
/// one that they closed is not used again.
const IDLE: Duration = Duration::from_mins(3);
pub(crate) const PIECE: usize = 32 * 1024;
/// How much a connection holds of what comes and as much again of what goes, twice where it is
/// encrypted, and for as long as it stays open. The library takes 128 KiB for each, which makes
/// half a megabyte for a connection that waits for its next question. The head of an answer has to
/// fit in one, as has each line of the head of a question: servers stop at 8 to 16 KiB.
const BUFFER: usize = 32 * 1024;

/// How much an answer may cost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The most bytes to accept.
    pub bytes: u64,
    /// The most time for one try, from connecting to the last byte.
    pub time: Duration,
}

/// One question to a server that wants more than an address.
#[derive(Clone, Copy, Debug)]
pub struct Question<'a> {
    /// The address.
    pub url: &'a str,
    /// Names and values. They may hold a token, so errors never quote them.
    pub headers: &'a [(&'a str, &'a str)],
    /// What is to happen there.
    pub method: Method<'a>,
}

/// What a [`Question`] does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method<'a> {
    /// It only asks.
    Get,
    /// It sends this.
    Post(&'a [u8]),
    /// It has something removed.
    Delete,
}

/// What a server said, and what it wants to be told with the next question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    /// The answer.
    pub body: Vec<u8>,
    /// The cookies it sets, each `name=value`, without their conditions.
    pub cookies: Vec<String>,
}

/// An answer that is still on its way. Once all of it was read, its connection is kept for the next
/// question; dropped before, it is closed.
pub struct Arriving {
    /// What has come so far.
    pub reply: Reply,
    reader: BodyReader<'static>,
    limit: u64,
}

impl fmt::Debug for Arriving {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Arriving").finish_non_exhaustive()
    }
}

impl Arriving {
    fn new(response: Response<Body>, limit: u64) -> Result<Self, Error> {
        let body = response.into_body();
        let announced = body.content_length().unwrap_or(0);
        if announced > limit {
            return Err(Error::TooLarge(limit));
        }
        Ok(Self {
            reply: Reply {
                body: Vec::with_capacity(usize::try_from(announced).unwrap_or(0)),
                cookies: Vec::new(),
            },
            reader: body.into_reader(),
            limit,
        })
    }

    /// Waits for more of it. Returns whether there was some, which is not so at its end.
    pub fn goes_on(&mut self, cancel: &Cancel) -> Result<bool, Error> {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let body = &mut self.reply.body;
        let have = body.len();
        body.resize(have + PIECE, 0);
        let room = body.get_mut(have..).unwrap_or_default();
        let read = during(cancel, || self.reader.read(room));
        body.truncate(have + *read.as_ref().unwrap_or(&0));
        let read = read.map_err(|error| Error::from_read(error).unless(cancel))?;
        if body.len() as u64 > self.limit {
            return Err(Error::TooLarge(self.limit));
        }
        Ok(read > 0)
    }
}

/// Opens connections and keeps idle ones for the next request. Clones share them.
#[derive(Clone, Debug)]
pub struct Client {
    agent: Agent,
}

impl Client {
    /// A client that calls itself `user_agent`, unless a request brings its own.
    pub fn new(user_agent: &str) -> Self {
        Self::with_resolver(user_agent, patient::System)
    }

    /// The same for a server that is asked again and again: up to `connections` stay open to it
    /// for `idle` after their last answer. Opening one takes three round trips.
    pub fn keeping(user_agent: &str, connections: usize, idle: Duration) -> Self {
        Self::made(user_agent, patient::System, connections, idle)
    }

    /// A client that finds hosts in its own way.
    pub(crate) fn with_resolver(user_agent: &str, resolver: impl Resolver + Clone) -> Self {
        Self::made(user_agent, resolver, CONNECTIONS, IDLE)
    }

    fn made(
        user_agent: &str,
        resolver: impl Resolver + Clone,
        connections: usize,
        idle: Duration,
    ) -> Self {
        let config = Agent::config_builder()
            .max_idle_connections(connections.max(MOST_CONNECTIONS))
            .max_idle_connections_per_host(connections)
            .max_idle_age(idle)
            .input_buffer_size(BUFFER)
            .output_buffer_size(BUFFER)
            .max_response_header_size(BUFFER)
            .user_agent(user_agent)
            // Statuses are looked at here, because some carry `Retry-After`.
            .http_status_as_error(false)
            .timeout_resolve(Some(CONNECT_TIMEOUT))
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .timeout_per_read(Some(READ_TIMEOUT))
            .timeout_per_write(Some(READ_TIMEOUT))
            .max_redirects(5)
            .build();
        Self {
            agent: patient::agent(config, resolver),
        }
    }

    /// Fetches a small answer. A failure that may pass is tried again, twice at most, after a
    /// short pause.
    pub fn get(&self, url: &str, limits: Limits, cancel: &Cancel) -> Result<Vec<u8>, Error> {
        during(cancel, || {
            with_tries(cancel, || {
                let response = self.send(url, &[], Some(limits.time), cancel)?;
                read_all(response, limits.bytes, cancel)
            })
        })
    }

    /// Asks once. Something may have happened there although the answer did not arrive, so whether
    /// to ask again is for the caller to know. It is not sent on to another address either: that
    /// would give away the headers.
    pub fn ask(
        &self,
        question: &Question<'_>,
        limits: Limits,
        cancel: &Cancel,
    ) -> Result<Vec<u8>, Error> {
        self.converse(question, limits, cancel)
            .map(|reply| reply.body)
    }

    /// Asks once, as [`Self::ask`] does, and tells which cookies came with the answer.
    pub fn converse(
        &self,
        question: &Question<'_>,
        limits: Limits,
        cancel: &Cancel,
    ) -> Result<Reply, Error> {
        let mut answer = self.begin(question, limits, cancel)?;
        while answer.goes_on(cancel)? {}
        Ok(answer.reply)
    }

    /// Asks once, as [`Self::converse`] does, and returns when the answer begins.
    pub fn begin(
        &self,
        question: &Question<'_>,
        limits: Limits,
        cancel: &Cancel,
    ) -> Result<Arriving, Error> {
        during(cancel, || {
            let response = match question.method {
                Method::Get => {
                    let request = with(self.agent.get(question.url), question.headers);
                    once(request, question.url, limits.time).call()
                }
                Method::Post(body) => {
                    let request = with(self.agent.post(question.url), question.headers);
                    once(request, question.url, limits.time).send(body)
                }
                Method::Delete => {
                    let request = with(self.agent.delete(question.url), question.headers);
                    once(request, question.url, limits.time).call()
                }
            };
            let response = response.map_err(|error| Error::from_ureq(error).unless(cancel))?;
            let response = successful(response)?;
            let cookies = response.headers().get_all("set-cookie").iter();
            let cookies = cookies
                .filter_map(|cookie| cookie.to_str().ok()?.split(';').next())
                .map(|cookie| cookie.trim().to_owned())
                .collect();
            let mut answer = Arriving::new(response, limits.bytes)?;
            answer.reply.cookies = cookies;
            Ok(answer)
        })
    }

    /// One request, whose status is a success.
    pub(crate) fn send(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        time: Option<Duration>,
        cancel: &Cancel,
    ) -> Result<Response<Body>, Error> {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let response = direct(with(self.agent.get(url), headers), url)
            .config()
            .timeout_global(time)
            .build()
            .call()
            .map_err(|error| Error::from_ureq(error).unless(cancel))?;
        successful(response)
    }
}

fn with<B>(mut request: RequestBuilder<B>, headers: &[(&str, &str)]) -> RequestBuilder<B> {
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    request
}

/// A request to a program on this computer goes there and not to a proxy, which could not reach it
/// and would be told its token.
fn direct<B>(request: RequestBuilder<B>, url: &str) -> RequestBuilder<B> {
    if is_here(url) {
        request.config().proxy(None).build()
    } else {
        request
    }
}

/// Whether an address is one of this computer.
fn is_here(url: &str) -> bool {
    let address = url.parse::<Uri>().ok();
    let host = address.as_ref().and_then(Uri::host).unwrap_or_default();
    let number = host.trim_start_matches('[').trim_end_matches(']');
    host.eq_ignore_ascii_case("localhost")
        || number.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// A request that takes at most `time` and goes nowhere else.
fn once<B>(request: RequestBuilder<B>, url: &str, time: Duration) -> RequestBuilder<B> {
    direct(request, url)
        .config()
        .timeout_global(Some(time))
        .max_redirects(0)
        .max_redirects_will_error(false)
        .build()
}

fn successful(response: Response<Body>) -> Result<Response<Body>, Error> {
    if response.status().is_success() {
        return Ok(response);
    }
    Err(Error::Status {
        code: response.status().as_u16(),
        retry_after: header(&response, "retry-after")
            .and_then(|seconds| seconds.parse().ok())
            .map(Duration::from_secs),
    })
}

/// Runs `attempt` until it works, fails for good or has had [`TRIES`].
pub(crate) fn with_tries<T>(
    cancel: &Cancel,
    mut attempt: impl FnMut() -> Result<T, Error>,
) -> Result<T, Error> {
    let mut pause = FIRST_PAUSE;
    for _ in 1..TRIES {
        let error = match attempt() {
            Err(error) if error.is_temporary() => error,
            settled => return settled,
        };
        if let Error::Status {
            retry_after: Some(asked),
            ..
        } = &error
        {
            if *asked > LONGEST_PAUSE {
                return Err(error);
            }
            pause = pause.max(*asked);
        }
        if cancel.wait(pause) {
            return Err(Error::Cancelled);
        }
        pause *= 2;
    }
    attempt()
}

pub(crate) fn header<'a>(response: &'a Response<Body>, name: &str) -> Option<&'a str> {
    response.headers().get(name)?.to_str().ok()
}

fn read_all(response: Response<Body>, limit: u64, cancel: &Cancel) -> Result<Vec<u8>, Error> {
    let mut answer = Arriving::new(response, limit)?;
    while answer.goes_on(cancel)? {}
    Ok(answer.reply.body)
}

#[cfg(test)]
mod tests {
    use super::is_here;

    #[test]
    fn this_computer_has_several_names() {
        for url in [
            "http://localhost:10767/api",
            "http://LOCALHOST",
            "http://127.0.0.1:1/x?y",
            "http://127.9.9.9",
            "https://[::1]:80/",
        ] {
            assert!(is_here(url), "{url}");
        }
        for url in [
            "http://localhost.example.org",
            "http://127.0.0.1.example.org",
            "http://192.168.1.2",
            "http://[fd00::1]",
            "http://example.org/localhost",
            "no address",
            "",
        ] {
            assert!(!is_here(url), "{url}");
        }
    }
}
