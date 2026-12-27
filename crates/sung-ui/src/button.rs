//! Buttons with words, and buttons with a glyph alone.

use rune::{Color, El, col, el, icon, row, text};
use sung_assets::Glyph;
use sung_theme::{Theme, metrics, motion, shape, space, state, type_scale};

use crate::focus::{ring, ring_on};
use crate::weight::weighed;

/// A glyph in a 40 circle inside a 48 target (T `SmallIconButtonTokens`).
///
/// A button that is on gets a square in 14 % ink and a dot under the glyph. The square alone is
/// not 3:1 against what it stands on and the dot is.
#[derive(Debug)]
pub struct IconButton<'a> {
    t: &'a Theme,
    key: String,
    glyph: &'static Glyph,
    label: String,
    ink: Color,
    on: Option<bool>,
    enabled: bool,
    help: bool,
    turned: f32,
}

impl<'a> IconButton<'a> {
    /// A button that does something each time. `label` is its name and its tooltip.
    pub fn new(
        t: &'a Theme,
        key: impl Into<String>,
        glyph: &'static Glyph,
        label: impl Into<String>,
    ) -> Self {
        Self {
            t,
            key: key.into(),
            glyph,
            label: label.into(),
            ink: t.on_surface,
            on: None,
            enabled: true,
            help: true,
            turned: 0.0,
        }
    }

    /// Makes it a switch, showing whether it is on.
    #[must_use]
    pub fn on(mut self, on: bool) -> Self {
        self.on = Some(on);
        self
    }

    /// Whether it can be used now.
    #[must_use]
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Draws the glyph in another ink.
    #[must_use]
    pub fn ink(mut self, ink: Color) -> Self {
        self.ink = ink;
        self
    }

    /// Turns the glyph clockwise by an angle in radians.
    #[must_use]
    pub fn turned(mut self, angle: f32) -> Self {
        self.turned = angle;
        self
    }

    /// Leaves the tooltip out, for a button inside something that says the same.
    #[must_use]
    pub fn quiet(mut self) -> Self {
        self.help = false;
        self
    }

    /// The element. Chain `on_press` to it.
    pub fn build(self) -> El {
        let on = self.on.unwrap_or(false);
        let ink = if self.enabled {
            self.ink
        } else {
            state::disabled(self.ink)
        };
        let (rest, ink) = if on {
            let (fill, strong) = self.t.chosen(self.ink);
            (fill, if self.enabled { strong } else { ink })
        } else {
            (Color::TRANSPARENT, ink)
        };
        let (hover, press) = if on && self.t.high_contrast {
            (state::hovered(rest, ink), state::pressed(rest, ink))
        } else if on {
            (rest, state::press(ink))
        } else {
            (state::hover(ink), state::press(ink))
        };
        let radius = if on {
            shape::MEDIUM
        } else {
            shape::full(metrics::ICON_BUTTON)
        };
        let mut face = col()
            .size(metrics::ICON_BUTTON, metrics::ICON_BUTTON)
            .center()
            .radius(radius)
            .motion(motion::FAST_SPATIAL)
            .fill(rest)
            .children(self.enabled.then(|| held(shape::SMALL, press)))
            .child(
                icon(self.glyph.at(metrics::GLYPH), metrics::GLYPH)
                    .color(ink)
                    .rotate(self.turned),
            );
        if on {
            face = face.child(
                el().size(space::XS, space::XS)
                    .pin(
                        Some((metrics::ICON_BUTTON - space::XS) * 0.5),
                        None,
                        None,
                        Some(space::XXS),
                    )
                    .radius(space::XXS)
                    .fill(ink),
            );
        }
        if self.enabled {
            face = face
                .group_fill(hover)
                .group_press()
                .press_fill(Color::TRANSPARENT);
        }
        // The ring follows the face, not the target around it.
        let face = ring(self.t, face);
        let mut button = col()
            .key(self.key)
            .size(metrics::TARGET, metrics::TARGET)
            .center()
            .role("button")
            .label(&self.label)
            .focusable(true)
            .disabled(!self.enabled)
            .hover_group()
            .press_group()
            .child(face);
        if let Some(on) = self.on {
            button = button.checked(on);
        }
        if self.help {
            button = button.help(self.label);
        }
        button
    }
}

/// The shape a face takes while it is held, to lay under what stands on it: as large as the face,
/// with tighter corners (T `ButtonSmallTokens`, `ButtonMediumTokens` and `IconButtonSmallTokens`,
/// `PressedContainerShape`: small, medium and small).
///
/// It comes in over the resting shape as the press does. Compose moves the corner instead; here
/// that would build the view again for every press, and in 0.1 s the two look the same.
fn held(corner: f32, fill: Color) -> El {
    el().absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .radius(corner)
        .a11y_hidden()
        .fill(Color::TRANSPARENT)
        .group_press()
        .press_fill(fill)
}

