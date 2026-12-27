//! The type scale (M `/styles/typography/type-scale-tokens`, T `TypeScaleTokens`).
//!
//! Sizes, line heights and tracking are Material's. Tracking is given there in points and is
//! the same number here. The emphasised set raises the weight and changes nothing else.

use rune::TextStyle;

const REGULAR: f32 = 400.0;
const MEDIUM: f32 = 500.0;
const BOLD: f32 = 700.0;

const fn style(size: f32, line_height: f32, tracking: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight)
        .lh(line_height)
        .tracking(tracking)
}

/// 45 on 52: an artist's name over a photo.
pub const DISPLAY_MEDIUM: TextStyle = style(45.0, 52.0, 0.0, MEDIUM);
/// 36 on 44: a page's title beside its cover.
pub const DISPLAY_SMALL: TextStyle = style(36.0, 44.0, 0.0, MEDIUM);
/// 28 on 36: the same on a compact window, and lyrics.
pub const HEADLINE_MEDIUM: TextStyle = style(28.0, 36.0, 0.0, MEDIUM);
/// 24 on 32: a page's title beside a small cover, a dialog's title.
pub const HEADLINE_SMALL: TextStyle = style(24.0, 32.0, 0.0, MEDIUM);
/// The lines of a song on the now playing page. The one being sung is told by its ink.
pub const LYRIC: TextStyle = style(28.0, 36.0, 0.0, BOLD);
/// The same in the side pane, as large as `titleLarge`.
pub const LYRIC_SMALL: TextStyle = style(22.0, 28.0, 0.0, BOLD);
/// 22 on 28: headers and section headings.
pub const TITLE_LARGE: TextStyle = style(22.0, 28.0, 0.0, MEDIUM);
/// 16 on 24: a tile's title, a search field.
pub const TITLE_MEDIUM: TextStyle = style(16.0, 24.0, 0.15, MEDIUM);
/// 14 on 20: tabs.
pub const TITLE_SMALL: TextStyle = style(14.0, 20.0, 0.1, MEDIUM);
/// 16 on 24: a row's first line.
pub const BODY_LARGE: TextStyle = style(16.0, 24.0, 0.5, REGULAR);
/// The same line in the row that is playing.
pub const BODY_LARGE_STRONG: TextStyle = style(16.0, 24.0, 0.5, BOLD);
/// 14 on 20: a row's second line and running text.
pub const BODY_MEDIUM: TextStyle = style(14.0, 20.0, 0.25, REGULAR);
/// The same line in the row that is playing.
pub const BODY_MEDIUM_NOW: TextStyle = style(14.0, 20.0, 0.25, BOLD);
/// 12 on 16: the player's artist.
pub const BODY_SMALL: TextStyle = style(12.0, 16.0, 0.4, REGULAR);
/// 14 on 20: buttons, chips, an expanded rail.
pub const LABEL_LARGE: TextStyle = style(14.0, 20.0, 0.1, MEDIUM);
/// 12 on 16: the collapsed rail, tooltips.
pub const LABEL_MEDIUM: TextStyle = style(12.0, 16.0, 0.5, MEDIUM);
/// The same on the destination being shown.
pub const LABEL_MEDIUM_STRONG: TextStyle = style(12.0, 16.0, 0.5, BOLD);

/// `style` with figures of one width, for times and counts that change in place.
pub const fn tabular(style: TextStyle) -> TextStyle {
    TextStyle {
        features: "'tnum' 1",
        ..style
    }
}

/// `style` a step bolder, for who asked for bold text: regular as semibold, medium as bold. What was
/// bold to stand out still does.
pub const fn bolder(style: TextStyle) -> TextStyle {
    let weight = if style.weight < MEDIUM {
        600.0
    } else if style.weight < BOLD {
        BOLD
    } else {
        800.0
    };
    TextStyle { weight, ..style }
}

/// Every style there is, and those set with figures of one width. The first word in a style has
/// its font's widths worked out, which takes one to five milliseconds, so the window does that
/// for all of them while nothing moves.
pub const ALL: [TextStyle; 21] = [
    DISPLAY_MEDIUM,
    DISPLAY_SMALL,
    HEADLINE_MEDIUM,
    HEADLINE_SMALL,
    LYRIC,
    LYRIC_SMALL,
    TITLE_LARGE,
    TITLE_MEDIUM,
    TITLE_SMALL,
    BODY_LARGE,
    BODY_LARGE_STRONG,
    BODY_MEDIUM,
    BODY_MEDIUM_NOW,
    BODY_SMALL,
    LABEL_LARGE,
    LABEL_MEDIUM,
    LABEL_MEDIUM_STRONG,
    tabular(HEADLINE_MEDIUM),
    tabular(BODY_MEDIUM),
    tabular(LABEL_LARGE),
    tabular(LABEL_MEDIUM),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bold_text_is_bolder_and_what_stands_out_still_does() {
        for style in ALL {
            assert!(bolder(style).weight > style.weight);
            assert_eq!(bolder(style).size.to_bits(), style.size.to_bits());
        }
        assert!(bolder(BODY_LARGE_STRONG).weight > bolder(BODY_LARGE).weight + 100.0);
        assert!(bolder(LABEL_MEDIUM_STRONG).weight > bolder(LABEL_MEDIUM).weight);
    }
}
