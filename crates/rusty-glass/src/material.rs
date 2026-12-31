//! What a piece of glass is made of: a tone, an ink, and how much of the backdrop comes through.
//!
//! *Regular* and *clear* follow Apple's description of Liquid Glass. Regular adjusts the luminosity
//! of what is behind it, and carries text. Clear is more transparent, does not adapt, and belongs
//! over photographs and video with one bold bright symbol on it
//! (<https://developer.apple.com/design/human-interface-guidelines/materials>).
//!
//! *Icon* stands between them. It has the colours of regular glass and carries a symbol, which
//! needs less contrast than text. So it keeps more of the backdrop's range of brightness, and is
//! denser only in a soft pool toward the middle, under the symbol, as a lens is thicker there.
//!
//! # Four stages
//!
//! Every glass has four looks, at the strengths 0, 0.25, 0.5 and 1: solid, frosted, liquid, and
//! liquid as far as the contrast allows. The numbers between them go evenly from one to the next.
//! *Frosted* is a dense tone over a blurred picture. *Liquid* leaves the picture sharp, with a thin
//! tone over it.
//!
//! # What stands on it can always be read
//!
//! For regular and icon glass the backdrop passes three steps, all on encoded sRGB values: its colour is
//! strengthened, its brightness is moved to the side of the tone, and the tone is laid over it.
//! No colour ends up nearer to the ink than plain black or plain white does, so one of those is
//! the worst backdrop, and [`Glass::worst_contrast`] is that number. For frosted glass
//! [`Glass::regular`] raises the density until the worst case reaches [`BODY_CONTRAST`], and
//! [`Glass::icon`] until it reaches [`SYMBOL_CONTRAST`] outside the pool. For liquid glass the
//! brightness is moved farther instead: more tone would be a veil.
//!
//! Liquid glass moves bright and dark content by different shares. What is far from the ink stays
//! nearly as it is, and what is close to it is squeezed together. That also makes detail behind a
//! line of text quieter without blurring it.

use rune::Color;

use crate::colour::{self, Encoded};
use crate::env::{FROSTED, TUNED};

/// Least contrast of ink on regular glass over any backdrop: WCAG 2.2 success criterion 1.4.3 for
/// body text (<https://www.w3.org/TR/WCAG22/#contrast-minimum>).
pub const BODY_CONTRAST: f32 = 4.5;

/// Least contrast of a symbol on icon glass and on clear glass over any backdrop: WCAG 2.2 success criterion
/// 1.4.11 for graphics (<https://www.w3.org/TR/WCAG22/#non-text-contrast>).
pub const SYMBOL_CONTRAST: f32 = 3.0;

/// Density of frosted regular glass. About half of the backdrop is enough to see that something
/// moves behind the glass and which colour it has.
const REGULAR: f32 = 0.54;
/// Density of icon glass outside the pool.
const ICON: f32 = 0.26;
/// Density that the pool under the symbol adds in its middle.
const POOL: f32 = 0.12;
/// Density of prominent glass, which has to read as one solid colour among quiet pieces.
const PROMINENT: f32 = 0.82;
/// The same for icon glass, where the colour alone sets it apart.
const PROMINENT_ICON: f32 = 0.46;
/// How far the backdrop's brightness is moved toward the side of the tone before the tone is laid
/// on. Without it, light glass over a dark picture is grey.
const LIFT: f32 = 0.5;
/// The same for icon glass, light and dark. Smoke reads as dark glass over anything. Light glass
/// over a dark picture needs more, or it is grey.
const ICON_LIFT: [f32; 2] = [0.36, 0.28];
/// Strengthening of the backdrop's colour. It makes up for what lift and tone take away.
const CHROMA: f32 = 2.8;
/// Icon glass takes less away.
const ICON_CHROMA: f32 = 1.9;
/// Share of the blurred picture in the flat middle, against the sharp one.
const ICON_SOFT: f32 = 0.25;
const CLEAR_SOFT: f32 = 0.2;
/// Clear glass is a thin smoke.
const CLEAR: f32 = 0.18;
/// Share of its brightness that white loses behind clear glass, before the smoke. Dark content
/// loses nothing. Apple asks for a dimming layer of 35% black under clear glass where the content
/// is bright
/// (<https://developer.apple.com/design/human-interface-guidelines/materials>). Here the glass
/// does it, pixel by pixel, so a white page cannot swallow a white symbol.
const DIM: f32 = 0.36;
/// Density of solid glass, for people who asked for less transparency.
const SOLID: f32 = 0.95;
/// Density of prominent glass at full strength, regular and icon.
const FULL_PROMINENT: [f32; 2] = [0.55, 0.40];
/// What sets a stage of the material apart from the frosted one. The rest is the same.
#[derive(Clone, Copy)]
struct Clearer {
    /// On the light side and the dark one. How far the backdrop is moved from the ink follows from
    /// it: as far as the contrast needs.
    density: [f32; 2],
    chroma: [f32; 2],
    pool: f32,
}

