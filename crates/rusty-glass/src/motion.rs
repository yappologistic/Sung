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

/// A piece comes out, a little past its place: slowly enough to see that it was a part of the other
/// one. In Apple's film a button is in shape after 0.35 s and still after 0.5
/// (<https://developer.apple.com/videos/play/wwdc2025/219/>, 2:56), and so is this one. Menus and
/// their items go home at this pace: at the one they come with, no neck would be seen.
pub(crate) const EMERGE: Spring = spring(0.75, 100.0);
/// A piece goes back, softly at first, so that the neck is seen that catches it, and is gone after
/// 0.5 s as in the same film. The other piece hides it when it arrives, and there it ends, so it
/// never swings. More damping would need a harder start for the same time.
pub(crate) const TUCK: Spring = spring(0.6, 32.0);
/// A piece opens like a menu, or is one of many that come and go. Material 3's expressive default
/// spatial spring: half of the way in 78 ms, and 1.5 % past the end, which is 4 points on a menu of
/// 300. The fast one passes a way this long by 28. Back, it takes [`EMERGE`].
pub(crate) const QUICK: Spring = spring(0.8, 380.0);
/// A piece without a parent forms where it stands.
pub(crate) const FORM: Spring = spring(1.0, 300.0);
/// The pressed piece grows, leans after the finger, and springs back past its size. Apple shows a
/// round button that is 1.17 times as wide after 0.15 to 0.2 s, back in its size 0.17 s after the
/// release, 0.96 at the smallest, and still after 0.5 s
/// (<https://developer.apple.com/videos/play/wwdc2025/219/>, 3:51, measured in the film). This
/// spring is there after 0.15 s, goes a sixth past its end, and is within 2 % of it after 0.5 s.
/// Material's spatial springs hardly swing at that pace.
pub(crate) const GROW: Spring = spring(0.5, 250.0);
/// Corners change. Material 3's expressive fast spatial spring: the shape has turned before the
/// size arrives, and that gap in time is the squeeze.
pub(crate) const CORNER: Spring = spring(0.6, 800.0);
/// The same where a corner or a phase runs into its end: a pill cannot be rounder than round, and
/// a spring that rings there would stop dead.
pub(crate) const CLOSE: Spring = spring(1.0, 800.0);
/// Neighbours give way a little later than the pressed piece comes: a gap of 8 points is never less
/// than 6 on the way. Compose moves a whole button group on one spring (`ButtonGroup.kt`), and
/// nothing in it is still on its way when the pressed one stands.
pub(crate) const YIELD: Spring = spring(0.6, 200.0);
/// The light of a press goes out more slowly than it comes, within 0.4 s, as in the same film.
pub(crate) const DIM: Spring = spring(1.0, 300.0);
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
    /// does not depend on the frame rate. Within `near` of the target and slow, it lands. Far from
    /// 0 there may be no number that near to the target, and the nearest few will do.
    pub(crate) fn step(&mut self, spring: Spring, dt: f32, near: f32) {
        if self.rests() || dt <= 0.0 {
            return;
        }
        let near = near.max(self.to.abs() * 1e-6);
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

/// Points within which a piece joins its parent once it has a waist.
const WAIST: f32 = 36.0;
/// How much shorter the join gets as the two come apart, so that the neck thins before it goes.
const THINS: f32 = 12.0;

/// How much of a join is gone: nothing until `from`, and nearly all of it in the last frames. The
/// higher the `power`, the later.
fn snap(progress: f32, from: f32, power: i32) -> f32 {
    ((progress - from) / (1.0 - from))
        .clamp(0.0, 1.0)
        .powi(power)
}

/// How far the side next to the parent is, with this much of the way `left`. It lets go first, so
/// there are two shapes with a neck between them for most of the way. It starts four times as fast
/// as the rest and arrives without speed: it must not go past its place, where it would come away
/// from the parent and back.
pub(crate) fn near(left: f32) -> f32 {
    1.0 - left.powi(4)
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
        unroll: range(progress, 0.35, 0.9),
        // Once there is room for it. A row has room only when it is nearly spread: before that the
        // end of a line of text would stand beside the glass.
        content: if unrolls {
            range(progress, 0.8, 1.0)
        } else {
            range(progress, 0.58, 0.88)
        },
        // Wide at first, where the piece only bulges out of the other one and a short join would be
        // a crease. Then short, which leaves a waist: a long one would fill it, and the two would be
        // a bar. At the end it snaps: the last of the neck goes in a frame or two.
        reach: {
            let bulge = 240.0 * progress * (1.0 - progress);
            let waist = range(progress, 0.2, 0.6);
            (bulge + (WAIST - THINS * range(progress, 0.7, 0.9) - bulge) * waist).max(0.0)
                * (1.0 - snap(progress, 0.88, 4))
        },
    }
}

