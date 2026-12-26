//! Material's expressive springs: five of its six. Nothing here moves by the slow spatial one.
//!
//! M `/styles/motion/overview/specs`, T `ExpressiveMotionTokens`. Material publishes a damping
//! ratio and a stiffness for a unit mass, which is an angular frequency of `sqrt(stiffness)`.
//!
//! Spatial springs move and resize things and may pass their target. Effects springs carry
//! colour and opacity and never do. Fast is for small things, default for part of the screen,
//! slow for all of it.

use rune::{Anim, Edge, El, Spring, SpringPair, Transition};

/// Presses, shape changes, a field widening. 0.6 / 800.
pub const FAST_SPATIAL: Spring = spring(0.6, 800.0);
/// Panes, menus, the volume control, navigation folding. 0.8 / 380.
pub const DEFAULT_SPATIAL: Spring = spring(0.8, 380.0);
/// Hover and small fades. 1 / 3800.
pub const FAST_EFFECTS: Spring = spring(1.0, 3800.0);
/// Pages fading between destinations. 1 / 1600.
pub const DEFAULT_EFFECTS: Spring = spring(1.0, 1600.0);
/// The background behind a cover. 1 / 800.
pub const SLOW_EFFECTS: Spring = spring(1.0, 800.0);

/// The last share of the way out over which something that slides away may fade: it is off the
/// edge by then, so nobody sees it.
pub const UNSEEN: f32 = 0.01;

/// How long a wait lasts before anything says so. Material shows an indicator for waits over
/// 200 ms (M `/components/loading-indicator/guidelines`).
pub const LOADING_DELAY: f32 = 0.2;

/// How long the now playing page takes to open or close. After this [`DEFAULT_SPATIAL`] has less
/// than a tenth of a point left of the height of any window.
pub const PAGE_SECONDS: f64 = 0.6;

/// How long the cover of the song is painted over everything on its way between the bar and the
/// page. Rune lets go of it later than the eye would: when it is a few thousandths of a point from
/// its place, after 0.8 s. What stands on it has to stay above it until then.
pub const FLIGHT_SECONDS: f64 = 1.0;

/// When a cover that flies with the now playing page has nine tenths of its way behind it: where
/// [`DEFAULT_SPATIAL`] is at 0.9.
pub const COVER_NEAR_SECONDS: f64 = 0.153;

/// When [`DEFAULT_SPATIAL`] is first where it is going, before it goes past and comes back. What
/// flies to a place where its like already lies is taken away then: past that a large thing on
/// its way to a small one would be smaller still for a while.
pub const THERE_SECONDS: f64 = 0.213;

/// How long a snackbar without an action stays: the short end of 4 to 10 s
/// (M `/components/snackbar/guidelines`).
pub const SNACKBAR_SECONDS: f64 = 4.0;

const fn spring(damping_ratio: f32, stiffness: f32) -> Spring {
    Spring::from_omega_zeta(square_root(stiffness), damping_ratio)
}

/// Newton's method, because the standard square root is not `const`.
const fn square_root(value: f32) -> f32 {
    let mut root = value;
    let mut step = 0;
    while step < 24 {
        root = f32::midpoint(root, value / root);
        step += 1;
    }
    root
}

/// Appear and leave by opacity alone: snackbars and headings.
pub fn fade() -> Transition {
    Transition::opacity().springs(SpringPair::new(DEFAULT_EFFECTS, FAST_EFFECTS))
}

/// One text taking the place of another: the old one is all but gone when the new one begins to
/// show, so the two are never read through each other (M `/styles/motion/transitions`, "Fade
/// through").
pub fn through() -> Transition {
    let mut transition = fade();
    transition.insertion.opacity_window = (HANDOVER, 1.0);
    transition.removal.opacity_window = (HANDOVER, 1.0);
    transition
}

/// The share of either way that passes while the other text is the one to be seen. Material
/// gives the old one 35 %; the springs overlap a little, so this is less.
const HANDOVER: f32 = 0.3;

/// One picture taking the place of another where it stands: the new one is there at once, under
/// the old one, which fades. If both faded, what is behind them would show halfway. It holds for
/// any number of them one after the other, however quickly they come.
pub fn over(spring: Spring) -> Transition {
    Transition::asymmetric(Transition::identity(), Transition::opacity())
        .springs(SpringPair::new(spring, spring))
}

/// One page taking the place of another, as [`over`], in a tenth of a second: the new one can be
/// read when the eye gets there. The old one has to bring the ground it stands on.
pub fn page() -> Transition {
    over(FAST_EFFECTS)
}

/// Lets a page that leaves `holder` go as in [`page`], and from where it was in the window, if what
/// holds it is somewhere else from one frame to the next: `by` is the way back to the old place.
pub fn page_stays(holder: El, by: f32) -> El {
    holder
        .child_exit(Transition::offset(by, 0.0).combined(Transition::opacity()))
        .child_exit_motion(Anim::INSTANT)
        .child_exit_opacity_motion(FAST_EFFECTS)
}

/// Something that comes in from an edge of the window and goes back over it, on
/// [`DEFAULT_SPATIAL`] both ways. It is never seen to fade: its glass needs what is behind it, and
/// two texts would show through each other. Rune fades whatever leaves, so that waits until it is
/// gone. The opacity has a course of its own, which has arrived from the start, because Rune
/// forgets to wait when something turns back before its opacity has arrived.
///
/// If movement is to be avoided, `still`, it fades where it is (M `/styles/motion/overview`,
/// "Reduced motion").
pub fn slide(el: El, edge: Edge, still: bool) -> El {
    if still {
        return el.transition(fade());
    }
    el.transition(Transition::move_edge(edge).fade_last(UNSEEN))
        .transition_motion(DEFAULT_SPATIAL, DEFAULT_SPATIAL)
        .transition_opacity_motion(Anim::INSTANT, DEFAULT_SPATIAL)
}

/// A dialog, which comes up a little smaller than it is, on [`DEFAULT_SPATIAL`]: [`FAST_SPATIAL`]
/// is for things as small as a button and would carry a panel of words well past its size
/// (M `/styles/motion/overview/specs`).
///
/// The panel is nearly solid after 0.06 s. What is written on it should come in by
/// [`through`], so it is never read over the words behind the panel.
pub fn grow(el: El) -> El {
    el.transition(Transition::scale(GROW_FROM).combined(Transition::opacity()))
        .transition_motion(DEFAULT_SPATIAL, DEFAULT_SPATIAL)
        .transition_opacity_motion(FAST_EFFECTS, FAST_EFFECTS)
}

/// The size a dialog starts at.
const GROW_FROM: f32 = 0.92;

#[cfg(test)]
mod tests {
    use super::*;

    /// How much of the way a spring of Material has behind it.
    fn way(damping: f64, stiffness: f64, t: f64) -> f64 {
        let own = stiffness.sqrt();
        let (falls, swings) = (damping * own, own * (1.0 - damping * damping).sqrt());
        let (sin, cos) = (swings * t).sin_cos();
        1.0 - (-falls * t).exp() * (cos + falls / swings * sin)
    }

    #[test]
    fn the_times_of_a_flight_are_those_of_its_spring() {
        let at = |t| way(0.8, 380.0, t);
        assert!((at(COVER_NEAR_SECONDS) - 0.9).abs() < 0.005);
        assert!((at(THERE_SECONDS) - 1.0).abs() < 0.005);
        assert!(at(THERE_SECONDS - 0.02) < 0.99);
    }
}
