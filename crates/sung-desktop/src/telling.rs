//! Takes what is new from the board and has the desktop show it, on a thread of its own. The same on
//! every system; how it is shown is the system's affair.

use std::path::PathBuf;

use parking_lot::RwLock;
use sung_model::Art;

use crate::board::{Board, Shown};
use crate::view::View;

/// Finds the file of a cover, which may take a while.
pub(crate) type FindArt = Box<dyn Fn(&Art) -> Option<PathBuf> + Send>;

/// The desktop of one system.
pub(crate) trait Desktop {
    /// Shows `now`, where `before` was shown last.
    fn show(&mut self, now: &View, before: &View);

    /// The same state is shown with all that belongs to it, also the cover if there is one.
    fn settle(&mut self, now: &View);
}

/// Goes on until the board is closed. `view` is what is shown at each moment, for whoever asks.
pub(crate) fn run(board: &Board, view: &RwLock<View>, find: &FindArt, desktop: &mut impl Desktop) {
    let art = |snapshot: &Shown| snapshot.player.track.as_ref()?.art.clone();
    while let Some(snapshot) = board.take() {
        let (old, old_address) = {
            let view = view.read();
            (art(&view.snapshot), view.art.clone())
        };
        let new = art(&snapshot);
        let known = if new == old { old_address } else { None };
        // The title should not wait for the picture, so it goes out first.
        let missing = new.filter(|_| known.is_none());
        let mut now = View {
            snapshot,
            art: known,
        };
        let mut show = |now: &View| {
            let before = std::mem::replace(&mut *view.write(), now.clone());
            desktop.show(now, &before);
        };
        show(&now);
        if let Some(path) = missing.and_then(|art| find(&art)) {
            now.art = Some(path);
            show(&now);
        }
        desktop.settle(&now);
    }
}