impl Clearer {
    /// Liquid glass: regular, icon, clear. A thin tone, or the picture would lie behind a veil.
    /// It is there so that a theme's colour is not lost, and so that dark glass is no hole in a
    /// dark page. What takes less of the colour away needs less strengthening.
    const LIQUID: [Self; 3] = [
        Self::new([0.14, 0.30], [2.0, 2.4], 0.0),
        Self::new([0.08, 0.18], [2.0, 2.4], 0.06),
        Self::new([0.09, 0.09], [1.3, 1.3], 0.0),
    ];
    /// The same at full strength.
    const FULL: [Self; 3] = [
        Self::new([0.08, 0.18], [2.0, 2.6], 0.0),
        Self::new([0.04, 0.10], [2.0, 2.6], 0.04),
        Self::new([0.05, 0.05], [1.35, 1.35], 0.0),
    ];

    const fn new(density: [f32; 2], chroma: [f32; 2], pool: f32) -> Self {
        Self {
            density,
            chroma,
            pool,
        }
    }

    fn of(stages: [Self; 3], variant: Variant) -> Self {
        let [regular, icon, clear] = stages;
        match variant {
            Variant::Regular => regular,
            Variant::Icon => icon,
            Variant::Clear => clear,
        }
    }

    /// The frosted look made clearer. The picture is sharp: what is written on it is kept readable
    /// by contrast, and frost would hide the lens.
    fn apply(self, frosted: Look) -> Look {
        let pick = |[light, dark]: [f32; 2]| if frosted.side() > 0.5 { light } else { dark };
        let mut look = Look {
            density: pick(self.density).min(frosted.density),
            chroma: pick(self.chroma),
            pool: self.pool,
            soft: 0.0,
            ..frosted
        };
        look.hold();
        look
    }
}

/// No tone is lighter than this, so that light on the rim still shows against the fill.
const LIGHTEST: f32 = 0.955;

/// How the backdrop is treated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    /// Tinted. Carries text at any size, over anything.
    Regular,
    /// Thinner. Carries symbols, over anything.
    Icon,
    /// Nearly transparent. For a bold symbol over media.
    Clear,
}

/// A material. Cheap to copy, compared by value.
///
/// ```
/// use rune::Color;
/// use rusty_glass::{BODY_CONTRAST, Glass};
///
/// let quiet = Glass::regular(Color::WHITE, Color::BLACK);
/// assert!(quiet.worst_contrast() >= BODY_CONTRAST);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glass {
    variant: Variant,
    /// At strength 0.25.
    frosted: Look,
    /// At strength 0.5, as it was designed.
    pub(crate) look: Look,
    /// At full strength.
    full: Look,
}

/// The numbers the shader paints with. A change of colour passes through looks that no [`Glass`]
/// describes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Look {
    pub tone: Encoded,
    pub ink: Encoded,
    pub density: f32,
    pub lift: f32,
    pub chroma: f32,
    /// 1 for clear glass, 0 for the others.
    pub clear: f32,
    /// Share of the blurred picture in the flat middle.
    pub soft: f32,
    /// Density added in the middle of the piece.
    pub pool: f32,
    /// Least contrast of the ink over any backdrop.
    pub floor: f32,
}

