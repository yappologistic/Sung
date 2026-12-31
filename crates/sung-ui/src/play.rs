//! The one solid shape among the controls: play.

use rune::{El, Live, Shape, canvas, col};
use rusty_glass::components::symbol;
use sung_assets::{Glyph, PAUSE, PLAY};
use sung_language::tr;
use sung_theme::{Theme, metrics, motion, shape, state};

use crate::focus::ring_on;
use crate::loading::loading_in;

/// Play and pause (T `MediumIconButtonTokens`: 56).
///
/// A circle when stopped, Material's nine-sided cookie while a song plays, a square with 12
/// corners under a finger. One outline moves between the three on the fast spatial spring and
/// can turn round at any point. The sign goes over into the other one.
#[derive(Debug)]
pub struct Play<'a> {
    t: &'a Theme,
    key: String,
    size: f32,
    playing: bool,
    waiting: bool,
    pressed: bool,
}

/// The solid shape by itself, `size` wide: how much of a cookie it is and how much of a square, as
/// in [`shape::play`]. When that changes it moves there, and it can turn round at any point.
pub fn outline(size: f32, goal: [f32; 2], ink: rune::Color) -> El {
    canvas(Shape::new())
        .absolute(0.0, 0.0)
        .size(size, size)
        .a11y_hidden()
        .shape_between_morph(
            [],
            goal,
            motion::FAST_SPATIAL,
            |from, to, at| {
                std::array::from_fn(|i| {
                    let (from, to) = (from.get(i), to.get(i));
                    let from = from.copied().unwrap_or_default();
                    from + (to.copied().unwrap_or_default() - from) * at
                })
            },
            move |_: Option<[[f32; 4]; 0]>, pose, canvas| {
                let [cookie, square] = *pose.unwrap_or(&goal);
                canvas.fill_path(&shape::play(size, cookie, square), ink)
            },
        )
}

impl<'a> Play<'a> {
    /// The button at the size it has in the player bar.
    pub fn new(t: &'a Theme, key: impl Into<String>) -> Self {
        Self {
            t,
            key: key.into(),
            size: metrics::PLAY,
            playing: false,
            waiting: false,
            pressed: false,
        }
    }

    /// Whether sound is coming out. Decides the shape, the glyph and the name.
    #[must_use]
    pub fn playing(mut self, playing: bool) -> Self {
        self.playing = playing;
        self
    }

    /// Whether a song is wanted and its sound has not arrived.
    #[must_use]
    pub fn waiting(mut self, waiting: bool) -> Self {
        self.waiting = waiting;
        self
    }

    /// Whether a pointer holds it down. The caller learns that from `on_pressing_change`.
    #[must_use]
    pub fn pressed(mut self, pressed: bool) -> Self {
        self.pressed = pressed;
        self
    }

    /// The element. Chain `on_press` and `on_pressing_change` to it.
    pub fn build(self) -> El {
        let t = self.t;
        let size = self.size;
        let goal = [
            f32::from(u8::from(self.playing)),
            f32::from(u8::from(self.pressed)),
        ];
        let glyph: &'static Glyph = if self.playing { &PAUSE } else { &PLAY };
        let inside = if self.waiting {
            loading_in(t.on_accent, metrics::GLYPH)
        } else {
            let ink = Live::new(t.on_accent);
            symbol(glyph.at(metrics::GLYPH), metrics::GLYPH, &ink).key("sign")
        };
        col()
            .key(self.key.clone())
            .size(size, size)
            .center()
            .role("button")
            .label(if self.playing { tr!("Pause") } else { tr!("Play") })
            .busy(self.waiting)
            .focusable(true)
            .no_focus_ring()
            .hover_group()
            .child(outline(size, goal, t.accent))
            // The same outline again in the state layer's ink, seen only under the pointer.
            .child(outline(size, goal, state::hover(t.on_accent)).group_opacity(0.0, 1.0))
            .child(inside)
            .child(ring_on(t, &self.key, shape::full(size)))
    }
}
