//! State layers: one ink at a few strengths over whatever is behind
//! (M `/foundations/interaction/states/state-layers`, T `StateLayerTokens`).

use rune::Color;

use crate::contrast::over;

/// Hovered.
pub const HOVER: f32 = 0.08;
/// Pressed, and focused from the keyboard.
pub const PRESS: f32 = 0.10;
/// The ink of a control that cannot be used.
pub const DISABLED: f32 = 0.38;
/// The square behind the glyph of a toggle that is on. It comes with a dot in full ink, because
/// this alone is only 1.3:1.
pub const SELECTED: f32 = 0.14;

/// The layer of a hovered control.
pub fn hover(ink: Color) -> Color {
    ink.alpha(HOVER)
}

/// The four strengths of a day in the calendar of listening. Each stands out from the one before
/// it by about the same, in both themes (the old Sung measured them: 1.4 to 1.5 between two).
pub const DAYS: [f32; 4] = [0.35, 0.55, 0.78, 1.0];

/// The layer of a pressed control.
pub fn press(ink: Color) -> Color {
    ink.alpha(PRESS)
}

/// The square behind a toggle that is on.
pub(crate) fn selected(ink: Color) -> Color {
    ink.alpha(SELECTED)
}

/// `ink` on a control that cannot be used.
pub fn disabled(ink: Color) -> Color {
    ink.alpha(DISABLED)
}

/// The fill of a button that cannot be used (T `FilledButtonTokens`, `DisabledContainerOpacity`).
pub fn disabled_fill(ink: Color) -> Color {
    ink.alpha(0.1)
}

/// `fill` with a hover layer of `ink` over it. For a control with a fill of its own, because the
/// renderer replaces the fill of a hovered control and does not stack on it.
pub fn hovered(fill: Color, ink: Color) -> Color {
    over(hover(ink), fill)
}

/// The same for a pressed control.
pub fn pressed(fill: Color, ink: Color) -> Color {
    over(press(ink), fill)
}