impl Look {
    /// 1 where text stands on the glass and 0 where only a symbol does. In between while one
    /// becomes the other.
    pub(crate) fn words(&self) -> f32 {
        ((self.floor - SYMBOL_CONTRAST) / (BODY_CONTRAST - SYMBOL_CONTRAST)).clamp(0.0, 1.0)
    }

    /// Contrast of `ink` on this look over the backdrop that suits it least.
    pub(crate) fn worst(&self, ink: Encoded) -> f32 {
        let [dark, light] = self.extremes();
        colour::contrast(dark, ink).min(colour::contrast(light, ink))
    }

    /// The look over black and over white.
    pub(crate) fn extremes(&self) -> [Encoded; 2] {
        [0.0, 1.0].map(|backdrop: f32| {
            // The shader's `smoothstep(0.3, 1.0, grey)` is 0 at black and 1 at white.
            let dimmed = backdrop * (1.0 - DIM * self.clear);
            let lifted = dimmed + (self.side() - dimmed) * self.lift;
            self.tone
                .map(|tone| lifted + (tone - lifted) * self.density)
        })
    }

    /// The highest luminance that may lie under the ink. Light under a press stops there, one
    /// percent early, which is what the dither on the pixels can add.
    pub(crate) fn limit(&self) -> f32 {
        if self.side() > 0.5 {
            1.0
        } else {
            (colour::luminance(self.ink) + 0.05) / (1.01 * self.floor) - 0.05
        }
    }

    /// The brightness the backdrop is moved toward: away from the ink.
    pub(crate) fn side(&self) -> f32 {
        if colour::luminance(self.ink) > colour::EVEN {
            0.0
        } else {
            1.0
        }
    }

    /// Raises the density until the ink can be read over anything.
    pub(crate) fn thicken(&mut self) {
        // One percent steps: too fine to see, and bounded.
        for _ in 0..100 {
            if self.density >= 1.0 || self.worst(self.ink) >= self.floor {
                return;
            }
            self.density = (self.density + 0.01).min(1.0);
        }
    }

    /// Moves the backdrop's brightness exactly as far from the ink as that needs. For looks that
    /// follow a slider: a step of one percent would show there as a step. It changes the lift and
    /// not the density, because the lift always helps. With a tone that is itself close to the
    /// limit more density helps so little that it would leap from almost none to almost all.
    fn hold(&mut self) {
        if self.worst(self.ink) >= self.floor {
            return;
        }
        let (mut low, mut high) = (self.lift, 1.0);
        for _ in 0..20 {
            self.lift = f32::midpoint(low, high);
            if self.worst(self.ink) >= self.floor {
                high = self.lift;
            } else {
                low = self.lift;
            }
        }
        self.lift = high;
    }

    /// The numbers part of the way to another look with the same tone and ink. What goes evenly
    /// from one to the other is the share of the backdrop and the share of the tone in the
    /// result, so that the result does as well.
    fn toward(&self, to: &Self, t: f32) -> Self {
        if t <= 0.0 {
            return *self;
        }
        if t >= 1.0 {
            return *to;
        }
        let part = |from: f32, to: f32| from + (to - from) * t;
        let through = |look: &Self| (1.0 - look.lift) * (1.0 - look.density);
        let density = part(self.density, to.density);
        let mut look = Self {
            tone: self.tone,
            ink: self.ink,
            density,
            lift: 1.0 - part(through(self), through(to)) / (1.0 - density).max(1e-3),
            chroma: part(self.chroma, to.chroma),
            clear: part(self.clear, to.clear),
            soft: part(self.soft, to.soft),
            pool: part(self.pool, to.pool),
            floor: self.floor,
        };
        look.lift = look.lift.clamp(0.0, 1.0);
        look.hold();
        look
    }

    /// The look of the same glass for people who asked for less transparency.
    fn solid(&self) -> Self {
        Self {
            density: self.density.max(SOLID),
            clear: 0.0,
            soft: 1.0,
            pool: 0.0,
            ..*self
        }
    }

