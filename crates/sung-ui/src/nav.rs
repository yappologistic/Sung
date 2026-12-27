//! The items of the rail and of the floating navigation bar, and the pill that marks one of them.
//!
//! There is one pill for all items, and it glides from one to the next beneath them. It can be
//! caught halfway like anything else on a spring. Compose widens a new pill under the new item
//! while the old one fades (S `NavigationItem.kt`); one that goes there says where one came from.

use rune::{Anim, Color, El, TextStyle, col, el, icon, row, text};
use sung_assets::Glyph;
use sung_theme::{Theme, metrics, motion, shape, space, state, type_scale};

use crate::focus::{ring, ring_on};
use crate::weight::weighed;

/// An item of the rail: a glyph in a 56 by 32 pill over its name, or, when the rail is `open`,
/// both side by side in a row 56 high (T `NavigationRail*Tokens`). From one to the other the pill
/// and the glyph go with the rail's edge, and the old name is gone before the new one is there.
///
/// The pill of the chosen one is not in here: see [`rail_marker`].
pub fn rail_item(
    t: &Theme,
    key: &str,
    glyph: &'static Glyph,
    label: &str,
    selected: bool,
    open: bool,
) -> El {
    let (wide, high) = metrics::RAIL_INDICATOR;
    let ink = if selected {
        t.on_secondary_container
    } else {
        t.on_surface_variant
    };
    let sign = icon(glyph.at(metrics::GLYPH), metrics::GLYPH)
        .color(ink)
        .frame_motion(motion::DEFAULT_SPATIAL);
    let name = |style: TextStyle, ink: Color| {
        text(label)
            .key(format!("{key}/{}", if open { "beside" } else { "below" }))
            .font(weighed(style))
            .color(ink)
            .transition(motion::through())
            .frame_motion(Anim::INSTANT)
    };
    let item = |face: El| {
        face.group_fill(state::hover(ink))
            .group_press()
            .press_fill(state::press(ink))
            .motion(motion::FAST_EFFECTS)
            .frame_motion(motion::DEFAULT_SPATIAL)
    };
    let base = col()
        .key(key)
        .w_full()
        .h(metrics::RAIL_ITEM)
        .frame_motion(motion::DEFAULT_SPATIAL)
        .role("tab")
        .label(label)
        .a11y_selected(selected)
        .focus_selected(selected)
        .focusable(true)
        .no_focus_ring()
        .hover_group()
        .press_group();
    if open {
        let face = row()
            .grow(1.0)
            .mx(space::M)
            .px(space::L)
            .gap(space::M)
            .center_y()
            .radius(shape::full(metrics::RAIL_ITEM))
            .child(sign)
            .child(name(type_scale::LABEL_LARGE, ink))
            .child(ring_on(t, key, shape::full(metrics::RAIL_ITEM)));
        return base.child(item(face));
    }
    let style = if selected {
        type_scale::LABEL_MEDIUM_STRONG
    } else {
        type_scale::LABEL_MEDIUM
    };
    let words = if selected {
        t.on_surface
    } else {
        t.on_surface_variant
    };
    let face = col()
        .size(wide, high)
        .center()
        .radius(shape::full(high))
        .child(sign)
        .child(ring_on(t, key, shape::full(high)));
    base.items_center()
        .gap(space::XS)
        .child(item(face))
        .child(name(style, words))
}

/// The pill under the chosen item of a rail `width` wide, whose items are [`rail_item`]s one
/// [`space::XS`] apart: `top` is where the chosen one begins. It has to stand before the items, so
/// that it lies under them.
pub fn rail_marker(t: &Theme, top: f32, width: f32, open: bool) -> El {
    let (wide, high) = if open {
        (width - 2.0 * space::M, metrics::RAIL_ITEM)
    } else {
        metrics::RAIL_INDICATOR
    };
    marker(t, "rail marker", t.secondary_container, [wide, high])
        .absolute((width - wide) * 0.5, top)
}

