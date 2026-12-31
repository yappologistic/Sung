//! What a layout does with the width of its window.

/// The class of a window by its width. An app asks for it in the view and lays itself out by it,
/// and not by the width.
///
/// Classes, panes and margins are those of
/// <https://m3.material.io/foundations/layout/breakpoints/overview> and the pages beside it. They
/// have an order, so `class >= WindowClass::Expanded` can be asked.
///
/// ```
/// use rusty_glass::material3::WindowClass;
///
/// let class = WindowClass::of(1000.0);
/// assert_eq!(class, WindowClass::Expanded);
/// // A list of 360 points, and what is open in the rest.
/// assert_eq!((class.panes(), class.pane()), (2, 360.0));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WindowClass {
    /// Under 600 points. A navigation bar at the bottom.
    Compact,
    /// From 600. A navigation rail at the side from here on.
    Medium,
    /// From 840.
    Expanded,
    /// From 1200.
    Large,
    /// From 1600.
    ExtraLarge,
}

impl WindowClass {
    /// Points between two panes (`PaneScaffoldDirective.kt` in
    /// `androidx.compose.material3.adaptive`,
    /// <https://github.com/androidx/androidx/blob/androidx-main/compose/material3/adaptive/adaptive-layout/src/commonMain/kotlin/androidx/compose/material3/adaptive/layout/PaneScaffoldDirective.kt>).
    pub const SPACER: f32 = 24.0;

    /// The class of a window `width` points wide.
    pub const fn of(width: f32) -> Self {
        if width >= 1600.0 {
            Self::ExtraLarge
        } else if width >= 1200.0 {
            Self::Large
        } else if width >= 840.0 {
            Self::Expanded
        } else if width >= 600.0 {
            Self::Medium
        } else {
            Self::Compact
        }
    }

    /// Points between the content and the edge of the window: 16 on a compact one and 24 above it.
    pub const fn margin(self) -> f32 {
        match self {
            Self::Compact => 16.0,
            _ => 24.0,
        }
    }

    /// The most panes that Material advises to show beside each other.
    pub const fn panes(self) -> usize {
        match self {
            Self::Compact | Self::Medium => 1,
            Self::Expanded | Self::Large => 2,
            Self::ExtraLarge => 3,
        }
    }

    /// How wide the pane is that keeps its width beside one that takes the rest, such as a list
    /// beside what is open from it: 360 points, and 412 from [`Large`](Self::Large) on
    /// (<https://m3.material.io/foundations/layout/breakpoints/large-extra-large>).
    pub const fn pane(self) -> f32 {
        match self {
            Self::Compact | Self::Medium | Self::Expanded => 360.0,
            Self::Large | Self::ExtraLarge => 412.0,
        }
    }
}
