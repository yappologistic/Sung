//! The now playing page follows the pointer that pulls it down, and falls the way it was going
//! when it is let go: back to its place, or closed.
//!
//! While it is held it stands exactly where the pointer has it. If it closes, what was the speed of
//! the pointer is then the page's, so the hand and the spring are one movement. A page on its way
//! can be caught.

use rune::{Anim, Drag, El, Live, Phase, Tx, Velocity};
use sung_theme::{metrics, motion};

use crate::App;

/// The part of its speed by which a page let go counts as further on: what is left of a throw
/// that loses 2 thousandths of its speed each millisecond, so a short quick pull closes the page
/// as well as a long slow one does.
const THROW: f32 = 0.5;

/// Faster than any hand, so a pointer that jumps does not fling the page out of its spring.
const FASTEST: f32 = 4000.0;

/// Where the page is held.
#[derive(Debug)]
pub(crate) struct Pull {
    /// How far below its place, as the pointer has it: nothing else in the window knows about it,
    /// and so nothing else is built again while it moves.
    follows: Live<[f32; 2]>,
    /// The same for whoever is not the page: how far below its place it was let go, 0 if it goes
    /// back.
    by: f32,
    /// How fast it was going at last, in points a second, downwards.
    speed: f32,
    held: bool,
}

impl Default for Pull {
    fn default() -> Self {
        Self {
            follows: Live::new([0.0; 2]),
            by: 0.0,
            speed: 0.0,
            held: false,
        }
    }
}

impl Pull {
    /// Puts the page where the pointer has it, or lets it spring to where it is to be.
    pub(crate) fn place(&self, page: El) -> El {
        if self.held {
            page.live_offset(&self.follows)
        } else {
            page.live_offset(self.follows.smooth(motion::DEFAULT_SPATIAL))
        }
    }

    /// How it leaves a window this high: as fast as the pointer was, if that is what closed it.
    /// Rune counts how much of it is there, from 1 to 0, and its speed is the speed of that.
    pub(crate) fn out(&self, height: f32) -> Anim {
        let spring = Anim::from(motion::DEFAULT_SPATIAL);
        if self.by == 0.0 {
            return spring;
        }
        Anim {
            velocity: Velocity::Uniform(-self.speed / height.max(1.0)),
            ..spring
        }
    }
}

/// How fast the pointer goes down.
fn speed(drag: &Drag) -> f32 {
    drag.velocity()[1].clamp(-FASTEST, FASTEST)
}

impl App {
    /// Follows a pointer that pulls the now playing page.
    pub(crate) fn pull(&mut self, drag: &mut Drag, tx: &mut Tx) {
        match drag.phase {
            Phase::Down => {
                // Where it is seen now, which on its way is not where it is to be.
                drag.set_data_xy([drag.window_point()[1] - drag.y, 0.0]);
                tx.live_only();
            }
            Phase::Move => {
                let [from, begun] = drag.data_xy();
                if begun == 0.0 {
                    if drag.dy.abs() < metrics::DRAG_STARTS || drag.dy.abs() < drag.dx.abs() {
                        tx.live_only();
                        return;
                    }
                    // The first points it went are not made up for: that would be a jump.
                    drag.set_data_xy([from - drag.dy, 1.0]);
                }
                let by = (drag.data_xy()[0] + drag.dy).max(0.0);
                self.pull.follows.set([0.0, by]);
                self.pull.by = by;
                if self.pull.held {
                    tx.live_only();
                }
                self.pull.held = true;
            }
            Phase::Up => {
                if !self.pull.held {
                    tx.live_only();
                    return;
                }
                let speed = if drag.cancelled() { 0.0 } else { speed(drag) };
                let ends = self.pull.by + speed * THROW;
                let closes = !drag.cancelled() && ends > self.layout.get().height * 0.5;
                self.pull.held = false;
                self.pull.speed = speed;
                if closes {
                    self.full = None;
                } else {
                    self.pull.by = 0.0;
                    self.pull.follows.set_with_velocity([0.0; 2], [0.0, speed]);
                }
                tx.animated();
            }
        }
    }
}