    /// See [`Glass::fill`].
    pub(crate) fn fill(&self, share: f32) -> Encoded {
        let mut share = share.clamp(0.0, 1.0);
        loop {
            let fill = colour::mix(self.tone, self.ink, share);
            if share <= 0.0 || colour::contrast(fill, self.ink) >= self.floor {
                return fill;
            }
            share = (share - 0.01).max(0.0);
        }
    }

    /// See [`Glass::ink_at`]. `fill` is what else than bare glass can lie under the ink.
    pub(crate) fn ink_at(&self, strength: f32, fill: Option<Encoded>) -> Color {
        let mut strength = strength.clamp(0.0, 1.0);
        loop {
            let ink = colour::mix(self.tone, self.ink, strength);
            let filled = fill.is_none_or(|fill| colour::contrast(fill, ink) >= self.floor);
            if strength >= 1.0 || (filled && self.worst(ink) >= self.floor) {
                return colour::decode(ink);
            }
            strength = (strength + 0.01).min(1.0);
        }
    }

    /// Moves the ink toward black or white until it can be read over anything. For the middle of a
    /// colour change, where a mixed ink on a mixed tone can be too weak even on solid glass.
    pub(crate) fn strengthen(&mut self) {
        let (ink, pole) = (self.ink, colour::pole(self.tone));
        for percent in 1..=100_u8 {
            if self.worst(self.ink) >= self.floor {
                return;
            }
            self.ink = colour::mix(ink, pole, f32::from(percent) / 100.0);
        }
    }

    /// The opaque colour this look has over a middle grey. It stands in for the glass where no
    /// shader runs, so that the change from one to the other is not a jump.
    pub(crate) fn flat(&self) -> Encoded {
        let [dark, light] = self.extremes();
        colour::mix(dark, light, 0.5)
    }
}

impl Glass {
    /// Glass of `tone` that carries `ink`. Both are read as opaque.
    ///
    /// The density is raised as far as the pair needs. If the pair cannot reach
    /// [`BODY_CONTRAST`] even when opaque, `ink` is replaced by black or white.
    pub fn regular(tone: Color, ink: Color) -> Self {
        Self::fitted(Variant::Regular, tone, ink)
    }

    /// Much clearer glass of `tone` that carries a symbol in `ink`, for buttons whose content is
    /// one icon in the middle. [`regular`](Self::regular) with less density.
    ///
    /// The symbol keeps [`SYMBOL_CONTRAST`] over any backdrop. That is too little for text, which
    /// belongs on regular glass, and for a symbol of thin lines or below about 18 points.
    pub fn icon(tone: Color, ink: Color) -> Self {
        Self::fitted(Variant::Icon, tone, ink)
    }

    fn fitted(variant: Variant, tone: Color, ink: Color) -> Self {
        let mut look = Look {
            tone: colour::encode(tone).map(|v| v.min(LIGHTEST)),
            ink: colour::encode(ink),
            density: REGULAR,
            lift: LIFT,
            chroma: CHROMA,
            clear: 0.0,
            soft: 1.0,
            pool: 0.0,
            floor: BODY_CONTRAST,
        };
        // A pair that is too weak for text when opaque is a mistake in the theme, whatever is
        // meant to stand on it.
        if colour::contrast(look.tone, look.ink) < BODY_CONTRAST {
            look.ink = colour::pole(look.tone);
        }
        if variant == Variant::Icon {
            let [light, dark] = ICON_LIFT;
            look = Look {
                density: ICON,
                lift: if look.side() > 0.5 { light } else { dark },
                chroma: ICON_CHROMA,
                soft: ICON_SOFT,
                pool: POOL,
                floor: SYMBOL_CONTRAST,
                ..look
            };
        }
        look.thicken();
        Self::between(variant, look)
    }

    /// The glass that has this look when it is frosted.
    fn between(variant: Variant, frosted: Look) -> Self {
        Self {
            variant,
            frosted,
            look: Clearer::of(Clearer::LIQUID, variant).apply(frosted),
            full: Clearer::of(Clearer::FULL, variant).apply(frosted),
        }
    }

