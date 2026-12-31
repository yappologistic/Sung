//! Glass in the colours of a scheme.

use rune::Color;

use super::Scheme;
use crate::colour;
use crate::material::{BODY_CONTRAST, Glass, LIGHTEST, SYMBOL_CONTRAST};

/// A role that something stands on, with the ink that belongs to it. Taken from a scheme with
/// [`Scheme::fill`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    /// Bars, menus and quiet buttons: `surface_container_highest` with `on_surface`.
    ///
    /// Material's opaque bars take `surface_container`. Dark glass of that tone looks like a hole
    /// in the page, because its thin tone has to make up for the light that the glass takes away
    /// from what is behind it. The highest container does so in every scheme.
    Surface,
    /// The one action that matters.
    Primary,
    /// The accent, quieter.
    PrimaryContainer,
    /// An accent that stands back.
    Secondary,
    /// Tonal buttons and what is chosen.
    SecondaryContainer,
    /// An accent of another hue.
    Tertiary,
    /// The same, quieter.
    TertiaryContainer,
    /// What cannot be undone.
    Error,
    /// The same, quieter.
    ErrorContainer,
    /// The opposite theme, for a message that passes.
    Inverse,
}

impl Role {
    /// All of them.
    pub const ALL: [Self; 10] = [
        Self::Surface,
        Self::Primary,
        Self::PrimaryContainer,
        Self::Secondary,
        Self::SecondaryContainer,
        Self::Tertiary,
        Self::TertiaryContainer,
        Self::Error,
        Self::ErrorContainer,
        Self::Inverse,
    ];
}

/// Contrast of a role's own pair against what glass promises over any backdrop. The inks of the
/// containers are chosen for a contrast of exactly 4.5, and glass that has to keep 4.5 with them
/// lets nothing through: it is a slab. The factor asks for 7 under text, which is what Material
/// goes to for the same inks at a higher contrast level, and the hue of the ink survives it.
const ROOM: f32 = 7.0 / BODY_CONTRAST;

/// The two colours of a [`Role`], as an opaque surface or as glass.
///
/// `color` and `ink` are what Material paints where there is no glass: on the page, in a dialog,
/// under a list. [`glass`](Self::glass) and [`glass_icon`](Self::glass_icon) are the same pair for
/// what floats above the page. Glass at strength 0, or with reduced transparency, has `color` as
/// its tone, so that the two agree when glass is solid.
///
/// ```
/// use rune::{Color, el};
/// use rusty_glass::material3::{Role, Seed};
///
/// let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(true);
/// let delete = scheme.fill(Role::Error);
/// // In a dialog, and on a bar that floats over pictures.
/// let solid = el().fill(delete.color).color(delete.ink);
/// let glass = delete.glass().prominent();
/// # let _ = (solid, glass);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fill {
    /// The surface.
    pub color: Color,
    /// Text and icons on it.
    pub ink: Color,
}

impl Fill {
    /// Glass that carries text. See [`Glass::regular`].
    ///
    /// Thin glass has more of the colours behind it than of its own. Where the colour has to say
    /// something, as red does, make it [`prominent`](Glass::prominent).
    pub fn glass(self) -> Glass {
        Glass::regular(self.color, self.ink_for(BODY_CONTRAST))
    }

    /// Clearer glass that carries a symbol. See [`Glass::icon`].
    pub fn glass_icon(self) -> Glass {
        Glass::icon(self.color, self.ink_for(SYMBOL_CONTRAST))
    }

    /// The ink, moved toward black or white until the pair has [`ROOM`] for a backdrop.
    fn ink_for(self, floor: f32) -> Color {
        let tone = colour::encode(self.color).map(|v| v.min(LIGHTEST));
        let ink = colour::encode(self.ink);
        let pole = colour::pole(tone);
        (0..100_u8)
            .map(|percent| colour::mix(ink, pole, f32::from(percent) / 100.0))
            .find(|ink| colour::contrast(tone, *ink) >= floor * ROOM)
            .map_or(colour::decode(pole), colour::decode)
    }
}

/// # Glass
///
/// Material's roles say which colour a surface has, and the glass takes it as its tone. The ink of
/// the role is kept where it can be read on the glass over any backdrop, and becomes black or white
/// where it cannot, which happens only below the usual contrast. So the contrast that
/// [`Glass`] promises holds for every seed, style and level.
///
/// ```
/// use rune::Color;
/// use rusty_glass::BODY_CONTRAST;
/// use rusty_glass::material3::{Role, Seed};
///
/// let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
/// let bar = scheme.glass();
/// assert!(bar.worst_contrast() >= BODY_CONTRAST);
/// // Tinted, as for a chosen filter. With `prominent` the colour is strong.
/// let tinted = scheme.fill(Role::TertiaryContainer).glass();
/// # let _ = tinted;
/// ```
impl Scheme {
    /// The colours of a role: for an opaque surface as they are, and as glass by its methods.
    pub fn fill(&self, role: Role) -> Fill {
        let (color, ink) = match role {
            Role::Surface => (self.surface_container_highest, self.on_surface),
            Role::Primary => (self.primary, self.on_primary),
            Role::PrimaryContainer => (self.primary_container, self.on_primary_container),
            Role::Secondary => (self.secondary, self.on_secondary),
            Role::SecondaryContainer => (self.secondary_container, self.on_secondary_container),
            Role::Tertiary => (self.tertiary, self.on_tertiary),
            Role::TertiaryContainer => (self.tertiary_container, self.on_tertiary_container),
            Role::Error => (self.error, self.on_error),
            Role::ErrorContainer => (self.error_container, self.on_error_container),
            Role::Inverse => (self.inverse_surface, self.inverse_on_surface),
        };
        Fill { color, ink }
    }

