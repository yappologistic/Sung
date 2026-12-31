//! How high a surface lies.

use rune::{Color, Shadow};

/// The six levels of elevation (<https://m3.material.io/styles/elevation/tokens>).
///
/// Material shows height by the tone of a surface first, which is what the containers of a
/// [`Scheme`](super::Scheme) are for, and by a shadow only where the page behind is busy. Glass
/// casts its own shadow and takes none of these.
///
/// ```
/// use rune::{Color, el};
/// use rusty_glass::material3::{Elevation, Seed, shape};
///
/// let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
/// let mut menu = el().fill(scheme.surface_container).radius(shape::LARGE);
/// for shadow in Elevation::Level2.shadows(scheme.shadow) {
///     menu = menu.box_shadow(shadow);
/// }
/// # let _ = menu;
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Elevation {
    /// 0: on the page.
    #[default]
    Level0,
    /// 1: elevated cards, sheets.
    Level1,
    /// 3: menus, bars over content that scrolls.
    Level2,
    /// 6: floating buttons, dialogs.
    Level3,
    /// 8: a floating button under the pointer.
    Level4,
    /// 12: not used at rest.
    Level5,
}

impl Elevation {
    /// The height in points (`ElevationTokens.kt` in `androidx.compose.material3`,
    /// <https://github.com/androidx/androidx/blob/androidx-main/compose/material3/material3/src/commonMain/kotlin/androidx/compose/material3/tokens/ElevationTokens.kt>).
    pub const fn height(self) -> f32 {
        match self {
            Self::Level0 => 0.0,
            Self::Level1 => 1.0,
            Self::Level2 => 3.0,
            Self::Level3 => 6.0,
            Self::Level4 => 8.0,
            Self::Level5 => 12.0,
        }
    }

    /// The shadow of a key light and that of the light around, for
    /// [`El::box_shadow`](rune::El::box_shadow). `color` is the scheme's
    /// [`shadow`](super::Scheme::shadow).
    ///
    /// Offsets, blurs, spreads and opacities are those of Material Web
    /// (<https://github.com/material-components/material-web/blob/main/elevation/internal/_elevation.scss>).
    pub fn shadows(self, color: Color) -> [Shadow; 2] {
        // Down, blur, spread.
        let (key, ambient) = match self {
            Self::Level0 => ([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
            Self::Level1 => ([1.0, 2.0, 0.0], [1.0, 3.0, 1.0]),
            Self::Level2 => ([1.0, 2.0, 0.0], [2.0, 6.0, 2.0]),
            Self::Level3 => ([1.0, 3.0, 0.0], [4.0, 8.0, 3.0]),
            Self::Level4 => ([2.0, 3.0, 0.0], [6.0, 10.0, 4.0]),
            Self::Level5 => ([4.0, 4.0, 0.0], [8.0, 12.0, 6.0]),
        };
        // Under a page of its own colour a surface at level 0 would still darken its edge.
        let seen = if self == Self::Level0 { 0.0 } else { 1.0 };
        [(key, 0.3), (ambient, 0.15)].map(|([y, blur, spread], opacity)| Shadow {
            y,
            blur,
            spread,
            color: color.alpha(opacity * seen),
            ..Shadow::default()
        })
    }
}
