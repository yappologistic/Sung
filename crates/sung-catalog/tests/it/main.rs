//! `sung-catalog` with the real helper program, whose libraries are replaced by a small invented
//! catalogue (`tests/modules`).

#![expect(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::unreachable,
    reason = "helpers here are only called by tests, where a failure should stop the test"
)]

mod answers;
mod direct;
mod explore;
mod extra;
mod helper;
mod live;
mod podcasts;
mod searches;
mod site;
mod soak;
mod sound;

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use sung_catalog::{Catalog, Config, Error, IDLE, Part, Ticket};
use sung_net::Client;
use sung_testkit::children;

use site::Site;

const PATIENCE: Duration = Duration::from_secs(20);

fn modules() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/modules")
}

fn open(directory: &Path, modules: PathBuf) -> Catalog {
    Catalog::new(Config {
        client: Client::new("test"),
        sound_site: None,
        python: sung_process::python(),
        directory: directory.to_owned(),
        modules: Some(modules),
        renewed: None,
        idle: IDLE,
        site: None,
    })
    .unwrap()
}

/// The same with a stand-in for the site, which is asked first. Without modules there is no helper
/// after it.
fn open_at(site: &Site, directory: &Path, modules: Option<PathBuf>) -> Catalog {
    let python = if modules.is_some() {
        sung_process::python()
    } else {
        "/no/such/python3".into()
    };
    Catalog::new(Config {
        client: Client::new("test"),
        sound_site: None,
        python,
        directory: directory.to_owned(),
        modules,
        renewed: None,
        idle: IDLE,
        site: Some(site.address.clone()),
    })
    .unwrap()
}

type Answer<T> = Result<T, Error>;

/// Asks, and gives back where the answer will arrive.
fn begin<T: Send + 'static, G>(
    ask: impl FnOnce(Box<dyn FnMut(Answer<T>) + Send>) -> G,
) -> (G, Receiver<Answer<T>>) {
    let (sender, inbox) = channel();
    let ticket = ask(Box::new(move |answer| {
        sender.send(answer).ok();
    }));
    (ticket, inbox)
}

/// Asks and waits.
fn wait<T: Send + 'static, G>(
    ask: impl FnOnce(Box<dyn FnMut(Answer<T>) + Send>) -> G,
) -> Answer<T> {
    let (_ticket, inbox) = begin(ask);
    inbox.recv_timeout(PATIENCE).unwrap()
}

/// Asks for something that comes in parts and waits for the last of them.
fn all<T: Send + 'static>(
    ask: impl FnOnce(Box<dyn FnMut(Answer<Part<T>>) + Send>) -> Ticket,
) -> Vec<Part<T>> {
    let (_ticket, inbox) = begin(ask);
    let mut parts = Vec::new();
    while parts.last().is_none_or(|part: &Part<T>| !part.is_last) {
        parts.push(inbox.recv_timeout(PATIENCE).unwrap().unwrap());
    }
    parts
}

/// The helpers that run. This process starts nothing else.
fn helpers() -> Vec<u32> {
    children(std::process::id(), None).unwrap()
}
