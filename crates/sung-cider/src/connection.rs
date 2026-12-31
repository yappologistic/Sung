//! Asking Cider, and knowing whether it is there.

use std::fmt::Write as _;
use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use sung_language::tr;
use sung_model::{Link, Problem, Secret};
use sung_net::{Cancel, Client, Limits, Method, Question};

/// The most an answer may hold. A page of a hundred songs is a tenth of a megabyte.
const LARGEST: u64 = 16 * 1024 * 1024;
/// Cider answers for itself at once, because it is on this computer.
const OWN: Duration = Duration::from_secs(4);
/// What it passes on waits for Apple.
const PASSED_ON: Duration = Duration::from_secs(20);
/// How often somebody who waits for another's attempt to connect looks whether to go on waiting.
const TURN: Duration = Duration::from_millis(50);

/// Why Cider did not do what it was asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Trouble {
    /// The caller ended it.
    #[error("cancelled")]
    Cancelled,
    /// Nobody answers there.
    #[error("{}", tr!("Cider does not answer. Open it, and turn on its API under Settings, Connectivity"))]
    Absent,
    /// It wants another token.
    #[error("{}", tr!("Cider does not accept the token"))]
    Refused,
    /// Cider works and Apple Music does not.
    #[error("{}", tr!("Apple Music does not answer through Cider. Is it signed in there?"))]
    Silent,
    /// It is something else that answers.
    #[error("{}", tr!("this address does not answer as Cider does"))]
    Stranger,
    /// Cider has no such song or page.
    #[error("{}", tr!("Apple Music does not have it any more"))]
    Gone,
    /// It was asked to play a song and did not.
    #[error("{}", tr!("Cider did not start the song. Is Apple Music signed in there?"))]
    NotStarted,
}

impl From<Trouble> for Problem {
    fn from(trouble: Trouble) -> Self {
        match trouble {
            Trouble::Gone => Self::Unavailable,
            other => Self::Other(other.to_string().into()),
        }
    }
}

impl From<Trouble> for Link {
    fn from(trouble: Trouble) -> Self {
        match trouble {
            Trouble::Absent => Self::Absent,
            Trouble::Refused => Self::Refused,
            other => Self::Failed(other.into()),
        }
    }
}

/// Where Cider is and what lets us in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    /// As [`address`] returns it.
    pub address: Arc<str>,
    /// `None` for a Cider that wants none.
    pub token: Option<Secret>,
}

/// An address as a person types it, in the form that is kept: `http://host:port`. `None` if it
/// cannot be one.
pub fn address(typed: &str) -> Option<Arc<str>> {
    let typed = typed.trim();
    let (scheme, rest) = typed.split_once("://").unwrap_or(("http", typed));
    let rest = rest.trim_end_matches('/');
    let host = rest.split('/').next().unwrap_or_default();
    let odd =
        |letter: char| letter.is_whitespace() || letter.is_control() || "@?#".contains(letter);
    let name = host.split(':').next().unwrap_or_default();
    let fits = matches!(scheme, "http" | "https") && !name.is_empty() && !rest.contains(odd);
    fits.then(|| format!("{scheme}://{rest}").into())
}

/// A Cider that let us in.
#[derive(Clone, Debug)]
pub(crate) struct Api {
    client: Client,
    account: Account,
    /// The country, which every address in Apple's catalogue names.
    storefront: Arc<str>,
}

/// What Cider answers, inside or without Apple's own.
#[derive(serde::Deserialize)]
struct PassedOn<T> {
    data: T,
}

/// The countries of the person's account, of which there is one.
#[derive(serde::Deserialize)]
struct Fronts {
    data: Vec<Front>,
}

#[derive(serde::Deserialize)]
struct Front {
    id: String,
}

