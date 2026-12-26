//! Scrolling pages.

use rune::{El, ScrollSpec, col};
use sung_theme::space;

/// A page that scrolls. `bottom` is the room to leave under the last thing on it, so the end
/// can be brought clear of the controls that float there.
pub fn scroll(key: &str, bottom: f32, content: El) -> El {
    col()
        .key(key)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        // A row brought into sight by the keyboard stops 8 clear of the edge or the controls.
        .scroll_margin(bottom + space::S)
        .child(content.pb(bottom))
}
