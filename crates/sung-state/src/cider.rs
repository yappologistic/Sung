//! What is kept about Cider, and how it is doing.

use std::io;
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sung_cider::{Account, Connection, Remote, address};
use sung_language::tr;
use sung_model::{Cider as View, Link, Problem, Secret};
use sung_net::Client;
use sung_store::{Secrets, StoreError};

use crate::core::Message;

/// The name of its file among the secrets.
const NAME: &str = "cider";
/// How soon a Cider that was not there is looked for again.
const AGAIN: Duration = Duration::from_secs(20);

/// The file. It has no `Debug`, because of the token.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    address: String,
    token: Option<String>,
    /// Its autoplay was turned off by us and has to be turned on again.
    owes_autoplay: bool,
}

pub(crate) struct Cider {
    secrets: Secrets,
    kept: Option<Kept>,
    connection: Connection,
    inbox: Sender<Message>,
    view: View,
    /// When it was looked for last.
    tried: Instant,
}

impl std::fmt::Debug for Cider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cider")
            .field("view", &self.view)
            .finish_non_exhaustive()
    }
}

impl Cider {
    pub(crate) fn new(secrets: Secrets, client: Client, inbox: Sender<Message>) -> Self {
        let links = inbox.clone();
        let connection = Connection::new(client, move |link| {
            let _ = links.send(Message::Link(link));
        });
        let mut cider = Self {
            kept: secrets
                .read(NAME)
                .filter(|kept: &Kept| address(&kept.address).is_some()),
            secrets,
            connection,
            inbox,
            view: View::default(),
            tried: Instant::now(),
        };
        cider.look();
        cider
    }

    /// Shows what is kept.
    fn look(&mut self) {
        self.view = self.kept.as_ref().map_or_else(View::default, |kept| View {
            link: Link::Connecting,
            address: kept.address.as_str().into(),
            has_token: kept.token.is_some(),
        });
    }

    pub(crate) fn view(&self) -> &View {
        &self.view
    }

    /// For the pages.
    pub(crate) fn connection(&self) -> Connection {
        self.connection.clone()
    }

    /// Connects to the Cider that is kept, if any. What comes back plays its songs.
    pub(crate) fn start(&mut self) -> io::Result<Option<Remote>> {
        self.tried = Instant::now();
        let account = self.kept.as_ref().map(|kept| Account {
            address: kept.address.as_str().into(),
            token: kept.token.as_deref().map(Secret::new),
        });
        if account.is_none() {
            return Ok(None);
        }
        self.connection.set(account);
        let events = self.inbox.clone();
        let remote = Remote::start(self.connection(), move |event| {
            let _ = events.send(Message::Cider(event));
        })?;
        remote.reach();
        if self.kept.as_ref().is_some_and(|kept| kept.owes_autoplay) {
            remote.restore();
        }
        Ok(Some(remote))
    }

    /// Chooses the Cider to use. `None` is what it was before. Fails if that is no address or
    /// cannot be kept, and then nothing has changed.
    pub(crate) fn choose(
        &mut self,
        typed: Option<&str>,
        token: Option<&Secret>,
    ) -> Result<(), Problem> {
        let before = self.kept.clone();
        let address = match typed.filter(|typed| !typed.trim().is_empty()) {
            Some(typed) => address(typed)
                .ok_or_else(|| Problem::Other(tr!("that is not an address").into()))?,
            None => before
                .as_ref()
                .map_or_else(|| View::ADDRESS.into(), |kept| kept.address.as_str().into()),
        };
        let before = before.unwrap_or_default();
        let same = *address == *before.address;
        let token = match token {
            Some(token) => Some(token.reveal().to_owned()).filter(|token| !token.is_empty()),
            // One program's token is nobody else's business.
            None => before.token.filter(|_| same),
        };
        let kept = Kept {
            address: address.to_string(),
            token,
            owes_autoplay: before.owes_autoplay && same,
        };
        self.secrets
            .write(NAME, &kept)
            .map_err(|error| not_kept(&error))?;
        self.kept = Some(kept);
        self.look();
        Ok(())
    }

    /// Forgets it.
    pub(crate) fn forget(&mut self) -> Result<(), Problem> {
        self.secrets
            .forget(NAME)
            .map_err(|error| not_kept(&error))?;
        self.kept = None;
        self.look();
        self.connection.set(None);
        Ok(())
    }

    /// It could not be connected to, because what was typed cannot be used.
    pub(crate) fn refuse(&mut self, problem: Problem) {
        self.view.link = Link::Failed(problem);
    }

    /// The connection says how it is doing. Returns whether it works since.
    pub(crate) fn told(&mut self, link: Link) -> bool {
        // An answer from before it was forgotten, or before another was chosen.
        let is_late = self.kept.is_none() != (link == Link::Off);
        let works = link == Link::Ready && !is_late;
        if !is_late {
            self.view.link = link;
        }
        works
    }

    /// Whether to look for a Cider again that was not there.
    pub(crate) fn is_worth_a_look(&mut self) -> bool {
        let worth = self.view.link == Link::Absent && self.tried.elapsed() >= AGAIN;
        if worth {
            self.tried = Instant::now();
        }
        worth
    }

    /// Remembers that its autoplay has to be turned on again, or that this is done.
    pub(crate) fn owes(&mut self, owes: bool) -> Result<(), StoreError> {
        let Some(kept) = &mut self.kept else {
            return Ok(());
        };
        kept.owes_autoplay = owes;
        self.secrets.write(NAME, kept)
    }
}

fn not_kept(error: &StoreError) -> Problem {
    let text: Arc<str> = tr!("it cannot be saved: {error}", error).into();
    Problem::Other(text)
}
