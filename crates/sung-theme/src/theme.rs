//! What a [`Theme`] can work out from its roles: the neutral pair, high contrast, state layers.

use rune::Color;

use crate::hct::Rgb;
use crate::scheme::{Scheme, Theme, colour, content_accent, usual_containers};
use crate::tint::Tint;
use crate::{contrast, state, wash};

impl Theme {
    /// Plain white, or plain dark. With `high_contrast` the quiet inks move to the loud ones and
    /// outlines are drawn at full strength.
    pub fn neutral(dark: bool, high_contrast: bool) -> Self {
        let theme = Self::new(&Scheme::neutral(dark), dark);
        if !high_contrast {
            return theme;
        }
        let ink = if dark { Color::WHITE } else { Color::BLACK };
        // The second ink keeps 7:1 on every surface (WCAG 1.4.6). Colours are mixed as light, and a
        // little light shows on black much sooner than a little dark on white.
        let paler = if dark { 0.12 } else { 0.03 };
        Self {
            on_surface: ink,
            on_surface_variant: theme.on_surface.mix(theme.surface, paler),
            outline: theme.on_surface_variant,
            outline_variant: theme.outline,
            high_contrast: true,
            accent: ink,
            on_accent: contrast::pole(ink),
            // What is chosen is a grey a shade off its surface otherwise, 1.2:1.
            secondary_container: ink,
            on_secondary_container: contrast::pole(ink),
            ..theme
        }
    }

    /// The square behind a toggle that is on, or the pill behind the place one is at, and what is
    /// drawn on it, for a control in `ink` on whatever this theme is for.
    ///
    /// A shade of the ink is enough beside another sign, and it lets glass through. With high
    /// contrast it is the ink itself, and on the page of a cover it has the cover's colour.
    pub fn chosen(&self, ink: Color) -> (Color, Color) {
        if self.high_contrast {
            (ink, contrast::pole(ink))
        } else {
            self.tint.unwrap_or((state::selected(ink), ink))
        }
    }

    /// Takes the accent from a colour the person chose: buttons, switches, what is chosen, play and
    /// the seek bar. The surfaces stay white or dark, so covers still stand on nothing.
    ///
    /// The accent keeps the strength of the colour, as Material's content scheme does, or a deep
    /// red would come out as brown. The fills behind words have the tones of its default scheme,
    /// so a very light or very dark choice is still a quiet fill.
    #[must_use]
    pub fn with_accent(self, source: Rgb) -> Self {
        let contrast = if self.high_contrast { 1.0 } else { 0.0 };
        let (accent, on_accent) = content_accent(source, self.dark, contrast);
        let (accent, on_accent) = (colour(accent), colour(on_accent));
        let [primary, secondary] = usual_containers(source, self.dark, contrast)
            .map(|(fill, ink)| (colour(fill), colour(ink)));
        let theme = Self {
            accent,
            on_accent,
            primary: accent,
            on_primary: on_accent,
            primary_container: primary.0,
            on_primary_container: primary.1,
            ..self
        };
        if self.high_contrast {
            // What is chosen is the loudest ink there, whatever the colour.
            return theme;
        }
        Self {
            secondary_container: secondary.0,
            on_secondary_container: secondary.1,
            ..theme
        }
    }

    /// Takes play's fill and the played part of a seek bar from a cover's colour.
    ///
    /// The cover decides nothing if its colour cannot be told from the pane behind it, or if a
    /// glyph on it cannot be read: then this returns the theme unchanged.
    #[must_use]
    pub fn with_cover(self, source: Rgb) -> Self {
        let (accent, on_accent) = content_accent(source, self.dark, 0.0);
        let (accent, on_accent) = (colour(accent), colour(on_accent));
        let glyph = contrast::ratio(accent, on_accent) >= contrast::TEXT;
        let shape = contrast::ratio(accent, wash::limit(self.dark)) >= contrast::LARGE
            && contrast::ratio(accent, self.surface) >= contrast::LARGE;
        if glyph && shape {
            Self {
                accent,
                on_accent,
                ..self
            }
        } else {
            self
        }
    }

    /// Makes the glass on the page of a cover from that cover's colour: a quiet container of its
    /// hue. Every control there goes along with play, whose colour has to be set before. The
    /// surfaces and the words stay as they are.
    ///
    /// With high contrast glass is black or white, whatever the colour.
    #[must_use]
    pub fn with_tint(self, source: Rgb) -> Self {
        if self.high_contrast {
            return self;
        }
        let tint = Tint::of(source, self.dark, false);
        Self {
            tint: Some((tint.ground, tint.ink)),
            primary: self.accent,
            on_primary: self.on_accent,
            ..self
        }
    }

    /// What glass is made of, and the ink on it.
    pub fn glass(&self) -> (Color, Color) {
        self.tint
            .unwrap_or((self.surface_container_highest, self.on_surface))
    }

    /// Whether glass has the colour of a cover.
    pub fn is_tinted(&self) -> bool {
        self.tint.is_some()
    }
}