/// What a button with words is filled with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// `primary`. The one thing a dialog is about.
    Filled,
    /// `primary_container`. Play on a page, and anything beside it.
    Tonal,
    /// Nothing. Actions that do not compete.
    Text,
}

/// A button with words (T `ButtonSmallTokens`: 40 high, or `ButtonMediumTokens`: 56).
#[derive(Debug)]
pub struct Button<'a> {
    t: &'a Theme,
    key: String,
    label: String,
    look: Look,
    glyph: Option<&'static Glyph>,
    large: bool,
    bare: bool,
    enabled: bool,
    ink: Option<Color>,
}

impl<'a> Button<'a> {
    /// A small button named by what it says.
    pub fn new(t: &'a Theme, key: impl Into<String>, label: impl Into<String>, look: Look) -> Self {
        Self {
            t,
            key: key.into(),
            label: label.into(),
            look,
            glyph: None,
            large: false,
            bare: false,
            enabled: true,
            ink: None,
        }
    }

    /// Puts a glyph before the words.
    #[must_use]
    pub fn glyph(mut self, glyph: &'static Glyph) -> Self {
        self.glyph = Some(glyph);
        self
    }

    /// Makes it 56 high.
    #[must_use]
    pub fn large(mut self, large: bool) -> Self {
        self.large = large;
        self
    }

    /// Leaves the words out and keeps the glyph in a circle. The words stay its name and become
    /// its tooltip.
    #[must_use]
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    /// Whether it can be used now.
    #[must_use]
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Draws the words in another ink, on a button without a fill.
    #[must_use]
    pub fn ink(mut self, ink: Color) -> Self {
        self.ink = Some(ink);
        self
    }

    /// The element. Chain `on_press` to it.
    pub fn build(self) -> El {
        let t = self.t;
        let (fill, ink) = match self.look {
            Look::Filled => (t.primary, t.on_primary),
            Look::Tonal => (t.primary_container, t.on_primary_container),
            Look::Text => (Color::TRANSPARENT, self.ink.unwrap_or(t.on_surface)),
        };
        let (fill, ink) = if self.enabled {
            (fill, ink)
        } else {
            (
                state::disabled_fill(t.on_surface),
                state::disabled(t.on_surface),
            )
        };
        let plain = self.look == Look::Text;
        let fill = if plain { Color::TRANSPARENT } else { fill };
        let (height, side, style) = if self.large {
            (metrics::BUTTON_LARGE, space::XL, type_scale::TITLE_MEDIUM)
        } else if plain {
            (metrics::BUTTON, space::M, type_scale::LABEL_LARGE)
        } else {
            (metrics::BUTTON, space::L, type_scale::LABEL_LARGE)
        };
        let (glyph, corner) = if self.large {
            (metrics::GLYPH, shape::MEDIUM)
        } else {
            (metrics::GLYPH_SMALL, shape::SMALL)
        };
        let hover = if plain {
            state::hover(ink)
        } else {
            state::hovered(fill, ink)
        };
        let press = if plain {
            state::press(ink)
        } else {
            state::pressed(fill, ink)
        };
        let mut face = row()
            .h(height)
            .gap(space::S)
            .center()
            .radius(shape::full(height))
            .motion(motion::FAST_SPATIAL)
            .fill(fill)
            .children(self.enabled.then(|| held(corner, press)))
            .children(self.glyph.map(|g| icon(g.at(glyph), glyph).color(ink)));
        face = if self.bare {
            face.w(height)
        } else {
            face.px(side)
                .child(text(&self.label).font(weighed(style)).color(ink))
        };
        if self.enabled {
            face = face
                .group_fill(hover)
                .group_press()
                // The shape of the press lies over a fill, and takes the place of a tint.
                .press_fill(if plain { Color::TRANSPARENT } else { press });
        }
        let button = row()
            .key(&self.key)
            .h(height.max(metrics::TARGET))
            .min_w(metrics::TARGET)
            .center()
            .role("button")
            .label(&self.label)
            .focusable(self.enabled)
            .disabled(!self.enabled)
            .no_focus_ring()
            .hover_group()
            .press_group()
            .child(face.child(ring_on(t, &self.key, shape::full(height))));
        if self.bare {
            button.help(self.label)
        } else {
            button
        }
    }
}