    /// Glass for bars, menus and buttons with text. A quieter ink on it comes from
    /// [`Env::ink_at`](crate::Env::ink_at): `on_surface_variant` is chosen for opaque surfaces and
    /// can be too weak here.
    pub fn glass(&self) -> Glass {
        self.fill(Role::Surface).glass()
    }

    /// Glass for quiet buttons with one symbol.
    pub fn glass_icon(&self) -> Glass {
        self.fill(Role::Surface).glass_icon()
    }

    /// Glass in the accent, for the one action that matters.
    pub fn glass_prominent(&self) -> Glass {
        self.fill(Role::Primary).glass().prominent()
    }

    /// The same for a button with one symbol.
    pub fn glass_icon_prominent(&self) -> Glass {
        self.fill(Role::Primary).glass_icon().prominent()
    }
}

#[cfg(test)]
mod tests {
    use rune::Color;

    use super::*;
    use crate::colour;
    use crate::env::{Air, Env};
    use crate::material::Look;
    use crate::material3::{Seed, Style};

    /// Schemes of seeds all over the cube, in both themes and at every level of contrast.
    fn schemes() -> impl Iterator<Item = (Scheme, String)> {
        let seeds = [0x00, 0x7f, 0xff].into_iter().flat_map(|r| {
            [0x10, 0x90, 0xf0]
                .into_iter()
                .flat_map(move |g| [0x05, 0xc0].map(|b| Color::srgb_u8(r, g, b)))
        });
        seeds.flat_map(|color| {
            Style::ALL.into_iter().flat_map(move |style| {
                [-1.0, 0.0, 0.5, 1.0].into_iter().flat_map(move |level| {
                    [false, true].map(|dark| {
                        let scheme = Seed::new(color).style(style).contrast(level).scheme(dark);
                        (
                            scheme,
                            format!("{} {style:?} {level} dark={dark}", color.hex()),
                        )
                    })
                })
            })
        })
    }

    fn at(glass: &Glass, strength: f32) -> Look {
        let env = Env {
            strength,
            ..Env::default()
        };
        Air::from(&env).look(glass)
    }

    #[test]
    fn everything_can_be_read_on_glass_from_any_scheme() {
        for (scheme, name) in schemes() {
            for role in Role::ALL {
                let fill = scheme.fill(role);
                for (glass, floor) in [
                    (fill.glass(), BODY_CONTRAST),
                    (fill.glass().prominent(), BODY_CONTRAST),
                    (fill.glass_icon(), SYMBOL_CONTRAST),
                    (fill.glass_icon().prominent(), SYMBOL_CONTRAST),
                ] {
                    for strength in [0.0, 0.1, 0.25, 0.4, 0.5, 0.75, 1.0] {
                        let look = at(&glass, strength);
                        let worst = look.worst(look.ink);
                        assert!(
                            worst >= floor - 2e-3,
                            "{name}, {role:?} at {strength}: {worst}"
                        );
                    }
                }
            }
        }
    }

    /// The other half of the promise. Contrast alone could be had from an opaque slab.
    #[test]
    fn glass_from_any_scheme_lets_its_backdrop_through() {
        for (scheme, name) in schemes() {
            for role in Role::ALL {
                let fill = scheme.fill(role);
                for glass in [fill.glass(), fill.glass_icon()] {
                    let look = at(&glass, 0.5);
                    let through = (1.0 - look.lift) * (1.0 - look.density);
                    assert!(through > 0.15, "{name}, {role:?}: {through}");
                }
            }
        }
    }

    /// Glass takes light away from what is behind it. Its tone has to make up for that, or a bar on
    /// a dark page looks like a hole in it.
    #[test]
    fn dark_glass_is_no_hole_in_its_page() {
        let shine = |scheme: &Scheme, glass: Glass, strength: f32| {
            let page = colour::encode(scheme.surface);
            let look = at(&glass, strength);
            let through = page.map(|v| v + (look.side() - v) * look.lift);
            (
                colour::luminance(page),
                colour::luminance(colour::mix(through, look.tone, look.density)),
            )
        };
        let mut holes = 0;
        for (scheme, name) in schemes().filter(|(scheme, _)| scheme.dark) {
            // Below the usual contrast some pages are as light as their containers, and the tone is
            // short of the page by a hair that cannot be seen.
            let hair = 0.0005;
            for strength in [0.0, 0.25, 0.5] {
                let (page, glass) = shine(&scheme, scheme.glass(), strength);
                assert!(
                    glass >= page - hair,
                    "{name} at {strength}: {glass} on {page}"
                );
            }
            // The container of Material's opaque bars does not do it.
            let usual = Glass::regular(scheme.surface_container, scheme.on_surface);
            let (page, glass) = shine(&scheme, usual, 0.5);
            holes += u16::from(glass < page - hair);
        }
        assert!(holes > 100, "{holes}");
    }
}