/// The pill under the chosen line of a list of places beside a page. `top` is where that line
/// begins, and it has to stand before the lines.
pub fn side_marker(t: &Theme, top: f32, size: [f32; 2]) -> El {
    marker(t, "side marker", t.secondary_container, size).absolute(0.0, top)
}

/// The pill under item `at` of the floating bar, when its `count` items share `width`.
#[expect(clippy::cast_precision_loss, reason = "a handful of items")]
pub fn bar_marker(t: &Theme, at: usize, count: usize, width: f32) -> El {
    let each = width / count.max(1) as f32;
    let (fill, _) = t.chosen(t.on_surface);
    marker(t, "nav marker", fill, [each, metrics::NAV_ITEM])
        .absolute(space::XS + each * at as f32, space::XS)
}

fn marker(t: &Theme, key: &str, fill: Color, [wide, high]: [f32; 2]) -> El {
    el().key(key)
        .size(wide, high)
        .radius(shape::full(high))
        .fill(fill)
        .a11y_hidden()
        // With high contrast the words on it are the inverse of the others, and those would not be
        // seen until it had come.
        .frame_motion(if t.high_contrast {
            Anim::INSTANT
        } else {
            motion::DEFAULT_SPATIAL.into()
        })
}

/// An item of the floating bar: a glyph over its name in a pill 56 high. It stands on glass,
/// where only full ink can be read, so the one that is chosen says so by weight and by the pill
/// under it, [`bar_marker`].
pub fn bar_item(t: &Theme, key: &str, glyph: &'static Glyph, label: &str, selected: bool) -> El {
    let ink = t.on_surface;
    let style = if selected {
        type_scale::LABEL_MEDIUM_STRONG
    } else {
        type_scale::LABEL_MEDIUM
    };
    let ink = if selected { t.chosen(ink).1 } else { ink };
    // The sign of the chosen one is not its own, see [`bar_sign`]: here is only the room for it.
    let sign = if selected {
        el().size(metrics::GLYPH, metrics::GLYPH)
    } else {
        icon(glyph.at(metrics::GLYPH), metrics::GLYPH).color(ink)
    };
    let item = col()
        .key(key)
        .grow(1.0)
        .min_w(0.0)
        .h(metrics::NAV_ITEM)
        .center()
        .gap(space::XXS)
        .radius(shape::full(metrics::NAV_ITEM))
        .role("tab")
        .label(label)
        .a11y_selected(selected)
        .focus_selected(selected)
        .focusable(true)
        .motion(motion::FAST_EFFECTS)
        .hover_fill(if selected {
            Color::TRANSPARENT
        } else {
            state::hover(ink)
        })
        .press_fill(state::press(ink))
        .child(sign)
        .child(text(label).font(weighed(style)).color(ink));
    ring(t, item)
}

/// The sign of the chosen item, laid over the bar. It is one of its own because the folded bar
/// shows it too: it goes there and comes back, and is never seen twice. `at` as in [`bar_marker`],
/// and `None` for the middle of the circle that is left of a folded bar.
#[expect(clippy::cast_precision_loss, reason = "a bar has a handful of places")]
pub fn bar_sign(t: &Theme, glyph: &'static Glyph, at: Option<(usize, usize, f32)>) -> El {
    let middle = (metrics::NAV_BAR - metrics::GLYPH) * 0.5;
    let (x, y, ink) = match at {
        Some((at, count, width)) => {
            let each = width / count.max(1) as f32;
            let name = space::XXS + type_scale::LABEL_MEDIUM.line_height;
            let left = space::XS + each * at as f32 + (each - metrics::GLYPH) * 0.5;
            (left, middle - name * 0.5, t.chosen(t.on_surface).1)
        }
        None => (middle, middle, t.on_surface),
    };
    icon(glyph.at(metrics::GLYPH), metrics::GLYPH)
        .color(ink)
        .absolute(x, y)
        .a11y_hidden()
}
