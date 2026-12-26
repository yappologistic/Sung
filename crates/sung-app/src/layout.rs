//! Where everything in the window goes.
//!
//! One function from the window's size and what is open to plain numbers. The views place what
//! they are told and tests walk every width.

use sung_model::Settings;
use sung_theme::WindowClass;
use sung_theme::metrics;

/// A part of the window from one side to the other.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Span {
    /// The left edge.
    pub x: f32,
    /// How wide.
    pub width: f32,
}

impl Span {
    /// The right edge.
    pub fn end(self) -> f32 {
        self.x + self.width
    }
}

/// What is open, as far as it takes room.
#[expect(
    clippy::struct_excessive_bools,
    reason = "five independent questions with a yes or a no"
)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Open {
    /// The page wants a list pane beside it.
    pub list: bool,
    /// The queue or the lyrics are open.
    pub side: bool,
    /// How wide their pane was made, or 0. See [`Settings::side_width`].
    pub side_width: u16,
    /// There is a song, so there is a player bar.
    pub player: bool,
    /// The compact navigation was folded by scrolling.
    pub folded: bool,
    /// The rail was opened or closed by hand.
    pub rail: Option<bool>,
    /// The now playing page covers the panes and the navigation, so the player bar, where that
    /// page has one, has the whole window to stand in.
    pub full: bool,
}

/// The window, laid out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    /// The window's size class.
    pub class: WindowClass,
    /// The window's width.
    pub width: f32,
    /// The window's height.
    pub height: f32,
    /// The width of the rail. 0 when the navigation floats.
    pub rail: f32,
    /// The space between the panes and the window's edges, above, below and to the right.
    pub gutter: f32,
    /// The list pane.
    pub list: Option<Span>,
    /// The main pane.
    pub main: Span,
    /// The queue or lyrics pane.
    pub side: Option<Span>,
    /// The least and the most that pane can be here.
    pub side_room: [f32; 2],
    /// The player bar.
    pub bar: Option<Span>,
    /// The floating navigation: a bar, or a circle when folded.
    pub nav: Option<Span>,
    /// Whether the navigation is folded beside the player.
    pub folded: bool,
    /// From the window's bottom edge to the player's.
    pub bar_bottom: f32,
}

impl Layout {
    /// Lays out a window.
    pub fn new(width: f32, height: f32, open: Open) -> Self {
        let class = WindowClass::of(width);
        let compact = class == WindowClass::Compact;
        let gutter = if compact { 0.0 } else { metrics::PANE_GAP };
        let panes = class.panes();
        let side = open.side && panes > 1;
        // The queue or the lyrics were asked for, so an open rail makes room for them, and the
        // list, which was not, makes room for both. How wide the pane was made does not count: it
        // takes from the main pane alone, or another one would go while it is dragged.
        let beside = if side {
            class.side_pane() + metrics::PANE_GAP
        } else {
            0.0
        };
        let fits = |taken: f32| width - taken - beside - gutter >= metrics::MAIN_LEAST;
        let rail = match (compact, open.rail) {
            (true, _) => 0.0,
            (_, Some(true)) if fits(metrics::RAIL_OPEN) => metrics::RAIL_OPEN,
            (_, None) if class == WindowClass::ExtraLarge => metrics::RAIL_OPEN,
            _ => metrics::RAIL,
        };
        let list = open.list
            && panes - usize::from(side) > 1
            && fits(rail + metrics::LIST_PANE + metrics::PANE_GAP);
        let mut main = Span {
            x: rail,
            width: width - rail - gutter,
        };
        let list = list.then(|| {
            let span = Span {
                x: main.x,
                width: metrics::LIST_PANE,
            };
            main.x += span.width + metrics::PANE_GAP;
            main.width -= span.width + metrics::PANE_GAP;
            span
        });
        let [least, most] = Settings::SIDE.map(f32::from);
        let room = main.width - metrics::PANE_GAP - metrics::MAIN_KEEPS;
        let side_room = [least, room.max(class.side_pane()).min(most)];
        let side = side.then(|| {
            let taken = side_wide(class, side_room, open.side_width);
            main.width -= taken + metrics::PANE_GAP;
            Span {
                x: main.end() + metrics::PANE_GAP,
                width: taken,
            }
        });
        let folded = compact
            && !open.full
            && open.player
            && (open.folded || height < metrics::NAV_FOLD_HEIGHT);
        let edge = metrics::PLAYER_EDGE;
        let nav = (compact && !open.full).then_some(Span {
            x: edge,
            width: if folded {
                metrics::NAV_BAR
            } else {
                width - 2.0 * edge
            },
        });
        let bar = open.player.then(|| {
            if folded {
                let x = edge + metrics::NAV_BAR + metrics::NAV_EDGE;
                return Span {
                    x,
                    width: width - x - edge,
                };
            }
            let margin = if compact || main.width >= NARROW {
                edge
            } else {
                metrics::NAV_EDGE
            };
            let (from, room) = if open.full {
                (0.0, width)
            } else {
                (main.x, main.width)
            };
            let taken = (room - 2.0 * margin).min(metrics::PLAYER_MAX);
            Span {
                x: from + ((room - taken) * 0.5).round(),
                width: taken,
            }
        });
        let bar_bottom = match (compact, folded) {
            (false, _) => gutter + edge,
            (true, _) if open.full => edge,
            (true, true) => metrics::NAV_EDGE,
            (true, false) => 2.0 * metrics::NAV_EDGE + metrics::NAV_BAR,
        };
        Self {
            class,
            width,
            height,
            rail,
            gutter,
            list,
            main,
            side,
            side_room,
            bar,
            nav,
            folded,
            bar_bottom,
        }
    }

    /// The room to leave under a page for what floats there. It does not change when scrolling
    /// folds the navigation, because the page's end would then move while it is scrolled to,
    /// and unfold it again.
    pub fn clear(&self) -> f32 {
        if self.folded && self.height >= metrics::NAV_FOLD_HEIGHT {
            2.0 * metrics::NAV_EDGE + metrics::NAV_BAR + metrics::PLAYER
        } else {
            self.floating()
        }
    }

    /// How wide the queue or lyrics pane is here for a width of the settings.
    pub(crate) fn wide(&self, set: u16) -> f32 {
        side_wide(self.class, self.side_room, set)
    }

    /// Whether the window is compact.
    pub fn compact(&self) -> bool {
        self.class == WindowClass::Compact
    }

    /// From the window's bottom edge to the top of the topmost floating control: 0 without any.
    pub(crate) fn floating(&self) -> f32 {
        match (self.bar, self.nav) {
            (Some(_), _) => self.bar_bottom + metrics::PLAYER,
            (None, Some(_)) => metrics::NAV_EDGE + metrics::NAV_BAR,
            (None, None) => 0.0,
        }
    }
}

/// See [`Layout::wide`].
fn side_wide(class: WindowClass, [least, most]: [f32; 2], set: u16) -> f32 {
    match set {
        0 => class.side_pane(),
        set => f32::from(set).clamp(least, most),
    }
}

/// A pane under this keeps less room beside the bar.
const NARROW: f32 = 600.0;
