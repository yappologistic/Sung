//! Lines of text.

use rune::{Align, Color, El, TextStyle, col, el, icon, text};
use sung_assets::Glyph;
use sung_theme::{Theme, metrics, shape, space, type_scale};

use crate::weight::weighed;

/// One line, cut with an ellipsis where it runs out of room.
///
/// It begins where the interface begins, whatever is written in it, so that a name is found beside
/// its cover and over what belongs to it (Apple, Right to left: "Use a consistent alignment for all
/// text items in a list"). Words that run to the left still do so within it.
pub fn line(words: impl AsRef<str>, style: TextStyle, ink: Color) -> El {
    let words = words.as_ref();
    let line = text(words)
        .font(weighed(style))
        .color(ink)
        .truncate()
        .max_w_full();
    if runs_left(words) {
        // Where such a line ends is on the left.
        line.align(Align::End)
    } else {
        line
    }
}

/// Whether words run from right to left. Their first letter decides (Unicode, UAX 9, P2 and P3).
/// These are the blocks of the scripts that do, from Hebrew on, and of their joined forms.
pub fn runs_left(words: &str) -> bool {
    let first = words.chars().find(|letter| letter.is_alphabetic());
    first.is_some_and(|letter| {
        matches!(
            letter,
            '\u{590}'..='\u{8ff}'
                | '\u{fb1d}'..='\u{fdff}'
                | '\u{fe70}'..='\u{feff}'
                | '\u{10800}'..='\u{10fff}'
                | '\u{1e800}'..='\u{1efff}'
        )
    })
}

/// Text that wraps.
pub fn paragraph(words: impl AsRef<str>, style: TextStyle, ink: Color) -> El {
    text(words.as_ref()).font(weighed(style)).color(ink).wrap()
}

/// A heading of a page or a section, announced as one.
pub fn heading(words: impl AsRef<str>, style: TextStyle, level: u32, t: &Theme) -> El {
    line(words, style, t.on_surface)
        .role("heading")
        .level(level)
}

/// What a page says when it has nothing to show: a sentence, perhaps the reason, perhaps one
/// button. Centred in whatever holds it.
pub fn message(t: &Theme, title: &str, detail: Option<&str>, action: Option<El>) -> El {
    col()
        .w_full()
        .padding(space::XL)
        .gap(space::S)
        .center()
        .child(paragraph(title, type_scale::TITLE_MEDIUM, t.on_surface).align(Align::Center))
        .children(detail.map(|words| {
            paragraph(words, type_scale::BODY_MEDIUM, t.on_surface_variant).align(Align::Center)
        }))
        .children(action.map(|button| button.mt(space::S)))
}

/// What a whole page says when there is nothing on it yet: the sign of what will be there, a
/// sentence, how it comes to be there, and perhaps the way.
pub fn blank(
    t: &Theme,
    glyph: &'static Glyph,
    title: &str,
    detail: Option<&str>,
    action: Option<El>,
) -> El {
    let size = metrics::BLANK;
    let sign = el()
        .size(size, size)
        .center()
        .radius(shape::full(size))
        .fill(t.surface_container_high)
        .a11y_hidden()
        .child(
            icon(glyph.at(metrics::GLYPH_LARGE), metrics::GLYPH_LARGE).color(t.on_surface_variant),
        );
    col()
        .w_full()
        .py(space::HUGE)
        .center()
        .child(sign)
        .child(message(t, title, detail, action).pt(space::L).pb(0.0))
}