impl Api {
    /// Sends `body`, or only asks.
    fn call(
        &self,
        path: &str,
        body: Option<&Value>,
        time: Duration,
        cancel: &Cancel,
    ) -> Result<Vec<u8>, Trouble> {
        let body = body.map(Value::to_string);
        let mut headers = vec![
            ("Accept", "application/json"),
            ("Content-Type", "application/json"),
        ];
        if let Some(token) = &self.account.token {
            headers.push(("apptoken", token.reveal()));
        }
        let question = Question {
            url: &format!("{}{path}", self.account.address),
            headers: &headers,
            method: body
                .as_deref()
                .map_or(Method::Get, |body| Method::Post(body.as_bytes())),
        };
        let bytes = LARGEST;
        self.client
            .ask(&question, Limits { bytes, time }, cancel)
            .map_err(|error| match error {
                sung_net::Error::Cancelled => Trouble::Cancelled,
                sung_net::Error::Offline(_) => Trouble::Absent,
                sung_net::Error::Status { code, .. } => match code {
                    401 | 403 => Trouble::Refused,
                    404 => Trouble::Gone,
                    _ => Trouble::Silent,
                },
                _ => Trouble::Stranger,
            })
    }

    /// A question that Cider answers itself. `None` is an empty answer.
    pub(crate) fn get<T: DeserializeOwned>(
        &self,
        what: &str,
        cancel: &Cancel,
    ) -> Result<Option<T>, Trouble> {
        let path = format!("/api/v1/playback/{what}");
        let answer = self.call(&path, None, OWN, cancel)?;
        if answer.trim_ascii().is_empty() {
            return Ok(None);
        }
        serde_json::from_slice(&answer)
            .map(Some)
            .map_err(|_| Trouble::Stranger)
    }

    /// Something to do. What it answers says nothing.
    pub(crate) fn post(&self, what: &str, body: &Value, cancel: &Cancel) -> Result<(), Trouble> {
        let path = format!("/api/v1/playback/{what}");
        self.call(&path, Some(body), OWN, cancel).map(drop)
    }

    /// Asks Apple. `path` starts with `/v1/`.
    pub(crate) fn apple<T: DeserializeOwned>(
        &self,
        path: &str,
        cancel: &Cancel,
    ) -> Result<T, Trouble> {
        let body = json!({ "path": path });
        let answer = self.call("/api/v1/amapi/run-v3", Some(&body), PASSED_ON, cancel)?;
        serde_json::from_slice::<PassedOn<T>>(&answer)
            .map(|answer| answer.data)
            .map_err(|_| Trouble::Silent)
    }

    /// An address in the catalogue of the person's country.
    pub(crate) fn catalogue(&self, rest: &str) -> String {
        format!("/v1/catalog/{}{rest}", self.storefront)
    }
}

/// Text inside an address.
pub(crate) fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            // Writing to a string cannot fail.
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// What everybody who asks shares.
#[derive(Debug, Default)]
struct State {
    account: Option<Account>,
    /// `Some` while it works.
    api: Option<Api>,
}

/// The way to Cider. It connects when somebody asks for something, also after Cider was closed
/// and opened again. Every call blocks. Clones are the same connection.
#[derive(Clone)]
pub struct Connection {
    client: Client,
    state: Arc<Mutex<State>>,
    /// Held while somebody connects, so that two do not do it at once.
    connecting: Arc<Mutex<()>>,
    tell: Arc<dyn Fn(Link) + Send + Sync>,
}

impl std::fmt::Debug for Connection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Connection")
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

impl Connection {
    /// A connection to nowhere yet. `tell` hears how it is doing, on the thread that found out.
    pub fn new(client: Client, tell: impl Fn(Link) + Send + Sync + 'static) -> Self {
        Self {
            client,
            state: Arc::default(),
            connecting: Arc::default(),
            tell: Arc::new(tell),
        }
    }

    /// Uses another account, or none. It is only tried when somebody asks for something, or by
    /// [`Self::reach`].
    pub fn set(&self, account: Option<Account>) {
        let is_off = account.is_none();
        *self.state.lock() = State { account, api: None };
        if is_off {
            (self.tell)(Link::Off);
        }
    }

