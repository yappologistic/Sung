//! The handle of a control that goes from one side to the other.
//!
//! Its place and its size are on one spring, as in Compose (`Switch.kt`,
//! <https://github.com/androidx/androidx/blob/androidx-main/compose/material3/material3/src/commonMain/kotlin/androidx/compose/material3/Switch.kt>),
//! and a hand can take it along: then it is where the hand is, at once, and goes on from there with
//! the speed it has.

use std::rc::{Rc, Weak};

use rune::Live;

use crate::motion::{self, Value};

/// A hand that went further than this, in points, drags and does not press: where a click ends for
/// Rune as well, see `rune::Drag::clicks`.
const DRAGS: f32 = 4.0;
/// The most speed a hand leaves to the handle, in points a second. With it the handle goes a point
/// further past its place than without.
const THROW: f32 = 100.0;

/// Where a handle is in points from the side it begins at, and its size as a share of the largest.
#[derive(Clone, Debug)]
pub(crate) struct GripLives {
    pub at: Live<f32>,
    pub scale: Live<f32>,
}

/// The handle of one control, across frames.
#[derive(Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "a hand can drag without pressing and press without dragging, in any window"
)]
pub(crate) struct Grip {
    key: Rc<str>,
    alive: Weak<()>,
    at: Value,
    /// Where the hand found it, for as long as one has it.
    held: Option<f32>,
    /// Whether the hand that has it went far enough for a drag.
    dragged: bool,
    pressed: bool,
    /// Whether the last hand has let go.
    answered: bool,
    size: Value,
    /// What the size is at rest and in a hand.
    sizes: [f32; 2],
    /// Nothing travels but what a hand moves.
    calm: bool,
    lives: GripLives,
}

impl Grip {
    pub(crate) fn new(key: &str) -> Self {
        Self {
            key: key.into(),
            alive: Weak::new(),
            at: Value::resting(0.0),
            held: None,
            dragged: false,
            pressed: false,
            answered: false,
            size: Value::resting(0.0),
            sizes: [0.0; 2],
            calm: false,
            lives: GripLives {
                at: Live::new(0.0),
                scale: Live::new(1.0),
            },
        }
    }

    pub(crate) fn is(&self, key: &str) -> bool {
        &*self.key == key
    }

    pub(crate) fn alive(&self) -> bool {
        self.alive.strong_count() > 0
    }

    /// The view wants it `at` this place and `sizes` large, at rest and in a hand. Returns what an
    /// element reads, and what it has to hold for as long as it is there.
    pub(crate) fn hold(&mut self, at: f32, sizes: [f32; 2], calm: bool) -> (GripLives, Rc<()>) {
        let known = self.alive.upgrade();
        if known.is_none() {
            (self.held, self.dragged, self.pressed) = (None, false, false);
        }
        (self.sizes, self.calm) = (sizes, calm);
        self.at.to = at;
        self.aim(known.is_none());
        let alive = known.unwrap_or_default();
        self.alive = Rc::downgrade(&alive);
        (self.lives.clone(), alive)
    }

    fn aim(&mut self, at_once: bool) {
        let [rest, large] = self.sizes;
        self.size.to = if self.is_large() { large } else { rest };
        if at_once || self.calm {
            self.size.snap();
            if self.held.is_none() {
                self.at.snap();
            }
        }
        self.publish();
    }

    fn is_large(&self) -> bool {
        (self.pressed || self.held.is_some() && self.dragged) && !self.calm
    }

    pub(crate) fn press(&mut self, down: bool) {
        self.pressed = down;
        self.answered &= !down;
        self.aim(false);
    }

    /// A hand takes hold of it, if it has not yet.
    pub(crate) fn take(&mut self) {
        self.held.get_or_insert(self.at.at);
    }

    /// The hand went `way` points since then, and the handle can go from 0 to `end`.
    pub(crate) fn lead(&mut self, way: f32, end: f32) {
        let Some(from) = self.held.filter(|_| way.is_finite()) else {
            return;
        };
        self.dragged |= way.abs() > DRAGS;
        (self.at.at, self.at.speed) = ((from + way).clamp(0.0, end), 0.0);
        self.aim(false);
    }

    /// The hand lets go at `speed`, in points a second. Returns where the handle is, if it dragged
    /// it.
    pub(crate) fn let_go(&mut self, speed: f32, end: f32) -> Option<f32> {
        (self.held, self.answered) = (None, true);
        // At its end it stands, however fast the hand is.
        if self.at.at > 0.0 && self.at.at < end && speed.is_finite() {
            self.at.speed = speed.clamp(-THROW, THROW);
        }
        let there = self.at.at;
        self.aim(false);
        std::mem::take(&mut self.dragged).then_some(there)
    }

    /// Whether the last hand that pressed has let go, and [`Self::let_go`] was told.
    pub(crate) fn answered(&self) -> bool {
        self.answered
    }

    /// Returns whether it still moves.
    pub(crate) fn step(&mut self, dt: f32) -> bool {
        let free = self.held.is_none();
        if self.size.rests() && (self.at.rests() || !free) {
            return false;
        }
        if free {
            self.at.step(motion::CORNER, dt, 0.01);
        }
        // A press is answered faster than anything else moves.
        let pace = if self.is_large() {
            motion::APPEAR
        } else {
            motion::CORNER
        };
        self.size.step(pace, dt, 0.01);
        self.publish();
        true
    }

    fn publish(&self) {
        let [_, large] = self.sizes;
        self.lives.at.set(self.at.at);
        self.lives.scale.set(self.size.at / large.max(1.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A handle is where the hand is as long as the way goes, whatever numbers come from outside,
    /// and in the end it is where the view wants it.
    #[test]
    fn a_handle_ends_where_the_view_wants_it() {
        let wild = [
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::MAX,
            -7.0,
            7.0,
        ];
        for way in wild {
            for speed in wild {
                for wants in [0.0, 20.0] {
                    let mut grip = Grip::new("grip");
                    let (lives, _alive) = grip.hold(0.0, [16.0, 28.0], false);
                    // Without a hand it does not follow.
                    grip.lead(5.0, 20.0);
                    assert!(lives.at.get().abs() < f32::EPSILON);
                    grip.press(true);
                    grip.take();
                    grip.lead(way, 20.0);
                    assert!((0.0..=20.0).contains(&lives.at.get()), "{way}");
                    grip.let_go(speed, 20.0);
                    grip.press(false);
                    grip.hold(wants, [16.0, 28.0], false);
                    let mut frames = 0;
                    while grip.step(1.0 / 60.0) {
                        frames += 1;
                        assert!(
                            (-4.0..24.0).contains(&lives.at.get()),
                            "{way}, {speed}: {}",
                            lives.at.get()
                        );
                    }
                    assert!(frames < 90, "{way}, {speed}: {frames} frames");
                    assert!((lives.at.get() - wants).abs() < 0.01);
                    assert!((lives.scale.get() - 16.0 / 28.0).abs() < 0.001);
                }
            }
        }
    }
}
