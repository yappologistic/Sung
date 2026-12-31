//! The shape scale: corner radii in points.
//!
//! The steps are those of `ShapeTokens.kt` in `androidx.compose.material3`
//! (<https://github.com/androidx/androidx/blob/androidx-main/compose/material3/material3/src/commonMain/kotlin/androidx/compose/material3/tokens/ShapeTokens.kt>),
//! described at <https://m3.material.io/styles/shape/corner-radius-scale>. The increased ones and
//! 48 came with Material 3 Expressive. They fit [`Piece::radius`](crate::Piece::radius) as well as
//! [`El::radius`](rune::El::radius).

use crate::shape::concentric;

/// 0.
pub const NONE: f32 = 0.0;
/// 4: tooltips, the inner corners of a list in segments.
pub const EXTRA_SMALL: f32 = 4.0;
/// 8: chips.
pub const SMALL: f32 = 8.0;
/// 12: cards.
pub const MEDIUM: f32 = 12.0;
/// 16: menus and small floating buttons.
pub const LARGE: f32 = 16.0;
/// 20: larger floating buttons.
pub const LARGE_INCREASED: f32 = 20.0;
/// 28: dialogs and sheets.
pub const EXTRA_LARGE: f32 = 28.0;
/// 32.
pub const EXTRA_LARGE_INCREASED: f32 = 32.0;
/// 48.
pub const EXTRA_EXTRA_LARGE: f32 = 48.0;

/// The radius that makes a box of this height a capsule, Material's "full".
pub const fn full(height: f32) -> f32 {
    height * 0.5
}

/// The radius for something `gap` points inside a box with corners of `outer`, down to a square
/// one: [`concentric`] with nothing to keep it round. Both corners then turn around the same
/// centre.
///
/// ```
/// use rusty_glass::material3::shape;
///
/// // A row in a menu that keeps 4 points of room around its rows.
/// assert!((shape::inside(shape::LARGE, 4.0) - 12.0).abs() < 1e-6);
/// ```
pub const fn inside(outer: f32, gap: f32) -> f32 {
    concentric(outer, gap, 0.0)
}
