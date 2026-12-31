//! The threads of the desktop: one shows what is new, and one answers who calls.

use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread::JoinHandle;

use parking_lot::RwLock;
use sung_language::tr;
use sung_model::{Art, Command};
use sung_native::line::{Closer, Door};
use sung_native::power::{Awake, Battery};

use super::controls::Player;
use super::notices::Notices;
use super::remote::Remote;
use crate::board::Board;
use crate::identity::Identity;
use crate::order::Wish;
use crate::sign::{Hands, Said};
use crate::telling::{self, Desktop, FindArt};
use crate::view::View;

/// Has the player do something.
pub(super) type Give = Arc<dyn Fn(Command) + Send + Sync>;
/// Asks something of the window.
pub(super) type Ask = Arc<dyn Fn(Wish) + Send + Sync>;

/// A sign in the tray. Dropping it takes it away.
pub trait Sign: Send {
    /// Shows this from now on. It is called on the thread of the desktop, and only if it is
    /// something new.
    fn say(&mut self, said: &Said);
}

type Signs = Box<dyn Fn(Hands) -> Box<dyn Sign> + Send>;

/// Sung in the desktop. Dropping it leaves it and joins its threads.
#[derive(Debug)]
pub struct Presence {
    board: Board,
    closer: Option<Closer>,
    remote: Option<JoinHandle<()>>,
    teller: Option<JoinHandle<()>>,
}

impl Presence {
    /// Joins the player controls of the system, and can be called from now on by the name of the
    /// program, or by the one at `address`.
    ///
    /// What is written on `board` is told from now on, and what was written last before. `send`
    /// gets what somebody asks for and `wish` what is asked of the window, on any thread. `sign`
    /// puts one in the tray when there is to be one. `art` finds the file of a cover and may block.
    /// Fails when the name is taken.
    pub fn start(
        identity: Identity,
        address: Option<&str>,
        board: Board,
        send: impl Fn(Command) + Send + Sync + 'static,
        wish: impl Fn(Wish) + Send + Sync + 'static,
        sign: impl Fn(Hands) -> Box<dyn Sign> + Send + 'static,
        art: impl Fn(&Art) -> Option<PathBuf> + Send + 'static,
    ) -> io::Result<Self> {
        let view = Arc::new(RwLock::new(View::default()));
        let send: Give = Arc::new(send);
        let wish: Ask = Arc::new(wish);
        let (mut door, closer) = Door::open(super::name(identity, address))?;
        let remote = Arc::new(Remote::new(
            Arc::clone(&view),
            Arc::clone(&send),
            Arc::clone(&wish),
        ));
        let mut teller = Teller {
            remote: Arc::clone(&remote),
            player: Player::join(&send),
            notices: Notices::new(identity, Arc::clone(&wish)),
            awake: None,
            battery: None,
            signs: Box::new(sign),
            sign: None,
            view: Arc::clone(&view),
            send,
            wish,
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
    player: Player,
    notices: Notices,
    /// Keeps the computer awake, while that is wanted.
    awake: Option<Awake>,
    /// Hears of the battery, while somebody wants to know.
    battery: Option<Battery>,
    signs: Signs,
    /// The sign in the tray and what it says, while there is to be one.
    sign: Option<(Box<dyn Sign>, Said)>,
    view: Arc<RwLock<View>>,
    send: Give,
    wish: Ask,
}

impl Teller {
    /// Puts the sign in the tray or takes it away, and has it say what plays.
    fn sign(&mut self, wanted: bool) {
        if !wanted {
            self.sign = None;
            return;
        }
        let hands = || Hands {
            view: Arc::clone(&self.view),
            send: Arc::clone(&self.send),
            wish: Arc::clone(&self.wish),
        };
        let said = hands().said();
        match &mut self.sign {
            Some((_, last)) if *last == said => {}
            Some((sign, last)) => {
                sign.say(&said);
                *last = said;
            }
            none => {
                let mut sign = (self.signs)(hands());
                sign.say(&said);
                *none = Some((sign, said));
            }
        }
    }

    /// Keeps the computer awake or lets it sleep, and listens for the battery or no longer.
    fn power(&mut self, awake: bool, saves: bool) {
        if !awake {
            self.awake = None;
        } else if self.awake.is_none() {
            self.awake = Awake::hold(tr!("Music is playing")).ok();
        }
        if !saves {
            self.battery = None;
        } else if self.battery.is_none() {
            let send = Arc::clone(&self.send);
            self.battery = Battery::watch(move |on| send(Command::OnBattery(on))).ok();
        }
    }
}

impl Desktop for Teller {
    fn show(&mut self, now: &View, before: &View) {
        self.remote.look(now, before);
        self.player.look(now, before);
    }

    fn settle(&mut self, now: &View) {
        self.sign(now.snapshot.tray);
        self.power(now.snapshot.awake, now.snapshot.saves);
        // After the picture, because it is shown with it.
        self.notices.look(now);
    }
}
