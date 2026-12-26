//! Springs, and the plan a piece follows when it comes out of another.
//!
//! Every moving thing here has one value on one spring. What depends on it is a fixed range of
//! that value ([`plan`]), so an interruption at any moment can never put the phases out of order:
//! the value turns round with the speed it has, and everything else follows.

/// A spring for unit mass, written as damping ratio and stiffness.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spring {
    pub damping: f32,
    pub stiffness: f32,
}

const fn spring(damping: f32, stiffness: f32) -> Spring {
    Spring { damping, stiffness }
}

/// A piece comes out: slow, and a little past its place.
pub(crate) const EMERGE: Spring = spring(0.75, 50.0);
/// A piece goes back: slow, and never past the edge that hides it.
pub(crate) const TUCK: Spring = spring(1.0, 50.0);
/// A piece opens like a menu, or is one of many that come and go. Material 3's expressive default
/// spatial spring: half of the way in 78 ms, and 1.5 % past the end, which is 4 points on a menu of
/// 300. The fast one passes a way this long by 28. Back, it takes [`CLOSE`].
pub(crate) const QUICK: Spring = spring(0.8, 380.0);
/// A piece without a parent forms where it stands.
pub(crate) const FORM: Spring = spring(1.0, 300.0);
/// The pressed piece grows. Material 3's expressive slow spatial spring.
pub(crate) const GROW: Spring = spring(0.8, 200.0);
/// Corners change. Material 3's expressive fast spatial spring: the shape has turned before the
/// size arrives, and that gap in time is the squeeze.
pub(crate) const CORNER: Spring = spring(0.6, 800.0);
/// The same where a corner or a phase runs into its end: a pill cannot be rounder than round, and
/// a spring that rings there would stop dead.
pub(crate) const CLOSE: Spring = spring(1.0, 800.0);
/// Neighbours give way, late and softly.
pub(crate) const YIELD: Spring = spring(0.45, 60.0);
/// Colour, light and opacity. Material 3's default effects spring, which cannot overshoot.
pub(crate) const EFFECT: Spring = spring(1.0, 1600.0);
/// Glass that is there at once, such as a menu at the pointer. Material 3's fast effects spring:
/// nine tenths in 63 ms.
pub(crate) const APPEAR: Spring = spring(1.0, 3800.0);
/// The edge of a selection that leads.
pub(crate) const LEAD: Spring = spring(0.7, 700.0);
/// The edge that follows.
pub(crate) const TRAIL: Spring = spring(0.8, 300.0);

/// Seconds between the starts of staggered pieces.
pub(crate) const STAGGER: f32 = 0.04;
/// A short tap plays this much of the growth before it turns back.
pub(crate) const TAP: f32 = 0.75;

/// A value on a spring.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Value {
    pub at: f32,
    pub speed: f32,
    pub to: f32,
}

impl Value {
    pub(crate) const fn resting(at: f32) -> Self {
        Self {
            at,
            speed: 0.0,
            to: at,
        }
    }

    pub(crate) fn snap(&mut self) {
        self.at = self.to;
        self.speed = 0.0;
    }

    /// Whether it has arrived. Arriving is exact: [`step`](Self::step) snaps to the target.
    pub(crate) fn rests(&self) -> bool {
        self.at.to_bits() == self.to.to_bits() && self.speed == 0.0
    }

    /// Advances by `dt` seconds along the exact solution of the damped oscillator, so the result
    /// does not depend on the frame rate. Within `near` of the target and slow, it lands.
    pub(crate) fn step(&mut self, spring: Spring, dt: f32, near: f32) {
        if self.rests() || dt <= 0.0 {
            return;
        }
        let w = spring.stiffness.sqrt();
        let z = spring.damping;
        let from = self.at - self.to;
        let decay = (-z * w * dt).exp();
        let (offset, speed) = if z < 1.0 {
            let wd = w * (1.0 - z * z).sqrt();
            let (sin, cos) = (wd * dt).sin_cos();
            (
                decay * (from * cos + (self.speed + z * w * from) / wd * sin),
                decay * (self.speed * cos - (z * w * self.speed + w * w * from) / wd * sin),
            )
        } else {
            let slope = self.speed + w * from;
            (
                decay * (from + slope * dt),
                decay * (self.speed - slope * w * dt),
            )
        };
        self.at = self.to + offset;
        self.speed = speed;
        if offset.abs() < near && speed.abs() < near * 10.0 {
            self.snap();
        }
    }
}

/// How far `value` is on its way between two points, 0 to 1. It starts and ends level: a phase that
/// began at full speed would show as a jolt in the middle of a movement that is itself smooth.
pub(crate) fn range(value: f32, from: f32, to: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The smaller of two positive numbers, without a corner where one takes over from the other.
pub(crate) fn soft_min(a: f32, b: f32) -> f32 {
    if a <= 0.0 || b <= 0.0 {
        return 0.0;
    }
    a / (1.0 + (a / b).powi(4)).sqrt().sqrt()
}

/// Everything that follows from the progress of a piece: 0 behind its parent, 1 in place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Plan {
    /// 0 the size it hides at, 1 full size.
    pub size: f32,
    /// 0 a circle, 1 the full width. Only for pieces that unroll.
    pub unroll: f32,
    /// Opacity of what is written on it.
    pub content: f32,
    /// Points within which it joins its neighbours, for a piece as large as they come.
    pub reach: f32,
}

