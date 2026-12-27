//! Filter chips (T `FilterChipTokens`).

use rune::{Color, El, icon, row, text};
use sung_assets::{CHECK, Glyph};
use sung_theme::{Theme, metrics, motion, shape, space, state, type_scale};

use crate::focus::ring_on;
use crate::weight::weighed;

/// A chip 32 high in a target 48 high. Chosen, it takes the strong ink and a check, because a
/// change of fill alone would not be told apart by everyone.
pub fn chip(t: &Theme, key: &str, label: &str, selected: bool) -> El {
    choice(t, key, label, selected, None)
}

/// The same with a small picture before the word, drawn in the ink it is given.
pub fn chip_with(
    t: &Theme,
    key: &str,
    label: &str,
    selected: bool,
    picture: impl FnOnce(Color) -> El,
) -> El {
    let (_, ink, _) = colours(t, selected);
    choice(t, key, label, selected, Some(picture(ink)))
}

/// The fill, the ink and the line around it.
fn colours(t: &Theme, selected: bool) -> (Color, Color, Color) {
    if selected {
        (t.primary, t.on_primary, t.primary)
    } else {
        (Color::TRANSPARENT, t.on_surface_variant, t.outline_variant)
    }
}

fn choice(t: &Theme, key: &str, label: &str, selected: bool, picture: Option<El>) -> El {
    let (fill, ink, line) = colours(t, selected);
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
    // One with a picture is named by a person, at any length, and ends where its row does.
    let words = if picture.is_some() {
        crate::line(label, type_scale::LABEL_LARGE, ink).min_w(0.0)
    } else {
        text(label)
            .font(weighed(type_scale::LABEL_LARGE))
            .color(ink)
    };
    let face = row()
        .max_w_full()
        .min_w(0.0)
        .h(metrics::CHIP)
        .pl(if selected || picture.is_some() {
            space::S
        } else {
            space::L
        })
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
        .children(picture)
        .child(words)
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
    outlined(t, key, Some(glyph), label, t.on_surface)
}

/// A chip that offers something the person may have in mind (T `SuggestionChipTokens`): only a
/// word and a line around it.
pub fn suggestion_chip(t: &Theme, key: &str, label: &str) -> El {
    outlined(t, key, None, label, t.on_surface_variant)
}

fn outlined(t: &Theme, key: &str, glyph: Option<&'static Glyph>, label: &str, ink: Color) -> El {
    let glyph = glyph.map(|glyph| {
        icon(glyph.at(metrics::GLYPH_SMALL), metrics::GLYPH_SMALL).color(t.on_surface)
    });
    let face = row()
        .h(metrics::CHIP)
        .pl(if glyph.is_some() { space::S } else { space::L })
        .pr(space::L)
        .gap(space::S)
        .center_y()
        .radius(shape::SMALL)
        .motion(motion::FAST_EFFECTS)
        .border(1.0, t.outline_variant)
        .group_fill(state::hover(t.on_surface))
        .group_press()
        .press_fill(state::press(t.on_surface))
        .children(glyph)
        .child(
            text(label)
                .font(weighed(type_scale::LABEL_LARGE))
                .color(ink),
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
