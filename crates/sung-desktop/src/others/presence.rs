//! The threads of the desktop: one shows what is new, and one answers who calls.

use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread::JoinHandle;

use parking_lot::RwLock;
use sung_model::{Art, Command};
use sung_native::line::{Closer, Door};

use super::remote::Remote;
use crate::board::Board;
use crate::identity::Identity;
use crate::order::Wish;
use crate::telling::{self, Desktop, FindArt};
use crate::view::View;

/// Sung in the desktop. Dropping it leaves it and joins its threads.
#[derive(Debug)]
pub struct Presence {
    board: Board,
    closer: Option<Closer>,
    remote: Option<JoinHandle<()>>,
    teller: Option<JoinHandle<()>>,
}

impl Presence {
    /// Can be called from now on by the name of the program, or by the one at `address`.
    ///
    /// What is written on `board` is told from now on, and what was written last before. `send`
    /// gets what somebody asks for, on a thread of its own. `art` finds the file of a cover and may
    /// block. Fails when the name is taken.
    pub fn start(
        identity: Identity,
        address: Option<&str>,
        board: Board,
        send: impl Fn(Command) + Send + Sync + 'static,
        _wish: impl Fn(Wish) + Send + Sync + 'static,
        art: impl Fn(&Art) -> Option<PathBuf> + Send + 'static,
    ) -> io::Result<Self> {
        let view = Arc::new(RwLock::new(View::default()));
        let (mut door, closer) = Door::open(super::name(identity, address))?;
        let remote = Arc::new(Remote::new(Arc::clone(&view), Arc::new(send)));
        let mut teller = Teller {
            remote: Arc::clone(&remote),
        };
        let source = board.clone();
        let art: FindArt = Box::new(art);
        let begin = |name: &str| std::thread::Builder::new().name(name.into());
        // From here on what has begun ends with this, also if the rest does not begin.
        let mut presence = Self {
            board,
            closer: Some(closer),
            remote: Some(begin("remote").spawn(move || remote.serve(&mut door))?),
            teller: None,
        };
        let tell = move || telling::run(&source, &view, &art, &mut teller);
        presence.teller = Some(begin("desktop").spawn(tell)?);
        Ok(presence)
    }
}

impl Drop for Presence {
    fn drop(&mut self) {
        // Nobody is let in any more before those who follow are let go: they call once again, and
        // are to find out that it has ended.
        self.closer = None;
        self.board.close();
        let threads = [self.remote.take(), self.teller.take()];
        for thread in threads.into_iter().flatten() {
            let _ = thread.join();
        }
    }
}

struct Teller {
    remote: Arc<Remote>,
}

impl Desktop for Teller {
    fn show(&mut self, now: &View, before: &View) {
        self.remote.look(now, before);
    }

    fn settle(&mut self, _now: &View) {}
}
