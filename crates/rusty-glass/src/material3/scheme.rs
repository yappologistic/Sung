//! The colour roles of a scheme, and the seed they grow from.

use rune::{Color, Cx};

use super::hct::{eight_bits, paint};
use super::spec::{Ask, Colours};

/// How a scheme uses its seed. Material calls it a variant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Style {
    /// Calm: the hue of the seed at a low chroma. Material's default.
    #[default]
    TonalSpot,
    /// Close to grey.
    Neutral,
    /// Strong colour everywhere, also in the surfaces.
    Vibrant,
    /// The accents stand on other hues than the seed.
    Expressive,
    /// Greys alone, with black or white as the accent. Only errors have a colour.
    Monochrome,
    /// The seed itself is the container of the primary accent: for colour taken from a picture.
    Content,
}

impl Style {
    /// All of them, for a setting.
    pub const ALL: [Self; 6] = [
        Self::TonalSpot,
        Self::Neutral,
        Self::Vibrant,
        Self::Expressive,
        Self::Monochrome,
        Self::Content,
    ];
}

/// What a [`Scheme`] is made from: a colour, a [`Style`] and a level of contrast.
///
/// It is small and can be compared. A scheme takes up to a millisecond or so. A small app can make
/// it in the view, which does not run while glass moves. One whose view runs all the time keeps the
/// scheme in its state, and makes it again when the seed changes or light turns to dark.
///
/// ```
/// use rune::Color;
/// use rusty_glass::material3::{Seed, Style};
///
/// let seed = Seed::new(Color::srgb(0x0067_50a4)).style(Style::Expressive);
/// let (light, dark) = (seed.scheme(false), seed.scheme(true));
/// assert!(light.surface.g > dark.surface.g);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seed {
    color: Color,
    style: Style,
    contrast: f32,
}

impl Seed {
    /// A seed of this colour, for the default style and the usual contrast. Opacity is not looked
    /// at, and the colour is rounded to eight bits a channel.
    pub const fn new(color: Color) -> Self {
        Self {
            color,
            style: Style::TonalSpot,
            contrast: 0.0,
        }
    }

    /// The same colour used in another way.
    #[must_use]
    pub const fn style(self, style: Style) -> Self {
        Self { style, ..self }
    }

    /// Contrast from -1 to 1: 0 is as Material designed it, 0.5 is its medium contrast and 1 its
    /// high contrast (<https://m3.material.io/styles/color/system/how-the-system-works>).
    #[must_use]
    pub const fn contrast(self, level: f32) -> Self {
        Self {
            contrast: level,
            ..self
        }
    }

    /// High contrast where the person asked the system for more, and as it was where nobody did.
    ///
    /// ```
    /// use rune::{Color, Cx};
    /// use rusty_glass::material3::{Scheme, Seed};
    ///
    /// fn scheme<S: 'static>(cx: &Cx<S>) -> Scheme {
    ///     Seed::new(Color::srgb(0x0067_50a4))
    ///         .system_contrast(cx)
    ///         .scheme(cx.system_dark())
    /// }
    /// ```
    #[must_use]
    pub fn system_contrast<S: 'static>(self, cx: &Cx<S>) -> Self {
        if cx.system_increased_contrast() {
            self.contrast(1.0)
        } else {
            self
        }
    }

    /// The scheme for a light or a dark interface.
    pub fn scheme(&self, dark: bool) -> Scheme {
        let level = if self.contrast.is_finite() {
            f64::from(self.contrast.clamp(-1.0, 1.0))
        } else {
            0.0
        };
        let colours = Ask {
            seed: eight_bits(self.color),
            style: self.style,
            dark,
            level,
        }
        .colours();
        Scheme::of(&colours, dark)
    }
}

