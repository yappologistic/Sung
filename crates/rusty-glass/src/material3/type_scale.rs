//! The type scale: fifteen styles, and the emphasized set, which is the same one weight up.
//!
//! Sizes, line heights, tracking and weights are those of `TypeScaleTokens.kt` in
//! `androidx.compose.material3`
//! (<https://github.com/androidx/androidx/blob/androidx-main/compose/material3/material3/src/commonMain/kotlin/androidx/compose/material3/tokens/TypeScaleTokens.kt>),
//! described at <https://m3.material.io/styles/typography/type-scale-tokens>. One sp is one point.
//! They name no family: an app sets one with [`TextStyle::family`].
//!
//! ```
//! use rune::text;
//! use rusty_glass::material3::type_scale;
//!
//! let title = text("Library").font(type_scale::TITLE_LARGE_EMPHASIZED);
//! # let _ = title;
//! ```

use rune::TextStyle;

const REGULAR: f32 = 400.0;
const MEDIUM: f32 = 500.0;
const BOLD: f32 = 700.0;

const fn style(size: f32, line_height: f32, tracking: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight)
        .lh(line_height)
        .tracking(tracking)
}

macro_rules! scale {
    ($($doc:literal $name:ident $emphasized:ident $size:literal / $line:literal, $tracking:literal, $weight:ident > $strong:ident;)+) => {
        $(
            #[doc = $doc]
            pub const $name: TextStyle = style($size, $line, $tracking, $weight);
            #[doc = concat!("[`", stringify!($name), "`], emphasized.")]
            pub const $emphasized: TextStyle = style($size, $line, $tracking, $strong);
        )+

        /// Every style, each followed by its emphasized one. An app can hand them to Rune before
        /// they are needed: the first word in a style takes some milliseconds.
        pub const ALL: [TextStyle; 30] = [$($name, $emphasized,)+];
    };
}

scale! {
    "57 on 64. The largest: short words or a number on a wide window."
    DISPLAY_LARGE DISPLAY_LARGE_EMPHASIZED 57.0 / 64.0, -0.25, REGULAR > MEDIUM;
    "45 on 52."
    DISPLAY_MEDIUM DISPLAY_MEDIUM_EMPHASIZED 45.0 / 52.0, 0.0, REGULAR > MEDIUM;
    "36 on 44."
    DISPLAY_SMALL DISPLAY_SMALL_EMPHASIZED 36.0 / 44.0, 0.0, REGULAR > MEDIUM;
    "32 on 40. The heading of a page."
    HEADLINE_LARGE HEADLINE_LARGE_EMPHASIZED 32.0 / 40.0, 0.0, REGULAR > MEDIUM;
    "28 on 36."
    HEADLINE_MEDIUM HEADLINE_MEDIUM_EMPHASIZED 28.0 / 36.0, 0.0, REGULAR > MEDIUM;
    "24 on 32. The heading of a dialog."
    HEADLINE_SMALL HEADLINE_SMALL_EMPHASIZED 24.0 / 32.0, 0.0, REGULAR > MEDIUM;
    "22 on 28. The title in an app bar."
    TITLE_LARGE TITLE_LARGE_EMPHASIZED 22.0 / 28.0, 0.0, REGULAR > MEDIUM;
    "16 on 24. The title of a card."
    TITLE_MEDIUM TITLE_MEDIUM_EMPHASIZED 16.0 / 24.0, 0.15, MEDIUM > BOLD;
    "14 on 20. Tabs."
    TITLE_SMALL TITLE_SMALL_EMPHASIZED 14.0 / 20.0, 0.1, MEDIUM > BOLD;
    "16 on 24. The first line of a row, and what is typed into a field."
    BODY_LARGE BODY_LARGE_EMPHASIZED 16.0 / 24.0, 0.5, REGULAR > MEDIUM;
    "14 on 20. Running text and the second line of a row."
    BODY_MEDIUM BODY_MEDIUM_EMPHASIZED 14.0 / 20.0, 0.25, REGULAR > MEDIUM;
    "12 on 16. Captions."
    BODY_SMALL BODY_SMALL_EMPHASIZED 12.0 / 16.0, 0.4, REGULAR > MEDIUM;
    "14 on 20. Buttons and chips."
    LABEL_LARGE LABEL_LARGE_EMPHASIZED 14.0 / 20.0, 0.1, MEDIUM > BOLD;
    "12 on 16. The names under the icons of a navigation bar."
    LABEL_MEDIUM LABEL_MEDIUM_EMPHASIZED 12.0 / 16.0, 0.5, MEDIUM > BOLD;
    "11 on 16. The number in a badge."
    LABEL_SMALL LABEL_SMALL_EMPHASIZED 11.0 / 16.0, 0.5, MEDIUM > BOLD;
}