/// The phases of coming out. Going back runs the same ranges the other way: content is gone
/// first, the piece slides at full size, and shrinks only when it is nearly home. That order
/// makes it look absorbed.
pub(crate) fn plan(progress: f32, unrolls: bool) -> Plan {
    Plan {
        size: range(progress, 0.0, 0.6),
        unroll: range(progress, 0.6, 1.0),
        // Once there is room for it. A row has room only when it is nearly spread.
        content: if unrolls {
            range(progress, 0.8, 1.0)
        } else {
            range(progress, 0.58, 0.88)
        },
        // A parabola that is zero at both ends and 60 points in the middle.
        reach: (240.0 * progress * (1.0 - progress)).max(0.0),
    }
}

/// A piece that opens joins its parent over this many points until the two part: a neck as wide as
/// that of a round button that comes out of a bar ([`plan`]). At the start, where both have one
/// outline, a join adds nothing, so it need not come on slowly.
const JOIN: f32 = 40.0;
/// How much rounder than at its place a piece is on its way: this share of a pill.
const DROP: f32 = 0.55;
/// How far its width stays behind its length.
const LAG: f32 = 0.2;

/// What is seen of a piece that opens, at one progress.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Opening {
    /// How far the side next to the parent is on its way.
    pub near: f32,
    /// How far the two sides across the way are.
    pub wide: f32,
    /// 0 for its own corners, 1 for a pill.
    pub round: f32,
    /// Opacity of the glass.
    pub glass: f32,
    /// Opacity of what is written on it.
    pub content: f32,
    /// Points within which it joins its parent.
    pub reach: f32,
}

/// The phases of opening. The far side needs none. It is the progress.
///
/// The glass stands on the outline of its parent at first and must not cover it at once. The words
/// come from a third of the way on: a menu may take no longer than it takes to look at it.
pub(crate) fn opening(progress: f32) -> Opening {
    let left = 1.0 - progress.clamp(0.0, 1.0);
    Opening {
        // Twice as fast at first, and arriving without speed: it must not go past its place, where
        // it would come away from the parent and back.
        near: 1.0 - left * left,
        wide: progress - LAG * progress.clamp(0.0, 1.0) * left,
        round: DROP * range(progress, 0.0, 0.3) * (1.0 - range(progress, 0.35, 0.95)),
        glass: range(progress, 0.0, 0.25),
        content: range(progress, 0.33, 0.75),
        reach: JOIN * (1.0 - range(progress, 0.5, 0.92)),
    }
}

/// How round the corners of the parent get while something leaves it: 0 as they are, 1 as round as
/// they can be. A piece on its way out pulls the side out into a bulge, and with tight corners the
/// outline of both would be an octagon. It is over before they part.
pub(crate) fn strain(progress: f32) -> f32 {
    range(progress, 0.0, 0.15) * (1.0 - range(progress, 0.4, 0.85))
}

/// Corner radius of a pressed piece of this height, in points. Straight between the entries.
pub(crate) fn pressed_radius(height: f32) -> f32 {
    interpolate(
        height,
        &[
            (32.0, 8.0),
            (40.0, 12.0),
            (56.0, 16.0),
            (64.0, 16.0),
            (96.0, 20.0),
            (136.0, 24.0),
        ],
    )
}

/// Straight lines between the points of `table`, level outside it.
pub(crate) fn interpolate(x: f32, table: &[(f32, f32)]) -> f32 {
    let mut before: Option<(f32, f32)> = None;
    for &(at, value) in table {
        if x <= at {
            return match before {
                Some((from, start)) => start + (value - start) * (x - from) / (at - from),
                None => value,
            };
        }
        before = Some((at, value));
    }
    before.map_or(0.0, |(_, value)| value)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Spring; 11] = [
        EMERGE, TUCK, QUICK, FORM, GROW, CORNER, CLOSE, YIELD, EFFECT, LEAD, TRAIL,
    ];

    fn moving() -> Value {
        Value {
            at: 0.2,
            speed: 3.0,
            to: 1.0,
        }
    }

    #[test]
    fn a_spring_does_not_depend_on_the_frame_rate() {
        for spring in ALL {
            let mut coarse = moving();
            coarse.step(spring, 0.048, 0.0);
            let mut fine = moving();
            for _ in 0..12 {
                fine.step(spring, 0.004, 0.0);
            }
            assert!((coarse.at - fine.at).abs() < 1e-3, "{spring:?}");
            assert!((coarse.speed - fine.speed).abs() < 2e-2, "{spring:?}");
        }
    }

    #[test]
    fn a_new_target_changes_neither_place_nor_speed() {
        for spring in ALL {
            let mut value = moving();
            value.step(spring, 0.03, 0.0);
            let before = value;
            value.to = -1.0;
            value.step(spring, 1e-5, 0.0);
            assert!((value.at - before.at).abs() < 1e-3);
            assert!((value.speed - before.speed).abs() < 5e-2);
        }
    }

    #[test]
    fn every_spring_lands_exactly_and_soon() {
        for spring in ALL {
            let mut value = moving();
            let frames = (0..240).take_while(|_| {
                value.step(spring, 1.0 / 60.0, 0.001);
                !value.rests()
            });
            assert!(frames.count() < 150, "{spring:?}");
            assert_eq!(value.at.to_bits(), 1.0_f32.to_bits());
        }
    }

    #[test]
    fn content_is_gone_before_the_piece_shrinks() {
        for step in 0..=1000_u16 {
            for unrolls in [false, true] {
                let plan = plan(f32::from(step) / 1000.0, unrolls);
                assert!(plan.content <= 0.0 || plan.size >= 0.98, "{plan:?}");
                assert!(plan.unroll <= 0.0 || plan.size >= 0.9, "{plan:?}");
            }
        }
    }
}
