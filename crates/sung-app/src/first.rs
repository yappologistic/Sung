//! What the first page needs, before there is a window to draw it in.
//!
//! Home is kept from the last time and drawn in the first frame. Its covers are files that have to
//! be read and decoded, and one that is asked for by the frame that shows it comes a few frames
//! after that and fades in. So they are asked for as soon as the library is read, while the window
//! is still being opened. How large they are to be depends on the screen, which nobody knows before
//! there is a window, so what the last window was like is kept.
//!
//! A Wayland window learns its scale only after it has shown a picture. The first frame is drawn at
//! 1, and a large screen says something else 20 ms later, when that frame is on it. So covers are
//! asked for at the scale of the last window until the new one has said its own ([`First::scale`]).
//!
//! Home is another one at each start, and the new one is beneath what is in sight
//! ([`App::hold_home`]) or not seen at all. The next start begins with it. So once it has come, the
//! covers it begins with are fetched as well.

use std::cell::Cell;
use std::sync::Arc;

use rune::{Tx, WakeKey};
use sung_model::{Art, Collection, Shelf};
use sung_state::Sight;
use sung_theme::{metrics, space};

use crate::App;
use crate::home::in_sight;
use crate::nav::Destination;
use crate::parts::{shelf_height, shelf_size};

/// The wake of this module.
const FIRST: WakeKey = WakeKey::new(19);

/// How long the window has to stay as it is before that is kept, in seconds: not each size it has
/// while its edge is pulled. What is fetched for the next start waits as long, for what is on the
/// screen comes first.
const AFTER: f64 = 1.0;

/// The most tiles over the shelves.
const TILES: usize = 8;

/// Pictures of one size, by their addresses.
type Covers = (Vec<Arc<str>>, f32);

/// How far the next start is provided for.
#[derive(Clone, Debug, Default)]
pub(crate) struct First {
    /// How the window was drawn when that was kept.
    kept: Option<Sight>,
    /// How it is drawn, and when to look again.
    now: Option<(Sight, f64)>,
    /// Whether there is a new Home whose covers are not fetched.
    is_new: bool,
    /// The scale the window has said.
    told: Cell<f32>,
    /// The one it is expected to say.
    hoped: Cell<Option<f32>>,
}

impl First {
    /// Home will be another one.
    pub(crate) fn renew(&mut self) {
        self.is_new = true;
    }

    /// The scale to ask for covers at, in a window that says `told`.
    pub(crate) fn scale(&self, told: f32) -> f32 {
        self.told.set(told);
        if self.hoped.get() == Some(told) {
            // From here on it is as it says.
            self.hoped.set(None);
        }
        self.hoped.get().unwrap_or(told)
    }
}

impl App {
    /// Asks for the covers of the first page. The last thing before the window opens.
    pub(crate) fn foresee(&mut self) {
        let sight = self.engine.sight();
        self.first.kept = sight;
        self.first.hoped.set(sight.map(|sight| sight.scale));
        let Some(sight) = sight.filter(|_| self.nav.at() == Destination::Home) else {
            return;
        };
        if self.is_new() {
            return;
        }
        // As if it was drawn. The window says itself how it is, and until then it is nothing.
        let before = (self.layout.get(), self.scale.get());
        self.layout.set(self.lay_out(sight.width, sight.height));
        self.scale.set(sight.scale);
        let [lists @ .., (song, size)] = self.first_covers(&self.new_shelves());
        for (covers, size) in lists {
            let covers = covers.iter().map(|cover| &**cover);
            self.covers.ahead(covers, size, sight.scale);
        }
        for cover in song {
            self.covers.song(&cover, size, sight.scale);
        }
        self.layout.set(before.0);
        self.scale.set(before.1);
    }

    /// Provides for the next start, once nothing has changed for a while. Returns whether the
    /// window has to be drawn again: it is on a screen with another scale than the last one, and
    /// its covers are still those for that.
    pub(crate) fn provide(&mut self, clock: f64, tx: &mut Tx) -> bool {
        let layout = self.layout.get();
        let sight = Sight {
            width: layout.width,
            height: layout.height,
            scale: self.first.told.get(),
        };
        let is_kept = self.first.kept == Some(sight);
        if !sight.is_sound() || is_kept && !self.first.is_new {
            self.first.now = None;
            return false;
        }
        let due = match self.first.now {
            Some((before, due)) if before == sight => due,
            _ => clock + AFTER,
        };
        self.first.now = Some((sight, due));
        if clock < due {
            tx.wake_at_key(FIRST, due);
            return false;
        }
        if !is_kept {
            self.engine.keep_sight(sight);
        }
        if self.first.is_new {
            let covers = self.first_covers(&self.new_shelves());
            self.covers.fetch(covers, sight.scale);
        }
        self.first.kept = Some(sight);
        self.first.now = None;
        self.first.is_new = false;
        self.first.hoped.take().is_some()
    }

    /// The covers Home begins with if these are its shelves, those that matter least first. The last
    /// is that of the song that is on.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "as many covers as stand side by side in a window"
    )]
    fn first_covers(&self, shelves: &[Shelf]) -> [Covers; 4] {
        fn of<'a>(groups: impl Iterator<Item = &'a Collection>) -> Vec<Arc<str>> {
            let art = groups.filter_map(|group| group.art.as_ref());
            art.map(|art| Arc::clone(&art.0)).collect()
        }
        let (layout, library) = (self.layout.get(), &self.now.library);
        let size = shelf_size(self);
        let across = (layout.main.width / (size + space::L)).ceil() as usize;
        let seen = shelves
            .iter()
            .take(in_sight(layout.height, shelf_height(self)));
        let shelves = of(seen.flat_map(|shelf| shelf.items.iter().take(across)));
        let lists = if layout.rail > metrics::RAIL {
            of(crate::filing::rail_covers(library).iter())
        } else {
            Vec::new()
        };
        let track = self.now.player.track.as_ref();
        let art = track.and_then(|track| track.art.as_ref());
        let playing = art.map(|Art(address)| Arc::clone(address));
        [
            (shelves, size),
            (lists, metrics::PINNED_COVER),
            (of(library.recent.iter().take(TILES)), metrics::TILE),
            (playing.into_iter().collect(), metrics::PLAYER_COVER),
        ]
    }
}
