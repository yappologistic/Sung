//! The motion schemes: springs by what moves and how large it is.

use rune::Spring;

/// Six springs, ready for everything in Rune that takes one.
///
/// *Spatial* springs move, resize and reshape, and may go past their target. *Effects* springs
/// carry colour and opacity and never do. *Fast* is for small things such as a switch, *default*
/// for what takes part of the screen, *slow* for what takes all of it
/// (<https://m3.material.io/styles/motion/overview/specs>).
///
/// Glass has springs of its own, which the [`Stage`](crate::Stage) steps. These are for what is not
/// glass.
///
/// ```
/// use rune::el;
/// use rusty_glass::material3::MotionScheme;
///
/// let motion = MotionScheme::EXPRESSIVE;
/// let panel = el().motion(motion.default_spatial);
/// # let _ = panel;
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MotionScheme {
    /// Movement of small things.
    pub fast_spatial: Spring,
    /// Movement of what takes part of the screen.
    pub default_spatial: Spring,
    /// Movement of what fills the screen.
    pub slow_spatial: Spring,
    /// Colour and opacity of small things.
    pub fast_effects: Spring,
    /// Colour and opacity of what takes part of the screen.
    pub default_effects: Spring,
    /// Colour and opacity of what fills the screen.
    pub slow_effects: Spring,
}

impl MotionScheme {
    /// Material's own choice: things go visibly past their place and come back
    /// (`ExpressiveMotionTokens.kt` in `androidx.compose.material3`,
    /// <https://github.com/androidx/androidx/blob/androidx-main/compose/material3/material3/src/commonMain/kotlin/androidx/compose/material3/tokens/ExpressiveMotionTokens.kt>).
    pub const EXPRESSIVE: Self = Self::spatial([(0.6, 800.0), (0.8, 380.0), (0.8, 200.0)]);

    /// For tools that should not draw attention to themselves: hardly past the place at all
    /// (`StandardMotionTokens.kt`, beside the other).
    pub const STANDARD: Self = Self::spatial([(0.9, 1400.0), (0.9, 700.0), (0.9, 300.0)]);

    /// The effects springs are the same in both schemes.
    const fn spatial([fast, default, slow]: [(f32, f32); 3]) -> Self {
        Self {
            fast_spatial: spring(fast),
            default_spatial: spring(default),
            slow_spatial: spring(slow),
            fast_effects: spring((1.0, 3800.0)),
            default_effects: spring((1.0, 1600.0)),
            slow_effects: spring((1.0, 800.0)),
        }
    }
}

impl Default for MotionScheme {
    fn default() -> Self {
        Self::EXPRESSIVE
    }
}

/// Material publishes a damping ratio and the stiffness for a mass of 1, whose root is the angular
/// frequency.
const fn spring((damping, stiffness): (f32, f32)) -> Spring {
    Spring::from_omega_zeta(square_root(stiffness), damping)
}

/// Newton's method, because the square root of the standard library is not `const`.
const fn square_root(value: f32) -> f32 {
    let mut root = value;
    let mut step = 0;
    while step < 24 {
        root = f32::midpoint(root, value / root);
        step += 1;
    }
    root
}
