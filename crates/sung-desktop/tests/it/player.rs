//! A player in the desktop, and what is asked of it.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use parking_lot::Mutex;
use sung_desktop::{Board, Identity, Presence, Wish};
use sung_model::{Art, Command, Player, Snapshot};

pub(crate) const WAIT: Duration = Duration::from_secs(5);
pub(crate) const WHO: Identity = Identity {
    bus_name: "sung_test",
    name: "Sung",
    desktop_entry: "sung-test",
};

pub(crate) type Served = (Presence, Board, Receiver<Command>, Receiver<Wish>);

/// One that is found at `address`.
pub(crate) fn serve(address: &str) -> Served {
    let board = Board::default();
    let (send, commands) = channel();
    let send = Mutex::new(send);
    let (wish, wishes) = channel();
    let wish = Mutex::new(wish);
    let art = |_: &Art| Some(PathBuf::from("/tmp/a cover.jpg"));
    let presence = Presence::start(
        WHO,
        Some(address),
        board.clone(),
        move |command| {
            let _ = send.lock().send(command);
        },
        move |asked| {
            let _ = wish.lock().send(asked);
        },
        art,
    )
    .unwrap();
    (presence, board, commands, wishes)
}

pub(crate) fn with_player(from: &Snapshot, change: impl FnOnce(&mut Player)) -> Snapshot {
    let mut snapshot = from.clone();
    change(Arc::make_mut(&mut snapshot.player));
    snapshot
}
