//! The parts of a settings page: groups of rows, switches and choices.

use rune::{Color, El, col, el, icon, row, text};
use sung_assets::CHECK;
use sung_theme::{Theme, metrics, motion, shape, space, state, type_scale};

use crate::focus::ring;
use crate::weight::weighed;
use crate::words::{heading, paragraph};

/// A segmented list (T `ListTokens`, expressive): items 2 apart, 16 at the outer corners and 4
/// between them.
pub fn segments(t: &Theme, items: Vec<El>) -> El {
    let last = items.len().saturating_sub(1);
    let list = items.into_iter().enumerate().map(|(i, item)| {
        let top = if i == 0 {
            shape::LARGE
        } else {
            shape::EXTRA_SMALL
        };
        let bottom = if i == last {
            shape::LARGE
        } else {
            shape::EXTRA_SMALL
        };
        item.corners([top, top, bottom, bottom])
            .fill(t.surface_container)
    });
    col().w_full().gap(space::XXS).children(list)
}

/// The same under a heading.
pub fn group(t: &Theme, title: &str, items: Vec<El>) -> El {
    col()
        .w_full()
        .max_w(metrics::SETTINGS_MAX)
        .gap(space::S)
        .child(heading(title, type_scale::TITLE_MEDIUM, 2, t).ml(space::L))
        .child(segments(t, items))
}

/// One setting: what it is, a sentence if the name is not enough, and its control.
pub fn setting(t: &Theme, title: &str, detail: Option<&str>, control: Option<El>) -> El {
    row()
        .w_full()
        .min_h(metrics::SETTING)
        .px(space::L)
        .py(space::S)
        .gap(space::L)
        .center_y()
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(paragraph(title, type_scale::BODY_LARGE, t.on_surface))
                .children(
                    detail.map(|words| {
                        paragraph(words, type_scale::BODY_MEDIUM, t.on_surface_variant)
                    }),
                ),
        )
        .children(control)
}

/// One setting whose control is too wide to stand beside its name, so it stands under it.
pub fn setting_over(t: &Theme, title: &str, detail: Option<&str>, control: El) -> El {
    col()
        .w_full()
        .px(space::L)
        .py(space::M)
        .gap(space::XS)
        .child(paragraph(title, type_scale::BODY_LARGE, t.on_surface))
        .children(
            detail.map(|words| paragraph(words, type_scale::BODY_MEDIUM, t.on_surface_variant)),
        )
        .child(control)
}

/// A setting that is on or off. The whole row is the switch (T `SwitchTokens`), so the target
/// is as wide as the words. Chain `on_press` to it.
pub fn switch(t: &Theme, key: &str, title: &str, detail: Option<&str>, on: bool) -> El {
    let base = setting(t, title, detail, Some(track(t, on)))
        .key(key)
        .role("switch")
        .label(title)
        .checked(on)
        .focusable(true)
        .hover_fill(state::hovered(t.surface_container, t.on_surface))
        .press_fill(state::pressed(t.surface_container, t.on_surface));
    let base = match detail {
        Some(words) => base.description(words),
        None => base,
    };
    ring(t, base)
}

/// What a switch looks like.
fn track(t: &Theme, on: bool) -> El {
    let (wide, high) = metrics::SWITCH;
    let [small, large, _] = metrics::SWITCH_HANDLE;
    let handle = if on { large } else { small };
    let inset = (high - handle) * 0.5;
    let left = if on { wide - high + inset } else { inset };
    let knob = el()
        .absolute(left, inset)
        .size(handle, handle)
        .radius(shape::full(handle))
        .motion(motion::FAST_SPATIAL)
        .fill(if on { t.on_primary } else { t.outline });
    el().size(wide, high)
        .radius(shape::full(high))
        .motion(motion::FAST_EFFECTS)
        .fill(if on {
            t.primary
        } else {
            t.surface_container_highest
        })
        .border(2.0, if on { t.primary } else { t.outline })
        .child(knob)
}

/// The same while something else decides, which `why` says. It shows what holds and cannot be
/// pressed. Its words stay as dark as they were: they are there to be read.
pub fn switch_decided(t: &Theme, key: &str, title: &str, why: &str, on: bool) -> El {
    setting(
        t,
        title,
        Some(why),
        Some(track(t, on).opacity(state::DISABLED)),
    )
    .key(key)
    .role("switch")
    .label(title)
    .description(why)
    .checked(on)
    .disabled(true)
}

/// The box of a line that can be marked beside others (T `CheckboxTokens`). It is only its look:
/// the line has the role, the press and the state.
pub fn checkbox(t: &Theme, on: bool) -> El {
    let (fill, edge) = if on {
        (t.primary, t.primary)
    } else {
        (Color::TRANSPARENT, t.on_surface_variant)
    };
    el().size(metrics::CHECKBOX, metrics::CHECKBOX)
        .center()
        .radius(shape::CHECKBOX)
        .motion(motion::FAST_EFFECTS)
        .fill(fill)
        .border(2.0, edge)
        .a11y_hidden()
        .children(
            on.then(|| icon(CHECK.at(metrics::CHECKBOX), metrics::CHECKBOX).color(t.on_primary)),
        )
}

/// A few choices side by side of which one holds (M `/components/button-groups`, connected).
/// `press` attaches the handler of choice `i`.
pub fn segmented(
    t: &Theme,
    key: &str,
    label: &str,
    choices: &[&str],
    chosen: usize,
    press: impl Fn(El, usize) -> El,
) -> El {
    let last = choices.len().saturating_sub(1);
    let mut group = row()
        .key(key)
        .w_full()
        .h(metrics::TARGET)
        .center_y()
        .gap(space::XXS)
        .role("radiogroup")
        .label(label)
        .focus_group();
    for (i, words) in choices.iter().enumerate() {
        let on = i == chosen;
        let round = shape::full(metrics::BUTTON);
        // The chosen one is round all over; the others are square where they touch.
        let left = if on || i == 0 {
            round
        } else {
            shape::EXTRA_SMALL
        };
        let right = if on || i == last {
            round
        } else {
            shape::EXTRA_SMALL
        };
        let (fill, ink) = if on {
            (t.primary, t.on_primary)
        } else {
            (t.surface_container_highest, t.on_surface)
        };
        let choice = row()
            .key(format!("{key}/{i}"))
            .grow(1.0)
            .min_w(0.0)
            .h(metrics::TARGET)
            .center_y()
            .role("radio")
            .label(*words)
            .checked(on)
            .focusable(true)
            .focus_selected(on)
            .no_focus_ring()
            .hover_group()
            .press_group()
            .child(ring(
                t,
                row()
                    .grow(1.0)
                    .h(metrics::BUTTON)
                    .px(space::S)
                    .center()
                    .corners([left, right, right, left])
                    .motion(motion::FAST_SPATIAL)
                    .fill(fill)
                    .group_fill(state::hovered(fill, ink))
                    .group_press()
                    .press_fill(state::pressed(fill, ink))
                    .child(
                        text(*words)
                            .font(weighed(type_scale::LABEL_LARGE))
                            .color(ink)
                            .truncate(),
                    )
                    .child(crate::focus::ring_on(t, &format!("{key}/{i}"), round)),
            ));
        group = group.child(press(choice, i));
    }
    group
}
