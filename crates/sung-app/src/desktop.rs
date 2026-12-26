//! The engine together with the desktop's player controls.

use sung_desktop::{Board, Identity, Mpris};
use sung_model::{Bands, Command, Frame, Snapshot};
use sung_state::Sight;
use sung_ui::Fetch;

use crate::Engine;

const IDENTITY: Identity = Identity {
    bus_name: "sung_next",
    name: crate::TITLE,
    desktop_entry: crate::window::ID,
};

/// Has the player that is on the session bus, or on the one at `bus`, do `command`. Returns
/// whether there is one and it did.
pub fn pass_on(command: &Command, bus: Option<&str>) -> bool {
    sung_desktop::pass_on(IDENTITY, bus, command)
}

/// Says in a notification of the desktop that there will be no window, and why. Whoever starts the
/// program from a menu does not see what it writes on a terminal.
pub fn did_not_start(why: &str) {
    // Without a desktop that shows them, the terminal is all there is.
    sung_desktop::tell(
        IDENTITY,
        None,
        &format!("{} did not start", crate::TITLE),
        why,
    );
}

/// Passes everything on to the engine, and keeps the desktop's player controls alive. What they
/// show does not come through here, because the window only asks for a snapshot when it is drawn,
/// and a window on a workspace nobody looks at never is. It comes from the [`Board`], which the
/// engine writes on itself.
#[derive(Debug)]
pub struct OnDesktop {
    /// Dropped first, because it holds a handle to the engine.
    _mpris: Option<Mpris>,
    engine: sung_state::Engine,
}

impl OnDesktop {
    /// Puts `engine` on the session bus, or on the one at `bus`. `board` is where the engine
    /// writes down its state. Without a bus, or with the name taken by a second window,
    /// everything but the media keys works.
    pub fn new(engine: sung_state::Engine, bus: Option<&str>, board: Board) -> Self {
        let (asked, art) = (engine.clone(), engine.art());
        board.begin(&engine.snapshot());
        let mpris = Mpris::start(
            IDENTITY,
            bus,
            board,
            move |command| asked.send(command),
            move |picture| art.file(picture),
        );
        Self {
            _mpris: mpris.ok(),
            engine,
        }
    }
}

impl Engine for OnDesktop {
    fn send(&self, command: Command) {
        self.engine.send(command);
    }

    fn snapshot(&self) -> Snapshot {
        self.engine.snapshot()
    }

    fn pictures(&self) -> Fetch {
        self.engine.pictures()
    }

    fn bands(&self) -> Bands {
        self.engine.bands()
    }

    fn frame(&self) -> Option<Frame> {
        self.engine.frame()
    }

    fn sight(&self) -> Option<Sight> {
        self.engine.sight()
    }

    fn keep_sight(&self, sight: Sight) {
        self.engine.keep_sight(sight);
    }
}
