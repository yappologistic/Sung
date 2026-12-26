//! What the interface needs of the engine.

use std::sync::Arc;

use sung_model::{Art, Bands, Command, Frame, Snapshot};
use sung_state::Sight;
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

    /// How strong each part of the sound is now. Being asked is what has it measured.
    fn bands(&self) -> Bands;

    /// The picture a cover that moves shows now. Being asked is what makes it move.
    fn frame(&self) -> Option<Frame>;

    /// How the last window was drawn, before this one is.
    fn sight(&self) -> Option<Sight> {
        None
    }

    /// Keeps how this one is drawn, for the next.
    fn keep_sight(&self, _: Sight) {}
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

    fn sight(&self) -> Option<Sight> {
        Self::sight(self)
    }

    fn keep_sight(&self, sight: Sight) {
        Self::keep_sight(self, sight);
    }

    fn pictures(&self) -> Fetch {
        let art = self.art();
        Arc::new(move |address, pixels, most| {
            art.bytes(&Art(address.into()), pixels, most)
                .map_err(|error| error.to_string())
        })
    }
}
