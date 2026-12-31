//! The end of content that scrolls under a bar: a soft one or a hard one.
//!
//! Soft is for glass that floats over a list and brings its own ground. Hard is for text that
//! stands beside the glass with nothing under it, for the pinned head of a table, and for a bar
//! with many controls. Use one of them in a list, never both, and none where nothing scrolls under
//! anything
//! (<https://developer.apple.com/design/human-interface-guidelines/scroll-views#Scroll-edge-effects>).
//!
//! This lays the page's own colour over the content: one quad, on a page of one colour. Over a
//! picture that fills the window nothing can be laid. There let the list itself pass away with
//! Rune's `El::scroll_fade`, which costs a layer of the size of the list, and a blur of the strip as
//! well if it is asked for one. Apple's captures of a phone show the words under a soft end paler
//! and as sharp as elsewhere, so the fade is what counts.

use std::f32::consts::PI;

use rune::{Color, El};

use crate::piece::length;

/// Pieces of straight line along the fade, of the 15 a gradient has room for. The last one is the
/// room beyond.
const STEPS: u8 = 14;

/// Opacity of the hard end. Quiet text in 0.75 of sRGB on a page of 0.1, or the other way round,
/// keeps 4.5 to 1 on it, whatever scrolls underneath, and something can still be seen to scroll.
/// Apple's has 0.89, a card of 28 levels on black has 3 left, and blurs what it lets through
/// (<https://developer.apple.com/tutorials/images/com.apple.SwiftUI/ScrollEdgeEffectStyle-2~dark@2x.png>).
const HARD: f32 = 0.94;

/// Which end of the scrolled area.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Edge {
    /// Content passes away upward.
    Top,
    /// Content passes away downward.
    Bottom,
}

/// The fade for one end of a scrolled area, full width and `height` points high.
///
/// Put it over the list and under the bar, pinned to that end. `surface` is the colour of the
/// page and `beyond` the last of the height, where nothing shows any more. It takes no input.
///
/// Apple's begins 40 points before the bar, is half way a third of the way into it and goes on to
/// the end of the window
/// (<https://developer.apple.com/tutorials/images/com.apple.SwiftUI/ScrollEdgeEffectStyle-1@2x.png>).
/// This does the same with 40 points, the bar and the room behind it as `height`, and nothing
/// `beyond`. Only the very end differs: there Apple's still shows a seventh. A shorter one is
/// steeper.
///
/// It is there also where the list is at its end. Give the content at least that `height` as room at
/// its end, so that the last of it comes to rest clear of the fade, and Rune's `El::scroll_margin`,
/// so that the keyboard brings nothing under the bar.
///
/// The bar lies beside the list in the tree, not in it, so a wheel over its buttons would move
/// nothing. `on_wheel` hands it on. Rune's `wheel_scrolls` and `wheel_passes_below` do that too, but
/// with them a finger that scrolls from a button presses it as well.
///
/// ```
/// use rune::{Color, El, Tx, WheelEvent, el};
/// use rusty_glass::{Edge, scroll_edge};
///
/// struct App;
///
/// /// A bar 56 points high, 16 points above the end of the window, over what scrolls as "list".
/// fn page(list: El, bar: El) -> El {
///     let fade = scroll_edge(Edge::Bottom, Color::WHITE, 40.0 + 56.0 + 16.0, 0.0);
///     let bar = bar.on_wheel(|_: &mut App, _: WheelEvent, tx: &mut Tx| {
///         tx.forward_wheel_to("list");
///         false
///     });
///     el().w_full()
///         .h_full()
///         .child(list)
///         .child(fade)
///         .child(bar.pin(Some(16.0), None, Some(16.0), Some(16.0)))
/// }
/// # let _ = page(el(), el());
/// ```
#[must_use = "an element is there only where the view lays it out"]
pub fn scroll_edge(edge: Edge, surface: Color, height: f32, beyond: f32) -> El {
    let height = length(height).max(1.0);
    let gone = (height - length(beyond)).max(0.0);
    let stops: Vec<(f32, Color)> = (0..=STEPS)
        .map(|step| {
            let t = f32::from(step) / f32::from(STEPS);
            // No visible start or end. As far as the bar goes it is Apple's curve within 4 percent.
            let hidden = t * t * (3.0 - 2.0 * t);
            (t * gone / height, share(surface, hidden))
        })
        .chain([(1.0, surface)])
        .collect();
    // An angle of pi runs from top to bottom.
    let angle = match edge {
        Edge::Top => 0.0,
        Edge::Bottom => PI,
    };
    strip(edge, height).linear_gradient(angle, &stops)
}

/// The hard end of a scrolled area, full width and `height` points high: the page's own colour,
/// nearly opaque and even from the end to a straight boundary.
///
/// Put it where [`scroll_edge`] would be, and let it end where the bar does. `surface` is the
/// colour of the page. The page's own ink can be read on it over any content. It takes no input.
///
/// ```
/// use rune::{Color, el};
/// use rusty_glass::{Edge, hard_scroll_edge};
///
/// let head = el().w_full().h_full().child(hard_scroll_edge(Edge::Top, Color::WHITE, 64.0));
/// # let _ = head;
/// ```
#[must_use = "an element is there only where the view lays it out"]
pub fn hard_scroll_edge(edge: Edge, surface: Color, height: f32) -> El {
    strip(edge, length(height).max(1.0)).fill(share(surface, HARD))
}

/// So much of `surface`. Windows of Rune mix encoded colours, as Apple's do, unless they are told
/// not to, so a share of it is what the eye sees.
fn share(surface: Color, part: f32) -> Color {
    Color {
        a: surface.a * part,
        ..surface
    }
}

/// An area at that end which takes no input.
fn strip(edge: Edge, height: f32) -> El {
    let (top, bottom) = match edge {
        Edge::Top => (Some(0.0), None),
        Edge::Bottom => (None, Some(0.0)),
    };
    rune::el()
        .pin(Some(0.0), top, Some(0.0), bottom)
        .h(height)
        .inert()
        .a11y_hidden()
}
