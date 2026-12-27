//! When the panes make room for one another, and when nothing may move.
//!
//! What a page holds is laid out anew at once whenever it changes, so nothing in it slides about.
//! There are two exceptions. While the panes make room for one another their edges and all that
//! hangs on them go on one spring, or a page would end in the air beside a pane that has yet to
//! come. And when the window itself gets another size, not even an edge moves by itself: it is
//! where the window is.

use rune::{Anim, El, Tx, WakeKey, el};
use sung_theme::{metrics, motion, space};

use crate::App;
use crate::app::Side;
use crate::layout::Layout;

/// What the panes do in the frame that is being built.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Panes {
    /// They make room on [`motion::DEFAULT_SPATIAL`], if they do.
    #[default]
    Glide,
    /// Another place has other panes: they are there at once, and what glides is the bar.
    Placed,
    /// The window has another size, or the pointer has the handle between two panes.
    Resized,
}

impl Panes {
    /// What has happened between two layouts.
    fn between(old: &Layout, new: &Layout) -> Self {
        if old.width.to_bits() != new.width.to_bits()
            || old.height.to_bits() != new.height.to_bits()
        {
            Self::Resized
        } else if old.list.is_some() != new.list.is_some()
            && old.rail.to_bits() == new.rail.to_bits()
        {
            Self::Placed
        } else {
            Self::Glide
        }
    }
}

/// The panes on their way.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Room {
    /// When they have arrived.
    until: f64,
    /// The width of the main pane, before or after, whichever is more.
    most: f32,
    /// The size of the window when they set out. In another one they are where they belong.
    window: [f32; 2],
}

/// What a press at the place of the one before it does, while what that one opened comes up
/// under the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Again {
    /// Nothing: it was meant for what is no longer there.
    Nothing,
    /// The button that was there is one to press again.
    Side(Side),
}

/// The place of a press that opened something.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Guard {
    at: [f32; 2],
    until: f64,
    again: Again,
}

const ROOM: WakeKey = WakeKey::new(8);
const GUARD: WakeKey = WakeKey::new(9);

/// How long a press is taken for a second one at the same place, in seconds. By then what has
/// opened stands still ([`motion::DEFAULT_SPATIAL`] is within a hundredth), and a double click is
/// over.
const GUARDED: f64 = 0.35;

impl App {
    /// What happens to the panes from `old` to `new`.
    pub(crate) fn panes_between(&self, old: &Layout, new: &Layout) -> Panes {
        if self.is_widening() && old.side != new.side {
            Panes::Resized
        } else {
            Panes::between(old, new)
        }
    }

    /// How the edges of the panes go to their places.
    pub(crate) fn pane_motion(&self) -> Anim {
        match self.panes.get() {
            Panes::Glide => motion::DEFAULT_SPATIAL.into(),
            Panes::Placed | Panes::Resized => Anim::INSTANT,
        }
    }

    /// How the bar goes to its place, and what stands on it.
    pub(crate) fn bar_motion(&self) -> Anim {
        match self.panes.get() {
            Panes::Glide | Panes::Placed => motion::DEFAULT_SPATIAL.into(),
            Panes::Resized => Anim::INSTANT,
        }
    }

    /// What is in `el` changes at once, unless the panes are making room.
    pub(crate) fn steady(&self, el: El) -> El {
        if self.room.is_some() && self.panes.get() != Panes::Resized {
            el
        } else {
            el.instant_changes()
        }
    }

    /// A row in the main pane that runs off its edge. While the pane moves the row is as wide as
    /// that will be or was, and it is the pane that cuts it. It is pulled along with the mouse as
    /// with a finger and runs on by itself; a press that goes nowhere is still a press.
    pub(crate) fn off_edge(&self, row: El) -> El {
        let row = row.scroll_mouse_drag(true);
        let Layout { width, height, .. } = self.layout.get();
        let glides = |room: &Room| {
            let same = room.window.map(f32::to_bits) == [width, height].map(f32::to_bits);
            same && self.panes.get() == Panes::Glide
        };
        match self.room.filter(glides) {
            // The spring takes the edge a little past its place.
            Some(room) => row.w(room.most + space::HUGE),
            None => row.w_full(),
        }
    }

    /// A row of a list in a pane that moves: what stands at its end goes with the edge. By itself
    /// Rune lays the rows of a list out at once, all that is in them included.
    pub(crate) fn hangs(&self, row: El) -> El {
        if self.moves() {
            row.animate_layout()
        } else {
            row
        }
    }

    /// `el` moves within something [`steady`](Self::steady), but not when the window gets
    /// another size.
    pub(crate) fn lively(&self, el: El) -> El {
        if self.panes.get() == Panes::Resized {
            el
        } else {
            el.animated_changes()
        }
    }

    /// Whether the panes are making room for one another.
    pub(crate) fn moves(&self) -> bool {
        self.room.is_some()
    }

    /// Notices that the panes make room for one another, and when they have.
    pub(crate) fn make_room(&mut self, clock: f64, tx: &mut Tx) -> bool {
        let old = self.layout.get();
        self.drawn = old;
        let new = self.lay_out(old.width, old.height);
        let edges = |layout: &Layout| (layout.list, layout.main, layout.side);
        if edges(&old) != edges(&new) && self.panes_between(&old, &new) == Panes::Glide {
            // All that hangs on the edges goes with them, on the one spring.
            tx.motion(motion::DEFAULT_SPATIAL);
            let before = self.room.map_or(old.main.width, |room| room.most);
            self.room = Some(Room {
                until: clock + motion::PAGE_SECONDS,
                most: before.max(new.main.width),
                window: [new.width, new.height],
            });
        }
        match self.room.map(|room| room.until) {
            Some(until) if clock >= until => {
                self.room = None;
                true
            }
            Some(until) => {
                tx.wake_at_key(ROOM, until);
                false
            }
            None => false,
        }
    }

    /// Takes the next press where the pointer is now, if it comes soon. Called by whatever opens
    /// something there.
    pub(crate) fn guard(&mut self, again: Again, tx: &mut Tx) {
        let press = tx.press_point().filter(|_| !tx.by_keys());
        self.guard = press.map(|press| {
            let until = tx.clock() + GUARDED;
            tx.wake_at_key(GUARD, until);
            Guard {
                at: [press.window_x, press.window_y],
                until,
                again,
            }
        });
    }

    /// Notices that a press where the last one was is a new one.
    pub(crate) fn unguard(&mut self, clock: f64) -> bool {
        let over = self.guard.is_some_and(|guard| clock >= guard.until);
        if over {
            self.guard = None;
        }
        over
    }

    /// What takes that press: as large as a button and over everything.
    pub(crate) fn guarded(&self) -> Option<El> {
        let Guard { at: [x, y], .. } = self.guard?;
        let half = metrics::TARGET * 0.5;
        Some(
            el().key("guard")
                .absolute(x - half, y - half)
                .size(metrics::TARGET, metrics::TARGET)
                .a11y_hidden()
                .hover_passes_below()
                .wheel_passes_below()
                .on_press(|app: &mut App, tx: &mut Tx| {
                    if let Some(Guard {
                        again: Again::Side(side),
                        ..
                    }) = app.guard.take()
                    {
                        app.toggle_side(side, tx);
                    }
                }),
        )
    }
}
