//! The handle between two panes, by which one is made wider and the other narrower.

use rune::{Cursor, El, Orientation, col, el};
use sung_theme::{Theme, metrics, motion, shape};

use crate::focus::ring_on;

/// The handle (T `DragHandleTokens`), as high as the panes. Only the bar in its middle is seen, and
/// that is larger and darker while the handle is `held`. Chain `on_drag`, `on_step` and
/// `range_value` to it.
pub fn pane_handle(t: &Theme, key: &str, label: &str, held: bool) -> El {
    let (wide, high) = if held {
        metrics::PANE_HANDLE_HELD
    } else {
        metrics::PANE_HANDLE
    };
    let radius = if held {
        shape::full(wide.min(shape::MEDIUM))
    } else {
        shape::full(wide)
    };
    let ink = if held { t.on_surface } else { t.outline };
    let (ring_wide, ring_high) = metrics::PANE_HANDLE_HELD;
    let bar = el()
        .key(format!("{key} bar"))
        .size(wide, high)
        .radius(radius)
        .fill(ink)
        .frame_motion(motion::FAST_SPATIAL)
        .motion(motion::FAST_EFFECTS)
        .group_fill(t.on_surface)
        // It grows also when the panes follow the pointer without a movement of their own.
        .animated_changes();
    // The ring keeps its place while the bar changes.
    let ring = col()
        .size(ring_wide, ring_high)
        .center()
        .child(bar)
        .child(ring_on(t, key, shape::full(ring_wide)));
    col()
        .key(key)
        .w(metrics::PANE_HANDLE_TARGET)
        .h_full()
        .center()
        .role("separator")
        .orientation(Orientation::Vertical)
        .label(label)
        .focusable(true)
        .no_focus_ring()
        .hover_group()
        .cursor(Cursor::ResizeEw)
        .wheel_passes_below()
        .child(ring)
}
