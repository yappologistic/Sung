//! A soft end for content that scrolls under a bar.
//!
//! Rune can fade the end of a scrolled list with a mask, which costs a layer the size of the
//! list, or blur it, which costs a pyramid. This lays a gradient of the page's own colour over
//! it: one quad. It works on a page of one colour, which is where bars with text need it.

use std::f32::consts::PI;

use rune::{Color, El};

/// Opacity under the bar. Glass for text keeps its contrast over anything, so this only calms the
/// picture a little. Much more and the glass has nothing left to show, and looks like plastic.
const UNDER: f32 = 0.30;
/// Points over which the content starts to fade, before the bar.
const LEAD: f32 = 24.0;
/// The last points under the bar, over which the content goes away altogether, so that nothing
/// shows cut in half between the bar and the end.
const LAST: f32 = 16.0;
/// How the fade at the top rises: slowly at first. Controls there are small pieces with the page
/// open between them, so a level stretch would be seen as a band across it.
const RISE: f32 = 1.8;
/// Stops along a fade. The curve is a smoothstep, which has no visible start or end, and 6
/// straight pieces of it cannot be told from it.
const STOPS: u8 = 6;

/// Which end of the scrolled area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    /// Content passes away upward.
    Top,
    /// Content passes away downward.
    Bottom,
}

/// The fade for one end of a scrolled area, full width and `height` points high.
///
/// Put it over the list and under the bar, pinned to that end. `surface` is the colour of the
/// page and `beyond` the room between the bar and the end, where nothing shows any more. Let it
/// start 24 points before the bar. At the bottom it is level under the bar, which takes the whole
/// width, and at the top it rises all the way. It takes no input.
pub fn scroll_edge(edge: Edge, surface: Color, height: f32, beyond: f32) -> El {
    let height = height.max(1.0);
    let gone = (height - beyond).clamp(0.0, height);
    let lead = LEAD.min(gone * 0.5);
    let last = LAST.min(gone * 0.5);
    let fade = |from: f32, to: f32, start: f32, length: f32| {
        (0..=STOPS).map(move |step| {
            let t = f32::from(step) / f32::from(STOPS);
            let eased = t * t * (3.0 - 2.0 * t);
            let color = Color {
                a: surface.a * (from + (to - from) * eased),
                ..surface
            };
            ((start + t * length) / height, color)
        })
    };
    let stops: Vec<(f32, Color)> = match edge {
        Edge::Bottom => fade(0.0, UNDER, 0.0, lead)
            .chain(fade(UNDER, 1.0, gone - last, last))
            .chain([(1.0, surface)])
            .collect(),
        Edge::Top => (0..=2 * STOPS)
            .map(|step| {
                let t = f32::from(step) / f32::from(2 * STOPS);
                let color = Color {
                    a: surface.a * t.powf(RISE),
                    ..surface
                };
                (t * gone / height, color)
            })
            .chain([(1.0, surface)])
            .collect(),
    };
    // An angle of pi runs from top to bottom.
    let (angle, area) = match edge {
        Edge::Top => (0.0, rune::el().pin(Some(0.0), Some(0.0), Some(0.0), None)),
        Edge::Bottom => (PI, rune::el().pin(Some(0.0), None, Some(0.0), Some(0.0))),
    };
    area.h(height)
        .linear_gradient(angle, &stops)
        .inert()
        .a11y_hidden()
}
