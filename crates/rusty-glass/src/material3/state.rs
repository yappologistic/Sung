//! State layers: the ink of a control, thinly over its fill, for each thing that happens to it.
//!
//! The opacities are those of `StateLayerTokens.kt` in `androidx.compose.material3`
//! (<https://github.com/androidx/androidx/blob/androidx-main/compose/material3/material3/src/commonMain/kotlin/androidx/compose/material3/tokens/StateLayerTokens.kt>),
//! described at <https://m3.material.io/foundations/interaction/states/state-layers>. Where two
//! things happen at once only the stronger layer is there.
//!
//! These are for opaque surfaces. On glass a layer of ink alone can take text under its contrast.
//! [`Ground::film`](crate::components::Ground::film) and [`Env::film`](crate::Env::film) take the same
//! numbers and add as much of the tone of the glass as the text needs.

use rune::Color;

use crate::colour;

/// The pointer is over it.
pub const HOVER: f32 = 0.08;
/// It has the keyboard focus.
pub const FOCUS: f32 = 0.10;
/// It is held down.
pub const PRESSED: f32 = 0.10;
/// It is carried around.
pub const DRAGGED: f32 = 0.16;
/// Not a layer: the opacity of `on_surface` as the ink of what cannot be used.
pub const DISABLED: f32 = 0.38;
/// The opacity of `on_surface` as the fill of a button that cannot be used
/// (`FilledButtonTokens.kt`, `DisabledContainerOpacity`, beside the others).
pub const DISABLED_CONTAINER: f32 = 0.10;
/// The opacity of `scrim` over the page behind a dialog (`ScrimTokens.kt`).
pub const SCRIM: f32 = 0.32;

/// `fill` with a layer of `ink` over it, as one opaque colour. Material mixes encoded sRGB, as
/// Rune's windows do.
///
/// ```
/// use rune::{Color, el};
/// use rusty_glass::material3::{Seed, state};
///
/// let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
/// let (fill, ink) = (scheme.primary, scheme.on_primary);
/// let button = el().fill(fill).hover_fill(state::layer(fill, ink, state::HOVER));
/// # let _ = button;
/// ```
pub fn layer(fill: Color, ink: Color, opacity: f32) -> Color {
    let [fill, ink] = [fill, ink].map(colour::encode);
    // The last step makes NaN 0.
    let opacity = opacity.clamp(0.0, 1.0).max(0.0);
    colour::decode(colour::mix(fill, ink, opacity))
}
