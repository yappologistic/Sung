//! Material 3 colour roles from one source colour.
//!
//! Five tonal palettes are spread around the source, then each role takes a tone from its
//! palette and moves it only as far as its contrast curve asks. The tones, curves and pairings
//! are the 2021 specification's (material-color-utilities, `color_spec_2021.ts` and
//! `dynamic_scheme.ts`).

#![expect(
    clippy::unreadable_literal,
    reason = "a colour reads as its six hex digits"
)]

use rune::Color;
use rune::color::srgb_decode;

use crate::hct::{Hct, Rgb, luminance_of, measure, solve, tone_from, tone_of, turn, warmth};

/// `rgb`, which is encoded sRGB, as the renderer takes it, which is linear light.
pub(crate) fn colour(rgb: Rgb) -> Color {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a channel in 0 to 1 fits an f32"
    )]
    let channel = |v: f64| srgb_decode(v as f32);
    Color {
        r: channel(rgb.r),
        g: channel(rgb.g),
        b: channel(rgb.b),
        a: 1.0,
    }
}

/// How much of the source colour the interface takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Variant {
    /// Barely tinted.
    Neutral,
    /// Material's default.
    #[default]
    TonalSpot,
    /// All the chroma sRGB can hold.
    Vibrant,
    /// The hue turned around on purpose.
    Expressive,
    /// The source's own chroma: what an album cover asks for.
    Content,
}

/// A fixed hue and chroma read at any tone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    /// HCT hue in degrees.
    pub hue: f64,
    /// HCT chroma.
    pub chroma: f64,
}

impl Palette {
    /// The palette's colour at `tone`.
    pub fn tone(self, tone: f64) -> Rgb {
        solve(self.hue, self.chroma, tone)
    }
}

