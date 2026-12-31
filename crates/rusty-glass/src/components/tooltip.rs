//! Words for a button that has none.

use rune::{HelpLook, Side};

use crate::material3::{Scheme, shape, type_scale};

/// `Tooltip.kt`: `SpacingBetweenTooltipAndAnchor`, `PlainTooltipContentPadding` and
/// `plainTooltipMaxWidth`.
const AWAY: f32 = 4.0;
const PADDING: [f32; 2] = [8.0, 4.0];
const WIDEST: f32 = 200.0;
/// The time and size in which one comes and goes. Compose uses the fast springs of the motion
/// scheme from `0.8`, and Rune takes seconds: these are about when those have arrived.
const COMES: [f64; 2] = [0.15, 0.1];
const FROM: f32 = 0.8;

/// Material's plain tooltip (`PlainTooltipTokens.kt`) as the look of all tooltips of a window.
/// Every icon button of this module has its name for one, and Rune draws it.
///
/// Its words are in `surface` and not in Material's `inverse_on_surface`, as those of a
/// [`Snackbar`](super::Snackbar) are. It is solid: it lies over glass, is small, and is read at a
/// glance. It stands over what it names, where no finger or pointer covers it, and comes for the
/// keyboard as well.
///
/// ```
/// use rune::{Color, Cx, El, el};
/// use rusty_glass::components::tooltip;
/// use rusty_glass::material3::Seed;
///
/// struct App;
///
/// fn view(_: &App, cx: &mut Cx<App>) -> El {
///     let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
///     cx.help_look(tooltip(&scheme));
///     el()
/// }
/// ```
pub fn tooltip(scheme: &Scheme) -> HelpLook {
    let [across, along] = PADDING;
    let [enter, exit] = COMES;
    // Everything of the system's look is replaced, whether light or dark.
    HelpLook::system(false)
        .fill(scheme.inverse_surface)
        .ink(scheme.surface)
        .ring(0.0, scheme.inverse_surface)
        .radius(shape::EXTRA_SMALL)
        .padding(across, along)
        .font(type_scale::BODY_SMALL)
        .max_width(Some(WIDEST))
        .gap(AWAY)
        .side(Side::Top)
        .fade(enter, exit, FROM)
        .on_focus(true)
}
