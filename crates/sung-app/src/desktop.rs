//! The engine together with the desktop's player controls.

use std::io::Write as _;
use std::time::Duration;

use sung_desktop::{Board, Chat, Identity, Order, Presence};
use sung_language::tr;
use sung_model::{Bands, Command, Frame, Showing, Snapshot};
use sung_state::{Place, Sight};
use sung_ui::Fetch;

use crate::{Bell, Engine};

const IDENTITY: Identity = Identity {
    bus_name: "sung_next",
    name: crate::TITLE,
    desktop_entry: crate::window::ID,
};

/// Has the player that runs there show its window. Returns whether there is one and it did.
#[cfg(target_os = "macos")]
pub fn show(bus: Option<&str>) -> bool {
    sung_desktop::show(IDENTITY, bus)
}

/// How long a player may take to end. It has a library to close.
const ENDS: Duration = Duration::from_secs(10);

/// Has the player that is on the session bus, or on the one at `bus`, do it. Returns whether there
/// is one and it did.
pub fn pass_on(order: &Order, bus: Option<&str>) -> bool {
    sung_desktop::pass_on(IDENTITY, bus, order)
}

/// Has the player end that runs there, and waits until it has. Without one there is nothing to do.
pub fn quit(bus: Option<&str>) -> std::io::Result<()> {
    sung_desktop::quit(IDENTITY, bus, ENDS)
}

/// One line of JSON about what plays, for whoever asks from outside.
pub fn status(bus: Option<&str>) -> String {
    sung_desktop::status(IDENTITY, bus)
}

/// Writes such a line at every change until nobody reads it any more.
pub fn follow(bus: Option<&str>, out: &mut impl std::io::Write) -> std::io::Result<()> {
    sung_desktop::follow(IDENTITY, bus, out)
}

/// Says in a notification of the desktop that there will be no window, and why. Whoever starts the
/// program from a menu does not see what it writes on a terminal.
pub fn did_not_start(why: &str) {
    // Without a desktop that shows them, the terminal is all there is.
    sung_desktop::tell(
        IDENTITY,
        None,
        &tr!("{name} did not start", name = crate::TITLE),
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
    _presence: Option<Presence>,
    engine: sung_state::Engine,
    /// What shows the song on Discord, while one was set up. Dropped last, after the engine lets
    /// go of it.
    chat: Option<Chat>,
}

impl OnDesktop {
    /// Puts `engine` on the session bus, or on the one at `bus`. `board` is where the engine
    /// writes down its state, and `bell` reaches the window. Without a bus, or with the name taken
    /// by a second window, everything but the media keys works. With `chat`, what plays is
    /// shown on Discord too.
    pub fn new(
        engine: sung_state::Engine,
        bus: Option<&str>,
        board: Board,
        bell: Bell,
        chat: Option<Chat>,
    ) -> Self {
        let (asked, art) = (engine.clone(), engine.art());
        board.begin(&engine.snapshot());
        let presence = Presence::start(
            IDENTITY,
            bus,
            board,
            move |command| asked.send(command),
            move |wish| bell.wish(wish),
            #[cfg(not(target_os = "linux"))]
            |hands| Box::new(crate::tray::Place::new(hands)),
            move |picture| art.file(picture),
        );
        if let Err(error) = &presence {
            let what = "There are no media keys, no tray and no words from outside";
            // Nothing is left to do if even this cannot be written.
            let _ = writeln!(std::io::stderr(), "{}: {what}: {error}.", crate::TITLE);
        }
        Self {
            _presence: presence.ok(),
            engine,
            chat,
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

    fn has_card(&self) -> bool {
        // Elsewhere the system draws a window with what there is, and that is a card.
        #[cfg(target_os = "linux")]
        return crate::Drawing::here().has_card();
        #[cfg(not(target_os = "linux"))]
        true
    }

    fn has_discord(&self) -> bool {
        self.chat.is_some()
    }

    fn bands(&self) -> Bands {
        self.engine.bands()
    }

    fn frame(&self) -> Option<Frame> {
        self.engine.frame()
    }

    fn watch(&self, at: Duration, rate: f32) -> Option<Showing> {
        self.engine.watch(at, rate)
    }

    fn is_north(&self) -> bool {
        crate::zone::is_north()
    }

    fn sight(&self) -> Option<Sight> {
        self.engine.sight()
    }

    fn keep_sight(&self, sight: Sight) {
        self.engine.keep_sight(sight);
    }

    fn place(&self) -> Option<Place> {
        self.engine.place()
    }

    fn keep_place(&self, place: Place) {
        self.engine.keep_place(place);
    }
}