/// Points over which the colour of one piece runs into that of another while the two are one drop.
/// Half of them lie on the parent, where the symbol next to an end of a bar begins 20 points in.
const RUN: f32 = 40.0;

/// How far that is at one moment. Colour comes with the bulge, and what is left of the run when the
/// two part is less than the gap between them.
pub(crate) fn run(progress: f32) -> f32 {
    RUN * range(progress, 0.0, 0.25) * (1.0 - range(progress, 0.8, 1.0))
}

/// A piece that opens joins its parent over this many points until the two part: a neck as wide as
/// that of a round button that comes out of a bar ([`plan`]). At the start, where both have one
/// outline, a join adds nothing, so it need not come on slowly.
const JOIN: f32 = 36.0;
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

/// How round the end of a bar is that a piece of the same height makes longer: 1 is a half circle. It
/// takes on the corners of the piece as that begins to show what stands on it.
pub(crate) fn capsule(progress: f32) -> f32 {
    1.0 - range(progress, 0.2, 0.5)
}

/// The phases of opening. The far side needs none. It is the progress.
///
/// The glass stands on the outline of its parent at first. Where the parent is glass, it lies on top
/// and hides it, so the drop has its colour from the first moment that it shows, and to the last:
/// half there, it would hang on the parent as a grey fog. Where the parent is none, the glass must
/// not cover what stands there at once. `parent` is how much of its glass there is. The words come
/// from a third of the way on: a menu may take no longer than it takes to look at it.
pub(crate) fn opening(progress: f32, parent: f32) -> Opening {
    let left = 1.0 - progress.clamp(0.0, 1.0);
    Opening {
        near: near(left),
        wide: progress - LAG * progress.clamp(0.0, 1.0) * left,
        round: DROP * range(progress, 0.0, 0.3) * (1.0 - range(progress, 0.35, 0.95)),
        glass: range(progress, 0.0, 0.25 - 0.21 * parent),
        content: range(progress, 0.33, 0.75),
        reach: JOIN * (1.0 - snap(progress, 0.8, 5)),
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

    const ALL: [Spring; 13] = [
        EMERGE, TUCK, QUICK, FORM, GROW, CORNER, CLOSE, YIELD, DIM, EFFECT, APPEAR, LEAD, TRAIL,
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
            value.step(spring, 1e-6, 0.0);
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

    /// There numbers are so far apart that none lies within `near` of the target but itself.
    #[test]
    fn a_spring_lands_far_from_zero() {
        for spring in ALL {
            for to in [1e5_f32, -3e6, 2e7] {
                let mut value = Value::resting(0.0);
                value.to = to;
                for _ in 0..600 {
                    value.step(spring, 1.0 / 60.0, 0.02);
                }
                assert!(value.rests(), "{spring:?}: {value:?}");
            }
        }
    }

    /// Where it hangs on glass, what is seen of it has its whole colour.
    #[test]
    fn a_drop_is_no_fog() {
        for step in 0..=100_u16 {
            let progress = f32::from(step) / 100.0;
            let [glass, none] = [1.0, 0.0].map(|parent| opening(progress, parent).glass);
            assert!(glass >= 1.0 || progress < 0.05, "{glass} at {progress}");
            assert!(none < 0.3 || progress > 0.08, "{none} at {progress}");
        }
    }

    #[test]
    fn content_is_gone_before_the_piece_shrinks() {
        for step in 0..=1000_u16 {
            for unrolls in [false, true] {
                let plan = plan(f32::from(step) / 1000.0, unrolls);
                assert!(plan.content <= 0.0 || plan.size >= 0.98, "{plan:?}");
                // A word on a row of 130 by 56, with 24 points beside it, stays on the glass.
                let room = plan.content <= 0.0 || (1.0 - plan.unroll) * 74.0 < 24.0;
                assert!(!unrolls || room, "{plan:?}");
            }
        }
    }
}
