//! A colour to choose.

use rune::{Color, El, col, icon};
use sung_assets::CHECK;
use sung_theme::{Theme, metrics, motion, shape, state};

use crate::focus::ring_on;

/// A disc of `fill` with whatever is `on` it. The chosen one has a check in `ink` and the corners
/// of a pressed button, as a toggle has in Expressive (S `ToggleButton.kt`, `shapesFor`), so
/// that it is told by its shape and not by a colour among colours. Chain `on_press` to it.
pub fn swatch(
    t: &Theme,
    key: &str,
    label: &str,
    (fill, ink): (Color, Color),
    on: Option<El>,
    chosen: bool,
) -> El {
    let round = if chosen {
        shape::MEDIUM
    } else {
        shape::full(metrics::BUTTON)
    };
    let mark = chosen.then(|| {
        col()
            .absolute(0.0, 0.0)
            .size(metrics::BUTTON, metrics::BUTTON)
            .center()
            .child(icon(CHECK.at(metrics::GLYPH), metrics::GLYPH).color(ink))
            .transition(motion::fade())
    });
    let disc = col()
        .size(metrics::BUTTON, metrics::BUTTON)
        .center()
        .radius(round)
        .motion(motion::FAST_SPATIAL)
        .fill(fill)
        .group_fill(state::hovered(fill, ink))
        .group_press()
        .press_fill(state::pressed(fill, ink))
        .children(on.filter(|_| !chosen))
        .children(mark)
        .child(ring_on(t, key, round));
    col()
        .key(key)
        .size(metrics::TARGET, metrics::TARGET)
        .center()
        .role("radio")
        .label(label)
        .help(label)
        .checked(chosen)
        .focusable(true)
        .focus_selected(chosen)
        .no_focus_ring()
        .hover_group()
        .press_group()
        .child(disc)
}