    /// The look at a strength from 0 to 1.
    pub(crate) fn at(&self, strength: f32) -> Look {
        if strength <= FROSTED {
            self.frosted
                .solid()
                .toward(&self.frosted, strength / FROSTED)
        } else if strength <= TUNED {
            self.frosted
                .toward(&self.look, (strength - FROSTED) / (TUNED - FROSTED))
        } else {
            self.look
                .toward(&self.full, (strength - TUNED) / (1.0 - TUNED))
        }
    }

    /// Solid, and as far from the ink as a colour can be: for increased contrast.
    pub(crate) fn outlined(&self) -> Look {
        let look = self.look.solid();
        Look {
            ink: colour::pole(look.tone),
            tone: if colour::luminance(look.tone) > colour::EVEN {
                [1.0; 3]
            } else {
                [0.0; 3]
            },
            density: 1.0,
            ..look
        }
    }

    /// Thin smoke with white ink, for one bold symbol over a picture. It dims bright content under
    /// it, so the symbol keeps [`SYMBOL_CONTRAST`]. That is too little for text.
    pub fn clear() -> Self {
        let look = Look {
            tone: [0.0; 3],
            ink: [1.0; 3],
            density: CLEAR,
            lift: 0.0,
            chroma: 1.15,
            clear: 1.0,
            soft: CLEAR_SOFT,
            pool: 0.0,
            floor: SYMBOL_CONTRAST,
        };
        Self::between(Variant::Clear, look)
    }

    /// The same glass for the one action that matters: more of its tone. Regular glass becomes
    /// nearly solid. Clear glass has no tone and stays as it is.
    #[must_use]
    pub fn prominent(mut self) -> Self {
        let [regular, icon] = FULL_PROMINENT;
        let (least, full) = match self.variant {
            Variant::Regular => (PROMINENT, regular),
            Variant::Icon => (PROMINENT_ICON, icon),
            Variant::Clear => (0.0, 0.0),
        };
        self.frosted.density = self.frosted.density.max(least);
        for (look, least) in [(&mut self.look, least), (&mut self.full, full)] {
            look.density = look.density.max(least);
            // A denser tone needs less of the other step.
            look.lift = self.frosted.lift;
            look.hold();
        }
        self
    }

    /// What it was made as.
    pub fn variant(&self) -> Variant {
        self.variant
    }

    /// The colour it is made of.
    pub fn tone(&self) -> Color {
        colour::decode(self.look.tone)
    }

    /// The colour for text and icons at full strength.
    pub fn ink(&self) -> Color {
        colour::decode(self.look.ink)
    }

    /// A quieter ink: `strength` 1 is [`ink`](Self::ink), 0 is the glass's own tone. It is
    /// strengthened again until it keeps the contrast that this glass promises over any backdrop,
    /// so a secondary line of text on regular glass may be asked for at any strength.
    ///
    /// Theme colours for secondary text are chosen for opaque surfaces and usually fail on glass.
    /// This is the replacement.
    ///
    /// The ink is fitted to glass at an [`Env::strength`](crate::Env::strength) up to 0.5. Where
    /// the strength can be higher, ask [`Env::ink_at`](crate::Env::ink_at).
    pub fn ink_at(&self, strength: f32) -> Color {
        self.look.ink_at(strength, None)
    }

    /// The colour of a surface on the glass, such as the one under a hovered or chosen row: `share`
    /// of the ink mixed into the tone. It is opaque.
    ///
    /// A thin layer of ink, which does this on an opaque page, cannot be used here. The glass
    /// already goes as near to its ink as the contrast allows at full strength, and any layer
    /// more takes the text over the limit. An opaque one has the same contrast over any backdrop
    /// and at any strength. A share that would bring it too near to the ink is taken back.
    ///
    /// [`Env::fill`](crate::Env::fill) gives the same and follows increased contrast.
    pub fn fill(&self, share: f32) -> Color {
        colour::decode(self.look.fill(share))
    }

    /// Lowest contrast of the ink over any backdrop, 1 to 21, away from the rim, for glass as it
    /// was designed. No strength takes it below what the variant promises.
    pub fn worst_contrast(&self) -> f32 {
        self.look.worst(self.look.ink)
    }
}
