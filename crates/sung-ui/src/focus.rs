//! The mark of keyboard focus.
//!
//! Material's inset ring has two strokes, an outer one in ink and an inner one in the surface's
//! colour, so that one of the two shows on anything (S `Ripple.kt`,
//! `InsetFocusRingThemeConfiguration`). Both appear for the keyboard only, unless the person wants
//! to see where the focus is however it came there ([`Theme::shows_focus`]).

use rune::{El, el};
use sung_theme::{Theme, metrics};

/// A ring just inside `control`, which stands on a plain surface and has no fill of its own.
/// The surface is already the inner colour, so one stroke is enough.
pub fn ring(t: &Theme, control: El) -> El {
    told(
        t.shows_focus,
        control.focus_ring(metrics::RING_OUTER, -metrics::RING_OUTER, t.on_surface),
    )
}

/// The ring for the keyboard alone, or, if `always`, for whatever brought the focus there.
pub(crate) fn told(always: bool, ringed: El) -> El {
    if always {
        ringed.focus_ring_always()
    } else {
        ringed
    }
}

/// The two strokes over a control that has a fill or a picture: an element to lay on top of it
/// as its last child. `key` is the control's key and `radius` its corner.
pub fn ring_on(t: &Theme, key: &str, radius: f32) -> El {
    let inner = metrics::RING_INNER;
    let over = || el().absolute(0.0, 0.0).w_full().h_full().radius(radius);
    let light = over().inert().a11y_hidden().focus_ring_for(
        key,
        inner,
        -(inner + metrics::HAIRLINE),
        t.surface,
    );
    let dark = over().focus_ring_for(key, metrics::RING_OUTER, -metrics::RING_OUTER, t.on_surface);
    told(t.shows_focus, light).child(told(t.shows_focus, dark))
}
