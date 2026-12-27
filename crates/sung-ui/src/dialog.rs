//! Dialogs, and the shade behind what must be answered first.

use rune::{El, ScrollFade, ScrollSpec, Transition, col, el, row, text};
use sung_theme::{Theme, metrics, motion, shape, space, type_scale};

use crate::weight::weighed;

/// The shade over the window behind what must be answered first (M `/styles/elevation`: scrim at
/// 32 %). It fades by itself: write it beside what stands on it, not around it.
pub fn shade(t: &Theme) -> El {
    el().key("shade")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .fill(t.scrim.alpha(0.32))
        .transition(motion::fade())
}

/// The part of a dialog that scrolls. The title and the buttons stay (M
/// `/components/dialogs/guidelines`, "Scrolling"), and where it ends between two fields nothing
/// would tell that there are more. The space there is 16 and a little over, so the lower fade is
/// long enough to reach what stands above it. What the keyboard goes to stops clear of that.
pub fn scrolls(part: El) -> El {
    const END: f32 = space::HUGE;
    part.scroll(ScrollSpec::default())
        .scroll_fade(ScrollFade::strength(space::XL).with_end(ScrollFade::strength(END)))
        .scroll_margin(END)
}

/// The whole window, to stand something on, with the shade over what is behind it. If the shade
/// held what stands on it, that would fade with it, and for a tenth of a second the words of the
/// page would show through the words above them.
///
/// It has a key because of what it is written beside: the menu it was opened from is drawn for a
/// moment longer and then no more. Rune knows what has no key by its place among the others, so
/// the dialog would be another one from then on, and be seen twice while the first one fades.
fn over_shade(t: &Theme) -> El {
    col()
        .key("over the window")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .transition(Transition::asymmetric(
            Transition::identity(),
            motion::fade(),
        ))
        .child(shade(t))
}

/// A dialog in the middle of the window (T `DialogTokens`): a title, what it is about, and its
/// buttons at the end. It has no way to be dismissed yet: chain `modal`.
pub fn dialog(t: &Theme, key: &str, title: &str, body: El, buttons: Vec<El>) -> El {
    let written = col()
        .w_full()
        .shrink()
        .min_h(0.0)
        .gap(space::L)
        .transition(motion::through())
        .child(
            text(title)
                .font(weighed(type_scale::HEADLINE_SMALL))
                .color(t.on_surface)
                .wrap()
                .role("heading")
                .level(2),
        )
        .child(body)
        .child(row().justify_end().gap(space::S).children(buttons));
    let panel = col()
        .key(key)
        .w_full()
        .max_w(metrics::DIALOG)
        .padding(space::XL)
        .radius(shape::EXTRA_LARGE)
        .fill(t.surface_container_high)
        .child(written);
    over_shade(t)
        .padding(space::L)
        .center()
        // What `modal` is chained to is the dialog for a screen reader, and has its name.
        .role("dialog")
        .label(title)
        .child(motion::grow(panel))
}