    /// Connects unless that is done.
    pub fn reach(&self, cancel: &Cancel) -> Result<(), Trouble> {
        self.api(cancel).map(drop)
    }

    pub(crate) fn api(&self, cancel: &Cancel) -> Result<Api, Trouble> {
        let _turn = loop {
            if let Some(api) = &self.state.lock().api {
                return Ok(api.clone());
            }
            if cancel.is_cancelled() {
                return Err(Trouble::Cancelled);
            }
            if let Some(turn) = self.connecting.try_lock_for(TURN) {
                break turn;
            }
        };
        // The one before may have done it.
        let account = {
            let state = self.state.lock();
            if let Some(api) = &state.api {
                return Ok(api.clone());
            }
            state.account.clone().ok_or(Trouble::Absent)?
        };
        (self.tell)(Link::Connecting);
        let answer = self.connect(account.clone(), cancel);
        let mut state = self.state.lock();
        // Another account was chosen meanwhile, and says how it is doing itself.
        if state.account.as_ref() != Some(&account) {
            return Err(Trouble::Cancelled);
        }
        if let Ok(api) = &answer {
            state.api = Some(api.clone());
        }
        drop(state);
        (self.tell)(match &answer {
            Ok(_) => Link::Ready,
            // Nobody waits for it any more. It is tried when somebody does.
            Err(Trouble::Cancelled) => Link::Absent,
            Err(trouble) => (*trouble).into(),
        });
        answer
    }

    fn connect(&self, account: Account, cancel: &Cancel) -> Result<Api, Trouble> {
        let mut api = Api {
            client: self.client.clone(),
            account,
            storefront: "us".into(),
        };
        let path = "/api/v1/playback/active";
        api.call(path, None, OWN, cancel)
            .map_err(|trouble| match trouble {
                Trouble::Gone | Trouble::Silent => Trouble::Stranger,
                other => other,
            })?;
        let fronts: Fronts = api.apple("/v1/me/storefront", cancel)?;
        // It becomes a part of addresses.
        let front = fronts.data.into_iter().next().map(|front| front.id);
        if let Some(front) = front.filter(|id| id.bytes().all(|byte| byte.is_ascii_alphanumeric()))
        {
            api.storefront = front.into();
        }
        Ok(api)
    }

    /// Does something with a connection, and remembers if it is lost.
    pub(crate) fn with<T>(
        &self,
        cancel: &Cancel,
        work: impl FnOnce(&Api) -> Result<T, Trouble>,
    ) -> Result<T, Trouble> {
        let api = self.api(cancel)?;
        let answer = work(&api);
        if let Err(trouble @ (Trouble::Absent | Trouble::Refused)) = answer {
            let mut state = self.state.lock();
            let was_used = state.account.as_ref() == Some(&api.account);
            if was_used && state.api.take().is_some() {
                drop(state);
                (self.tell)(trouble.into());
            }
        }
        answer
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_taken_as_people_type_it() {
        for (typed, kept) in [
            ("http://localhost:10767", "http://localhost:10767"),
            (" localhost:10767/ ", "http://localhost:10767"),
            ("https://music.home/cider//", "https://music.home/cider"),
            ("192.168.1.4:10767", "http://192.168.1.4:10767"),
        ] {
            assert_eq!(address(typed).as_deref(), Some(kept), "{typed}");
        }
        for typed in [
            "",
            " ",
            "http://",
            "ftp://localhost",
            "file:///etc/passwd",
            "http://a b",
            "http://:80",
            "http://me:secret@localhost",
            "http://localhost?x=1",
            "http://localhost#x",
            "http://localhost\r\nHost: elsewhere",
        ] {
            assert_eq!(address(typed), None, "{typed}");
        }
    }

    #[test]
    fn nothing_that_is_typed_leaves_its_place_in_an_address() {
        assert_eq!(escaped("a b&c=ü/../#"), "a%20b%26c%3D%C3%BC%2F..%2F%23");
    }
}
