//! A player in the desktop, and what is asked of it.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use parking_lot::Mutex;
use sung_desktop::{Board, Identity, Presence, Wish};
use sung_model::{Command, DeskChoice, Player, Setting, Snapshot};

pub(crate) const WAIT: Duration = Duration::from_secs(5);
pub(crate) const WHO: Identity = Identity {
    bus_name: "sung_test",
    name: "Sung",
    desktop_entry: "sung-test",
};

pub(crate) type Served = (Presence, Board, Receiver<Command>, Receiver<Wish>);

/// Hands on what is asked.
pub(crate) fn inbox<T: Send + 'static>() -> (impl Fn(T) + Send + Sync + 'static, Receiver<T>) {
    let (send, asked) = channel();
    let send = Mutex::new(send);
    let tell = move |what| {
        let _ = send.lock().send(what);
    };
    (tell, asked)
}

/// The file of every cover. Nobody opens it.
pub(crate) const COVER: &str = "/tmp/a cover.jpg";

/// The same where somebody chose this for the desktop.
pub(crate) fn with_choice(from: &Snapshot, choice: DeskChoice) -> Snapshot {
    let mut snapshot = from.clone();
    Arc::make_mut(&mut snapshot.settings).apply(Setting::Desk(choice));
    snapshot
}

pub(crate) fn with_player(from: &Snapshot, change: impl FnOnce(&mut Player)) -> Snapshot {
    let mut snapshot = from.clone();
    change(Arc::make_mut(&mut snapshot.player));
    snapshot
}

/// Another song in the player, as the next row of the queue. macOS announces none to a test.
#[cfg(not(target_os = "macos"))]
pub(crate) fn on_row(from: &Snapshot, row: usize, title: &str) -> Snapshot {
    let mut now = with_player(from, |player| {
        player.status = sung_model::Status::Playing;
        let track = Arc::make_mut(player.track.as_mut().unwrap());
        track.title = title.into();
    });
    Arc::make_mut(&mut now.queue).current = Some(row);
    now
}