macro_rules! roles {
    ($($(#[$doc:meta])* $name:ident: $from:expr,)+) => {
        /// The colours of an interface by what they are for: Material 3's roles
        /// (<https://m3.material.io/styles/color/roles>).
        ///
        /// `on_x` is for text and icons on `x`. Plain data, cheap to copy. The older roles
        /// `background` and `surface_variant` are missing because the specification of 2025 gives
        /// them the colours of `surface` and `surface_container_highest`.
        ///
        /// How a scheme becomes glass is said at [`glass`](Self::glass).
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct Scheme {
            /// Whether light ink stands on dark surfaces.
            pub dark: bool,
            $($(#[$doc])* pub $name: Color,)+
        }

        impl Scheme {
            fn of(colours: &Colours, dark: bool) -> Self {
                Self { dark, $($name: paint($from(colours)),)+ }
            }

            /// Every role with its name, in the order of the fields.
            pub fn roles(&self) -> impl Iterator<Item = (&'static str, Color)> + use<> {
                [$((stringify!($name), self.$name),)+].into_iter()
            }
        }
    };
}

/// One of the five containers, from the lowest.
fn container<const N: usize>(c: &Colours) -> super::hct::Rgb {
    let [lowest, low, middle, high, highest] = c.containers;
    match N {
        0 => lowest,
        1 => low,
        2 => middle,
        3 => high,
        _ => highest,
    }
}

roles! {
    /// The page.
    surface: |c: &Colours| c.surface,
    /// The dimmest surface in either theme.
    surface_dim: |c: &Colours| c.dim,
    /// The brightest surface in either theme.
    surface_bright: |c: &Colours| c.bright,
    /// The container that stands out least.
    surface_container_lowest: container::<0>,
    /// A container that stands out little.
    surface_container_low: container::<1>,
    /// The usual container: navigation, bars and menus.
    surface_container: container::<2>,
    /// A container that stands out more: dialogs, search fields.
    surface_container_high: container::<3>,
    /// The container that stands out most: text fields, cards that are filled.
    surface_container_highest: container::<4>,
    /// Text and icons on any surface.
    on_surface: |c: &Colours| c.on_surface,
    /// Quieter text and icons on any surface. On glass take
    /// [`Glass::ink_at`](crate::Glass::ink_at) in its place.
    on_surface_variant: |c: &Colours| c.on_surface_variant,
    /// A line that has to be seen, as around a text field.
    outline: |c: &Colours| c.outline,
    /// A line that only decorates, as between rows.
    outline_variant: |c: &Colours| c.outline_variant,
    /// A surface of the opposite theme, for a message that passes.
    inverse_surface: |c: &Colours| c.inverse_surface,
    /// Text on `inverse_surface`.
    inverse_on_surface: |c: &Colours| c.inverse_on_surface,
    /// The accent on `inverse_surface`, as for the action of a message.
    inverse_primary: |c: &Colours| c.inverse_primary,
    /// The accent, for the one action that matters and for what is on.
    primary: |c: &Colours| c.primary.role,
    /// Text and icons on `primary`.
    on_primary: |c: &Colours| c.primary.on,
    /// A quieter fill of the accent.
    primary_container: |c: &Colours| c.primary.container,
    /// Text and icons on `primary_container`.
    on_primary_container: |c: &Colours| c.primary.on_container,
    /// An accent that stands back behind `primary`.
    secondary: |c: &Colours| c.secondary.role,
    /// Text and icons on `secondary`.
    on_secondary: |c: &Colours| c.secondary.on,
    /// The fill of tonal buttons and of what is chosen.
    secondary_container: |c: &Colours| c.secondary.container,
    /// Text and icons on `secondary_container`.
    on_secondary_container: |c: &Colours| c.secondary.on_container,
    /// An accent of another hue.
    tertiary: |c: &Colours| c.tertiary.role,
    /// Text and icons on `tertiary`.
    on_tertiary: |c: &Colours| c.tertiary.on,
    /// A quieter fill of `tertiary`.
    tertiary_container: |c: &Colours| c.tertiary.container,
    /// Text and icons on `tertiary_container`.
    on_tertiary_container: |c: &Colours| c.tertiary.on_container,
    /// What went wrong, and what cannot be undone.
    error: |c: &Colours| c.error.role,
    /// Text and icons on `error`.
    on_error: |c: &Colours| c.error.on,
    /// A quieter fill for errors.
    error_container: |c: &Colours| c.error.container,
    /// Text and icons on `error_container`.
    on_error_container: |c: &Colours| c.error.on_container,
    /// A fill of the accent with the same tone in the light and the dark theme.
    primary_fixed: |c: &Colours| c.primary.fixed,
    /// The same, a little stronger.
    primary_fixed_dim: |c: &Colours| c.primary.fixed_dim,
    /// Text and icons on the two fixed fills.
    on_primary_fixed: |c: &Colours| c.primary.on_fixed,
    /// Quieter text and icons on the two fixed fills.
    on_primary_fixed_variant: |c: &Colours| c.primary.on_fixed_variant,
    /// A fill of `secondary` with the same tone in both themes.
    secondary_fixed: |c: &Colours| c.secondary.fixed,
    /// The same, a little stronger.
    secondary_fixed_dim: |c: &Colours| c.secondary.fixed_dim,
    /// Text and icons on the two fixed fills.
    on_secondary_fixed: |c: &Colours| c.secondary.on_fixed,
    /// Quieter text and icons on the two fixed fills.
    on_secondary_fixed_variant: |c: &Colours| c.secondary.on_fixed_variant,
    /// A fill of `tertiary` with the same tone in both themes.
    tertiary_fixed: |c: &Colours| c.tertiary.fixed,
    /// The same, a little stronger.
    tertiary_fixed_dim: |c: &Colours| c.tertiary.fixed_dim,
    /// Text and icons on the two fixed fills.
    on_tertiary_fixed: |c: &Colours| c.tertiary.on_fixed,
    /// Quieter text and icons on the two fixed fills.
    on_tertiary_fixed_variant: |c: &Colours| c.tertiary.on_fixed_variant,
    /// What dims the page behind a dialog, at [`state::SCRIM`](super::state::SCRIM).
    scrim: |_: &Colours| [0; 3],
    /// The colour of shadows, for [`Elevation::shadows`](super::Elevation::shadows).
    shadow: |_: &Colours| [0; 3],
}
