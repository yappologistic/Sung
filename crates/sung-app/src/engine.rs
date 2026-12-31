//! What the interface needs of the engine.

use std::sync::Arc;
use std::time::Duration;

use sung_model::{Art, Bands, Command, Frame, Showing, Snapshot};
use sung_state::{Place, Sight};
use sung_ui::Fetch;

/// The engine as the interface sees it. The one behind [`sung_state::Engine`] plays music; the
/// tests have one that only writes down what it was told.
///
/// Called on the interface thread. None of these may block.
pub trait Engine {
    /// Asks for something. The answer comes with a later snapshot.
    fn send(&self, command: Command);

    /// What there is to draw now.
    fn snapshot(&self) -> Snapshot;

    /// How to get pictures. Unlike the rest, what this returns is called on worker threads and
    /// may block there.
    fn pictures(&self) -> Fetch;

    /// Whether a graphics card draws the window, and not a program that stands in for one.
    fn has_card(&self) -> bool {
        false
    }

    /// Whether a Discord application is at hand, so that Settings can offer to show the song
    /// there.
    fn has_discord(&self) -> bool {
        false
    }

    /// The families of fonts to choose from, where that is known already. Else the window looks what
    /// is installed.
    fn fonts(&self) -> Option<Arc<[Arc<str>]>> {
        None
    }

    /// How strong each part of the sound is now. Being asked is what has it measured.
    fn bands(&self) -> Bands;

    /// The picture a cover that moves shows now. Being asked is what makes it move.
    fn frame(&self) -> Option<Frame>;

    /// What the video of the song shows with the song at `at` and going on by `rate` seconds of it a
    /// second. Being asked is what has it looked for and read.
    fn watch(&self, at: Duration, rate: f32) -> Option<Showing>;

    /// Whether it is winter in January here.
    fn is_north(&self) -> bool {
        true
    }

    /// How the last window was drawn, before this one is.
    fn sight(&self) -> Option<Sight> {
        None
    }

    /// Keeps how this one is drawn, for the next.
    fn keep_sight(&self, _: Sight) {}

    /// Where the last window was.
    fn place(&self) -> Option<Place> {
        None
    }

    /// Keeps where this one is, for the next.
    fn keep_place(&self, _: Place) {}
}

impl Engine for sung_state::Engine {
    fn send(&self, command: Command) {
        Self::send(self, command);
    }

    fn snapshot(&self) -> Snapshot {
        Self::snapshot(self)
    }

    fn bands(&self) -> Bands {
        Self::bands(self)
    }

    fn frame(&self) -> Option<Frame> {
        Self::frame(self)
    }

    fn watch(&self, at: Duration, rate: f32) -> Option<Showing> {
        Self::watch(self, at, rate)
    }

    fn sight(&self) -> Option<Sight> {
        Self::sight(self)
    }

    fn keep_sight(&self, sight: Sight) {
        Self::keep_sight(self, sight);
    }

    fn place(&self) -> Option<Place> {
        Self::place(self)
    }

    fn keep_place(&self, place: Place) {
        Self::keep_place(self, place);
    }

    fn pictures(&self) -> Fetch {
        let art = self.art();
        Arc::new(move |address, pixels, most| {
            art.bytes(&Art(address.into()), pixels, most)
                .map_err(|error| error.to_string())
        })
    }
}