macro_rules! roles {
    ($($(#[$doc:meta])* $name:ident),+ $(,)?) => {
        /// Every colour role the interface draws with, by its Material name.
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct Scheme { $($(#[$doc])* pub $name: Rgb),+ }

        impl Scheme {
            /// Every role with its name, for tests and for blending two schemes.
            pub fn roles(&self) -> Vec<(&'static str, Rgb)> {
                vec![$((stringify!($name), self.$name)),+]
            }
        }

        /// The roles as colours the renderer takes, plus which way round they are.
        ///
        /// Plain data, copied into every function that draws.
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct Theme {
            /// Whether light ink sits on dark surfaces.
            pub dark: bool,
            /// Whether differences that are only a shade are to be made plain.
            pub high_contrast: bool,
            /// Whether the ring around what has the focus is drawn however the focus came there. By
            /// itself it is for the keyboard alone.
            pub shows_focus: bool,
            /// The fill of play and the played part of a seek bar. `primary`, unless the person
            /// asked for colour from the cover.
            pub accent: Color,
            /// Ink on `accent`.
            pub on_accent: Color,
            /// What glass is made of and the ink on it, where a cover gives it a colour. See
            /// [`Theme::glass`].
            pub tint: Option<(Color, Color)>,
            $($(#[$doc])* pub $name: Color),+
        }

        impl Theme {
            /// `scheme` ready to draw with.
            pub fn new(scheme: &Scheme, dark: bool) -> Self {
                Self {
                    dark,
                    high_contrast: false,
                    shows_focus: false,
                    accent: colour(scheme.primary),
                    on_accent: colour(scheme.on_primary),
                    tint: None,
                    $($name: colour(scheme.$name)),+
                }
            }
        }
    };
}

roles! {
    /// The window behind the panes. Panes are `surface`, so the canvas is one step darker than
    /// they are in either theme, and a pane reads as a sheet lying on it.
    canvas,
    /// The content panes.
    surface,
    /// The dimmest surface in either theme.
    surface_dim,
    /// The brightest surface in either theme.
    surface_bright,
    /// The container that recedes furthest.
    surface_container_lowest,
    /// A container one step from the surface.
    surface_container_low,
    /// The default container.
    surface_container,
    /// A raised container.
    surface_container_high,
    /// The container that stands out most.
    surface_container_highest,
    /// Text and icons on any surface.
    on_surface,
    /// Secondary text and icons on any surface.
    on_surface_variant,
    /// Boundaries that must be seen.
    outline,
    /// Decorative boundaries.
    outline_variant,
    /// The one accent.
    primary,
    /// Content on `primary`.
    on_primary,
    /// A quieter fill of the accent.
    primary_container,
    /// Content on `primary_container`.
    on_primary_container,
    /// The supporting accent.
    secondary,
    /// Content on `secondary`.
    on_secondary,
    /// Selection and tonal buttons.
    secondary_container,
    /// Content on `secondary_container`.
    on_secondary_container,
    /// The contrasting accent.
    tertiary,
    /// Content on `tertiary`.
    on_tertiary,
    /// A quieter fill of the contrasting accent.
    tertiary_container,
    /// Content on `tertiary_container`.
    on_tertiary_container,
    /// Errors.
    error,
    /// Content on `error`.
    on_error,
    /// A quieter fill for errors.
    error_container,
    /// Content on `error_container`.
    on_error_container,
    /// A surface from the opposite theme, for snackbars.
    inverse_surface,
    /// Content on `inverse_surface`.
    inverse_on_surface,
    /// The accent on `inverse_surface`.
    inverse_primary,
    /// What dims the window behind a modal.
    scrim,
}

struct Palettes {
    primary: Palette,
    secondary: Palette,
    tertiary: Palette,
    neutral: Palette,
    neutral_variant: Palette,
}

/// Error does not follow the source: a warning reads as a warning whatever the artwork is.
const ERROR: Palette = Palette {
    hue: 25.0,
    chroma: 84.0,
};

/// The chroma of the default scheme's accents (`color_spec_2021.ts`).
const PRIMARY_CHROMA: f64 = 36.0;
const SECONDARY_CHROMA: f64 = 16.0;

const fn palette(hue: f64, chroma: f64) -> Palette {
    Palette { hue, chroma }
}

/// Material turns the secondary and tertiary hues by an amount that depends on where the source
/// sits on the wheel. `table` holds the start of each stretch and its rotation.
fn rotated(hue: f64, table: &[(f64, f64)]) -> f64 {
    let rotation = table
        .iter()
        .rev()
        .find(|(start, _)| hue >= *start)
        .map_or(0.0, |(_, rotation)| *rotation);
    turn(hue + rotation)
}

const VIBRANT_SECONDARY: &[(f64, f64)] = &[
    (0.0, 18.0),
    (41.0, 15.0),
    (61.0, 10.0),
    (101.0, 12.0),
    (131.0, 15.0),
    (181.0, 18.0),
    (251.0, 15.0),
    (301.0, 12.0),
];
const VIBRANT_TERTIARY: &[(f64, f64)] = &[
    (0.0, 35.0),
    (41.0, 30.0),
    (61.0, 20.0),
    (101.0, 25.0),
    (131.0, 30.0),
    (181.0, 35.0),
    (251.0, 30.0),
    (301.0, 25.0),
];
const EXPRESSIVE_SECONDARY: &[(f64, f64)] = &[
    (0.0, 45.0),
    (21.0, 95.0),
    (51.0, 45.0),
    (121.0, 20.0),
    (151.0, 45.0),
    (191.0, 90.0),
    (271.0, 45.0),
];
const EXPRESSIVE_TERTIARY: &[(f64, f64)] = &[
    (0.0, 120.0),
    (51.0, 20.0),
    (121.0, 45.0),
    (151.0, 20.0),
    (191.0, 15.0),
    (271.0, 20.0),
    (321.0, 120.0),
];

fn palettes(source: Rgb, variant: Variant) -> Palettes {
    let Hct { hue, chroma, .. } = measure(source);
    match variant {
        Variant::Neutral => Palettes {
            primary: palette(hue, 12.0),
            secondary: palette(hue, 8.0),
            tertiary: palette(hue, 16.0),
            neutral: palette(hue, 2.0),
            neutral_variant: palette(hue, 2.0),
        },
        Variant::TonalSpot => Palettes {
            primary: palette(hue, PRIMARY_CHROMA),
            secondary: palette(hue, SECONDARY_CHROMA),
            tertiary: palette(turn(hue + 60.0), 24.0),
            neutral: palette(hue, 6.0),
            neutral_variant: palette(hue, 8.0),
        },
        Variant::Vibrant => Palettes {
            primary: palette(hue, 200.0),
            secondary: palette(rotated(hue, VIBRANT_SECONDARY), 24.0),
            tertiary: palette(rotated(hue, VIBRANT_TERTIARY), 32.0),
            neutral: palette(hue, 10.0),
            neutral_variant: palette(hue, 12.0),
        },
        Variant::Expressive => Palettes {
            primary: palette(turn(hue + 240.0), 40.0),
            secondary: palette(rotated(hue, EXPRESSIVE_SECONDARY), 24.0),
            tertiary: palette(rotated(hue, EXPRESSIVE_TERTIARY), 32.0),
            neutral: palette(turn(hue + 15.0), 8.0),
            neutral_variant: palette(turn(hue + 15.0), 12.0),
        },
        Variant::Content => Palettes {
            primary: palette(hue, chroma),
            secondary: palette(hue, (chroma - 32.0).max(chroma * 0.5)),
            tertiary: analogue(source),
            neutral: palette(hue, chroma / 8.0),
            neutral_variant: palette(hue, chroma / 8.0 + 4.0),
        },
    }
}

/// Content's tertiary: the first hue clockwise that is a sixth of the wheel's total temperature
/// change away, which is not a fixed 60 degrees (`temperature_cache.ts`).
fn analogue(source: Rgb) -> Palette {
    let source = measure(source);
    let start = source.hue.round();
    let steps: Vec<f64> = (0..=360)
        .map(|step| warmth(solve(start + f64::from(step), source.chroma, source.tone)))
        .collect();
    let changes: Vec<f64> = steps
        .iter()
        .zip(steps.iter().skip(1))
        .map(|(a, b)| (a - b).abs())
        .collect();
    let sixth = changes.iter().sum::<f64>() / 6.0;
    let mut travelled = 0.0;
    let mut hue = start;
    for change in changes {
        travelled += change;
        hue += 1.0;
        if travelled >= sixth {
            break;
        }
    }
    let mut found = measure(solve(hue, source.chroma, source.tone));
    if is_disliked(found) {
        found = measure(solve(found.hue, found.chroma, 70.0));
    }
    palette(found.hue, found.chroma)
}

/// Dark yellow-greens, which people dislike, are lightened (`dislike_analyzer.ts`).
fn is_disliked(color: Hct) -> bool {
    (90.0..=111.0).contains(&color.hue.round())
        && color.chroma.round() > 16.0
        && color.tone.round() < 65.0
}

/// Ratios at normal, medium and high contrast.
#[derive(Clone, Copy)]
struct Curve(f64, f64, f64);

impl Curve {
    fn at(self, level: f64) -> f64 {
        if level < 0.5 {
            self.0 + (self.1 - self.0) * level * 2.0
        } else {
            self.1 + (self.2 - self.1) * (level - 0.5) * 2.0
        }
    }
}

const ON_SURFACE: Curve = Curve(7.0, 11.0, 21.0);
const ON_VARIANT: Curve = Curve(4.5, 7.0, 11.0);
const ACCENT: Curve = Curve(4.5, 7.0, 7.0);
const CONTAINER: Curve = Curve(1.0, 3.0, 4.5);
const OUTLINE: Curve = Curve(3.0, 4.5, 7.0);

fn tone_contrast(a: f64, b: f64) -> f64 {
    let (x, y) = (luminance_of(a), luminance_of(b));
    (x.max(y) + 5.0) / (x.min(y) + 5.0)
}

/// The tone that reaches `ratio` on `background`, on whichever side works, preferring light ink
/// below tone 60. The 0.4 allows for gamut mapping (`contrast.ts`, `dynamic_color.ts`).
fn foreground(background: f64, ratio: f64) -> f64 {
    let y = luminance_of(background);
    let light = tone_from(ratio * (y + 5.0) - 5.0) + 0.4;
    let dark = tone_from((y + 5.0) / ratio - 5.0) - 0.4;
    let light = if (0.0..=100.0).contains(&light) {
        light
    } else {
        100.0
    };
    let dark = if (0.0..=100.0).contains(&dark) {
        dark
    } else {
        0.0
    };
    let (with_light, with_dark) = (
        tone_contrast(light, background),
        tone_contrast(dark, background),
    );
    if background.round() < 60.0 {
        let both_miss_alike =
            (with_light - with_dark).abs() < 0.1 && with_light < ratio && with_dark < ratio;
        if with_light >= ratio || with_light >= with_dark || both_miss_alike {
            light
        } else {
            dark
        }
    } else if with_dark >= ratio || with_dark >= with_light {
        dark
    } else {
        light
    }
}

/// The tone nearest `initial` that clears `ratio` on every one of `backgrounds`. Material checks
/// one background; the same ink runs over the whole surface ladder here, so all are checked.
fn ink(initial: f64, lighter: bool, backgrounds: &[f64], ratio: f64) -> f64 {
    let weakest = |tone: f64| {
        backgrounds
            .iter()
            .fold(21.0_f64, |worst, b| worst.min(tone_contrast(tone, *b)))
    };
    let search = |step: f64| {
        let mut tone = initial;
        while (0.0..=100.0).contains(&tone) {
            if weakest(tone) + 0.0001 >= ratio {
                return Some(tone);
            }
            tone += step;
        }
        None
    };
    let step = if lighter { 0.25 } else { -0.25 };
    search(step).or_else(|| search(-step)).unwrap_or_else(|| {
        if weakest(100.0) > weakest(0.0) {
            100.0
        } else {
            0.0
        }
    })
}

/// An accent and its container, each clearing its ratio, at least ten tones apart and out of
/// the awkward fifties (`dynamic_color.ts`, tone delta pair).
fn accent_pair(
    dark: bool,
    container: f64,
    background: f64,
    accent_ratio: f64,
    container_ratio: f64,
) -> (f64, f64) {
    const APART: f64 = 10.0;
    let direction = if dark { 1.0 } else { -1.0 };
    let (mut near, mut far) = (container, if dark { 80.0 } else { 40.0 });
    if tone_contrast(background, near) < container_ratio {
        near = foreground(background, container_ratio);
    }
    if tone_contrast(background, far) < accent_ratio {
        far = foreground(background, accent_ratio);
    }
    if (far - near) * direction < APART {
        far = (near + APART * direction).clamp(0.0, 100.0);
        if (far - near) * direction < APART {
            near = (far - APART * direction).clamp(0.0, 100.0);
        }
    }
    let awkward = |tone: f64| (50.0..60.0).contains(&tone);
    if awkward(near) {
        if dark {
            near = 60.0;
            far = far.max(near + APART);
        } else {
            near = 49.0;
            far = far.min(near - APART);
        }
    } else if awkward(far) {
        far = if dark { 60.0 } else { 49.0 };
    }
    (far, near)
}

/// Moves a container tone toward where its palette can hold the chroma it asks for
/// (`color_spec_2021.ts`, `findDesiredChromaByTone`).
fn chroma_tone(palette: Palette, initial: f64, down: bool) -> f64 {
    let mut closest = measure(palette.tone(initial));
    if closest.chroma >= palette.chroma {
        return initial;
    }
    let mut tone = initial;
    let mut peak = closest.chroma;
    while closest.chroma < palette.chroma {
        tone += if down { -1.0 } else { 1.0 };
        if !(0.0..=100.0).contains(&tone) {
            break;
        }
        let next = measure(palette.tone(tone));
        if peak > next.chroma || (next.chroma - palette.chroma).abs() < 0.4 {
            break;
        }
        if (next.chroma - palette.chroma).abs() < (closest.chroma - palette.chroma).abs() {
            closest = next;
        }
        peak = peak.max(next.chroma);
    }
    tone.clamp(0.0, 100.0)
}

/// The accent, its ink, the container and its ink.
struct Family {
    accent: Rgb,
    on_accent: Rgb,
    container: Rgb,
    on_container: Rgb,
}

/// What stands on what, for the families of accents.
#[derive(Clone, Copy)]
struct Ground {
    dark: bool,
    level: f64,
    variant: Variant,
    /// The surface that text has the hardest time on.
    hardest: f64,
}

impl Ground {
    fn new(dark: bool, variant: Variant, level: f64) -> Self {
        Self {
            dark,
            level,
            variant,
            hardest: if dark {
                bright(true, level)
            } else {
                dim(false, level)
            },
        }
    }

    fn pick(self, in_dark: f64, in_light: f64) -> f64 {
        if self.dark { in_dark } else { in_light }
    }

    fn family(self, palette: Palette, container: f64, is_error: bool) -> Family {
        let (accent, near) = accent_pair(
            self.dark,
            container,
            self.hardest,
            ACCENT.at(self.level),
            CONTAINER.at(self.level),
        );
        // Content keeps the source's tone in its containers, so its ink starts from what
        // reads on that tone. Error keeps its ordinary ink.
        let initial = if self.variant == Variant::Content && !is_error {
            foreground(container, 4.5)
        } else {
            self.pick(90.0, 30.0)
        };
        let wanted = ON_VARIANT.at(self.level);
        let on_container = if tone_contrast(near, initial) >= wanted {
            initial
        } else {
            foreground(near, wanted)
        };
        let on_accent = ink(
            self.pick(20.0, 100.0),
            !self.dark,
            &[accent],
            ON_SURFACE.at(self.level),
        );
        Family {
            accent: palette.tone(accent),
            on_accent: palette.tone(on_accent),
            container: palette.tone(near),
            on_container: palette.tone(on_container),
        }
    }
}

fn dim(dark: bool, level: f64) -> f64 {
    let curve = if dark {
        Curve(6.0, 6.0, 6.0)
    } else {
        Curve(87.0, 80.0, 75.0)
    };
    curve.at(level)
}

fn bright(dark: bool, level: f64) -> f64 {
    let curve = if dark {
        Curve(24.0, 29.0, 34.0)
    } else {
        Curve(98.0, 98.0, 98.0)
    };
    curve.at(level)
}

/// `primary` and `on_primary` of the content scheme for `source`, and nothing else of it. The
/// window asks for them whenever it is built, and the whole scheme takes some milliseconds: its
/// tertiary is looked for all around the wheel.
pub(crate) fn content_accent(source: Rgb, dark: bool, contrast: f64) -> (Rgb, Rgb) {
    let Hct { hue, chroma, tone } = measure(source);
    let ground = Ground::new(dark, Variant::Content, contrast.clamp(0.0, 1.0));
    let family = ground.family(palette(hue, chroma), tone, false);
    (family.accent, family.on_accent)
}

/// The two containers of the default scheme for `source`, each with its ink: that of the primary
/// and that of the secondary accent.
pub(crate) fn usual_containers(source: Rgb, dark: bool, contrast: f64) -> [(Rgb, Rgb); 2] {
    let hue = measure(source).hue;
    let ground = Ground::new(dark, Variant::TonalSpot, contrast.clamp(0.0, 1.0));
    [PRIMARY_CHROMA, SECONDARY_CHROMA].map(|chroma| {
        let family = ground.family(palette(hue, chroma), ground.pick(30.0, 90.0), false);
        (family.container, family.on_container)
    })
}

impl Scheme {
    /// The default: plain white or near-black panes, grey steps, and black or white for emphasis,
    /// so covers are the only colour in the window. Hue appears where it means something, in
    /// `tertiary` for links and selection marks and in `error`.
    pub fn neutral(dark: bool) -> Self {
        let pick =
            |in_dark: u32, in_light: u32| Rgb::from_u32(if dark { in_dark } else { in_light });
        Self {
            canvas: pick(0x0a0a0a, 0xf3f3f3),
            surface: pick(0x151515, 0xffffff),
            surface_dim: pick(0x0a0a0a, 0xdedede),
            surface_bright: pick(0x323232, 0xffffff),
            surface_container_lowest: pick(0x0f0f0f, 0xffffff),
            surface_container_low: pick(0x1a1a1a, 0xf9f9f9),
            surface_container: pick(0x1e1e1e, 0xf3f3f3),
            surface_container_high: pick(0x262626, 0xeeeeee),
            surface_container_highest: pick(0x2e2e2e, 0xe5e5e5),
            on_surface: pick(0xececec, 0x171717),
            on_surface_variant: pick(0xa8a8a8, 0x5c5c5c),
            // An outline has to clear 3:1 against every container it can sit on. Light needs
            // #838383 or darker against `surface_container_highest`.
            outline: pick(0x7a7a7a, 0x808080),
            outline_variant: pick(0x2c2c2c, 0xe0e0e0),
            primary: pick(0xececec, 0x171717),
            on_primary: pick(0x111111, 0xffffff),
            primary_container: pick(0x323232, 0xe5e5e5),
            on_primary_container: pick(0xececec, 0x171717),
            secondary: pick(0xa8a8a8, 0x5c5c5c),
            on_secondary: pick(0x111111, 0xffffff),
            secondary_container: pick(0x292929, 0xebebeb),
            on_secondary_container: pick(0xececec, 0x171717),
            tertiary: pick(0x7ab4f0, 0x1764b0),
            on_tertiary: pick(0x0a1c2e, 0xffffff),
            tertiary_container: pick(0x1c2c3c, 0xe4eef8),
            on_tertiary_container: pick(0xc4dcf5, 0x0f4175),
            error: pick(0xf0786f, 0xbd3029),
            on_error: pick(0x2c0a08, 0xffffff),
            error_container: pick(0x3a1a18, 0xfbecec),
            on_error_container: pick(0xf5b5b0, 0x932520),
            inverse_surface: pick(0xececec, 0x262626),
            inverse_on_surface: pick(0x171717, 0xf3f3f3),
            inverse_primary: pick(0x171717, 0xffffff),
            scrim: Rgb::from_u32(0x000000),
        }
    }

    /// The scheme for `source`. `contrast` runs from 0, Material's standard tones, through 0.5,
    /// medium, to 1, high.
    pub fn new(source: Rgb, dark: bool, variant: Variant, contrast: f64) -> Self {
        let p = palettes(source, variant);
        let level = contrast.clamp(0.0, 1.0);
        let pick = |in_dark: f64, in_light: f64| if dark { in_dark } else { in_light };
        // Each surface step at normal, medium and high contrast.
        let step = |in_dark: Curve, in_light: Curve| {
            if dark {
                in_dark.at(level)
            } else {
                in_light.at(level)
            }
        };
        let surface = pick(6.0, 98.0);
        let (dim, bright) = (dim(dark, level), bright(dark, level));
        let lowest = step(Curve(4.0, 2.0, 0.0), Curve(100.0, 100.0, 100.0));
        let low = step(Curve(10.0, 11.0, 12.0), Curve(96.0, 96.0, 95.0));
        let middle = step(Curve(12.0, 16.0, 20.0), Curve(94.0, 92.0, 90.0));
        let high = step(Curve(17.0, 21.0, 25.0), Curve(92.0, 88.0, 85.0));
        let highest = step(Curve(22.0, 26.0, 30.0), Curve(90.0, 84.0, 80.0));
        let ground = Ground::new(dark, variant, level);
        let hardest = ground.hardest;
        let ladder = [hardest, surface, low, middle, high, highest];
        let family = |palette: Palette, container: f64, is_error: bool| {
            ground.family(palette, container, is_error)
        };
        let own_tone = tone_of(source);
        let content = variant == Variant::Content;
        let usual = pick(30.0, 90.0);
        let primary = family(p.primary, if content { own_tone } else { usual }, false);
        let secondary = family(
            p.secondary,
            if content {
                chroma_tone(p.secondary, usual, !dark)
            } else {
                usual
            },
            false,
        );
        let tertiary_start = if !content {
            usual
        } else if is_disliked(measure(p.tertiary.tone(own_tone))) {
            70.0
        } else {
            own_tone
        };
        let tertiary = family(p.tertiary, tertiary_start, false);
        let error = family(ERROR, usual, true);
        let inverse = pick(90.0, 20.0);
        let on = |palette: Palette, initial: f64, backgrounds: &[f64], curve: Curve| {
            palette.tone(ink(initial, dark, backgrounds, curve.at(level)))
        };
        Self {
            canvas: p.neutral.tone(pick(lowest, middle)),
            surface: p.neutral.tone(surface),
            surface_dim: p.neutral.tone(dim),
            surface_bright: p.neutral.tone(bright),
            surface_container_lowest: p.neutral.tone(lowest),
            surface_container_low: p.neutral.tone(low),
            surface_container: p.neutral.tone(middle),
            surface_container_high: p.neutral.tone(high),
            surface_container_highest: p.neutral.tone(highest),
            on_surface: on(p.neutral, pick(90.0, 10.0), &ladder, ON_SURFACE),
            on_surface_variant: on(p.neutral_variant, pick(80.0, 30.0), &ladder, ON_VARIANT),
            outline: on(p.neutral_variant, pick(60.0, 50.0), &[hardest], OUTLINE),
            outline_variant: on(p.neutral_variant, pick(30.0, 80.0), &[hardest], CONTAINER),
            primary: primary.accent,
            on_primary: primary.on_accent,
            primary_container: primary.container,
            on_primary_container: primary.on_container,
            secondary: secondary.accent,
            on_secondary: secondary.on_accent,
            secondary_container: secondary.container,
            on_secondary_container: secondary.on_container,
            tertiary: tertiary.accent,
            on_tertiary: tertiary.on_accent,
            tertiary_container: tertiary.container,
            on_tertiary_container: tertiary.on_container,
            error: error.accent,
            on_error: error.on_accent,
            error_container: error.container,
            on_error_container: error.on_container,
            inverse_surface: p.neutral.tone(inverse),
            inverse_on_surface: p.neutral.tone(ink(
                pick(20.0, 95.0),
                !dark,
                &[inverse],
                ON_SURFACE.at(level),
            )),
            inverse_primary: p.primary.tone(ink(
                pick(40.0, 80.0),
                !dark,
                &[inverse],
                ACCENT.at(level),
            )),
            scrim: p.neutral.tone(0.0),
        }
    }
}
