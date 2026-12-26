//! Filter chips (T `FilterChipTokens`).

use rune::{Color, El, icon, row, text};
use sung_assets::{CHECK, Glyph};
use sung_theme::{Theme, metrics, motion, shape, space, state, type_scale};

use crate::focus::ring_on;

/// A chip 32 high in a target 48 high. Chosen, it takes the strong ink and a check, because a
/// change of fill alone would not be told apart by everyone.
pub fn chip(t: &Theme, key: &str, label: &str, selected: bool) -> El {
    let (fill, ink, line) = if selected {
        (t.primary, t.on_primary, t.primary)
    } else {
        (Color::TRANSPARENT, t.on_surface_variant, t.outline_variant)
    };
    let hover = if selected {
        state::hovered(fill, ink)
    } else {
        state::hover(ink)
    };
    let press = if selected {
        state::pressed(fill, ink)
    } else {
        state::press(ink)
    };
    let face = row()
        .h(metrics::CHIP)
        .pl(if selected { space::S } else { space::L })
        .pr(space::L)
        .gap(space::S)
        .center_y()
        .radius(shape::SMALL)
        .motion(motion::FAST_EFFECTS)
        .fill(fill)
        .border(1.0, line)
        .group_fill(hover)
        .group_press()
        .press_fill(press)
        .children(
            selected.then(|| icon(CHECK.at(metrics::GLYPH_SMALL), metrics::GLYPH_SMALL).color(ink)),
        )
        .child(text(label).font(type_scale::LABEL_LARGE).color(ink))
        .child(ring_on(t, key, shape::SMALL));
    row()
        .key(key)
        .h(metrics::TARGET)
        .center_y()
        .role("radio")
        .label(label)
        .checked(selected)
        .focusable(true)
        .no_focus_ring()
        .focus_selected(selected)
        .hover_group()
        .press_group()
        .child(face)
}

/// A chip that goes somewhere (T `AssistChipTokens`): a glyph, a word and a line around them.
pub fn assist_chip(t: &Theme, key: &str, glyph: &'static Glyph, label: &str) -> El {
    let face = row()
        .h(metrics::CHIP)
        .pl(space::S)
        .pr(space::L)
        .gap(space::S)
        .center_y()
        .radius(shape::SMALL)
        .motion(motion::FAST_EFFECTS)
        .border(1.0, t.outline_variant)
        .group_fill(state::hover(t.on_surface))
        .group_press()
        .press_fill(state::press(t.on_surface))
        .child(icon(glyph.at(metrics::GLYPH_SMALL), metrics::GLYPH_SMALL).color(t.on_surface))
        .child(
            text(label)
                .font(type_scale::LABEL_LARGE)
                .color(t.on_surface),
        )
        .child(ring_on(t, key, shape::SMALL));
    row()
        .key(key)
        .h(metrics::TARGET)
        .center_y()
        .role("button")
        .label(label)
        .focusable(true)
        .no_focus_ring()
        .hover_group()
        .press_group()
        .child(face)
}
