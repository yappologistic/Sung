// Follows material-color-utilities
// (https://github.com/material-foundation/material-color-utilities), Copyright 2021-2025 Google
// LLC, under the Apache License, Version 2.0: LICENSES/Apache-2.0.txt. Changed: written anew in
// Rust, and cut down to what a scheme here needs. THIRD_PARTY_NOTICES.md has the details.
// SPDX-License-Identifier: MIT AND Apache-2.0

//! Which palettes a scheme has and which tone each role takes from them.
//!
//! The rules are those of material-color-utilities at commit e7dd2e6
//! (<https://github.com/material-foundation/material-color-utilities/tree/main/typescript/dynamiccolor>),
//! asked for its specification 2025 on a phone: `dynamic_scheme.ts` for the palettes,
//! `color_spec_2025.ts` and `color_spec_2021.ts` for the tones, `dynamic_color.ts` for what is done
//! about contrast. The 2025 specification has rules of its own for four of the styles. The library
//! falls back to the older rules for the others, and so do [`older`] and [`newer`].

use std::cell::OnceCell;

use super::hct::{Hct, Rgb, TonalPalette, luminance_of, measure, solve, tone_from, turn, warmth};
use super::scheme::Style;

/// What a scheme is asked for.
#[derive(Clone, Copy)]
pub(crate) struct Ask {
    pub seed: Rgb,
    pub style: Style,
    pub dark: bool,
    /// -1 for the least contrast, 0 for the usual one, 1 for the most.
    pub level: f64,
}

/// The colours of an accent: itself and its container, each with what stands on it.
pub(crate) struct Family {
    pub role: Rgb,
    pub on: Rgb,
    pub container: Rgb,
    pub on_container: Rgb,
    pub fixed: Rgb,
    pub fixed_dim: Rgb,
    pub on_fixed: Rgb,
    pub on_fixed_variant: Rgb,
}

/// Every colour of a scheme.
pub(crate) struct Colours {
    pub surface: Rgb,
    pub dim: Rgb,
    pub bright: Rgb,
    /// From the lowest to the highest.
    pub containers: [Rgb; 5],
    pub on_surface: Rgb,
    pub on_surface_variant: Rgb,
    pub outline: Rgb,
    pub outline_variant: Rgb,
    pub inverse_surface: Rgb,
    pub inverse_on_surface: Rgb,
    pub inverse_primary: Rgb,
    pub primary: Family,
    pub secondary: Family,
    pub tertiary: Family,
    pub error: Family,
}

impl Ask {
    pub(crate) fn colours(self) -> Colours {
        match self.style {
            Style::TonalSpot | Style::Neutral | Style::Vibrant | Style::Expressive => newer(self),
            Style::Monochrome | Style::Content => older(self),
        }
    }

    fn pick(self, in_dark: f64, in_light: f64) -> f64 {
        if self.dark { in_dark } else { in_light }
    }
}

/// Contrast ratios wanted at the levels -1, 0, 0.5 and 1 (`contrast_curve.ts`).
#[derive(Clone, Copy)]
struct Curve(f64, f64, f64, f64);

impl Curve {
    /// The curves of `color_spec_2025.ts`, `getCurve`, by their usual ratio. Below the usual level
    /// they ask for no less.
    const R1_5: Self = Self(1.5, 1.5, 3.0, 5.5);
    const R3: Self = Self(3.0, 3.0, 4.5, 7.0);
    const R4_5: Self = Self(4.5, 4.5, 7.0, 11.0);
    const R6: Self = Self(6.0, 6.0, 7.0, 11.0);
    const R7: Self = Self(7.0, 7.0, 11.0, 21.0);
    const R9: Self = Self(9.0, 9.0, 11.0, 21.0);
    const R11: Self = Self(11.0, 11.0, 21.0, 21.0);

    fn at(self, level: f64) -> f64 {
        let part = |from: f64, to: f64, t: f64| from + (to - from) * t;
        if level < 0.0 {
            part(self.0, self.1, level + 1.0)
        } else if level < 0.5 {
            part(self.1, self.2, level / 0.5)
        } else {
            part(self.2, self.3, (level - 0.5) / 0.5)
        }
    }
}

fn contrast(a: f64, b: f64) -> f64 {
    let [a, b] = [a, b].map(|tone| luminance_of(tone.clamp(0.0, 100.0)) + 5.0);
    a.max(b) / a.min(b)
}

/// The lighter tone that has `ratio` to this one, and the darker one, where there are such tones.
/// The 0.4 makes up for what rounding to a colour can take away (`contrast.ts`).
fn reaching(tone: f64, ratio: f64) -> [Option<f64>; 2] {
    let y = luminance_of(tone) + 5.0;
    let light = tone_from(y * ratio - 5.0) + 0.4;
    let dark = tone_from(y / ratio - 5.0) - 0.4;
    [light, dark].map(|tone| (0.0..=100.0).contains(&tone).then_some(tone))
}

/// People prefer white on a tone up to about 60, although black would have more contrast there
/// (`dynamic_color.ts`, `tonePrefersLightForeground`).
fn prefers_light(tone: f64) -> bool {
    tone.round() < 60.0
}

/// The tone for what stands on `ground` with `ratio` (`dynamic_color.ts`, `foregroundTone`).
fn foreground(ground: f64, ratio: f64) -> f64 {
    let [light, dark] = reaching(ground, ratio);
    let (light, dark) = (light.unwrap_or(100.0), dark.unwrap_or(0.0));
    let (with_light, with_dark) = (contrast(light, ground), contrast(dark, ground));
    if prefers_light(ground) {
        let alike = (with_light - with_dark).abs() < 0.1 && with_light < ratio && with_dark < ratio;
        if with_light >= ratio || with_light >= with_dark || alike {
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

/// `value` moved into a range that may be the wrong way round: the lower end wins.
fn between(low: f64, high: f64, value: f64) -> f64 {
    if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    }
}

/// `tone` if it has the contrast to `ground` that is asked for, and else the nearest that has.
/// Below the usual level it is always the nearest: that is how contrast is taken away.
fn fit(tone: f64, ground: f64, curve: Curve, level: f64) -> f64 {
    let ratio = curve.at(level);
    if level >= 0.0 && contrast(ground, tone) >= ratio {
        tone
    } else {
        foreground(ground, ratio)
    }
}

/// `hue` turned by the amount that `table` has for the part of the wheel it lies in. A row is where
/// a part begins and its turn.
fn rotated(hue: f64, table: &[(f64, f64)]) -> f64 {
    turn(hue + part_of(hue, table))
}

fn part_of(hue: f64, table: &[(f64, f64)]) -> f64 {
    let row = table.iter().rev().find(|(start, _)| hue >= *start);
    row.map_or(0.0, |(_, value)| *value)
}

// ---- The rules of 2025 -------------------------------------------------------------------------

/// `hct.ts`, `isBlue`, `isYellow` and `isCyan`.
fn is_blue(hue: f64) -> bool {
    (250.0..270.0).contains(&hue)
}
fn is_yellow(hue: f64) -> bool {
    (105.0..125.0).contains(&hue)
}
fn is_cyan(hue: f64) -> bool {
    (170.0..207.0).contains(&hue)
}

/// Turns of the hue (`dynamic_scheme.ts`, `DynamicSchemePalettesDelegateImpl2025`).
mod turns {
    pub(super) const EXPRESSIVE_SECONDARY: &[(f64, f64)] = &[
        (0.0, -160.0),
        (105.0, 155.0),
        (140.0, -100.0),
        (204.0, 96.0),
        (253.0, -96.0),
        (278.0, -156.0),
        (300.0, -165.0),
        (333.0, -160.0),
    ];
    pub(super) const EXPRESSIVE_TERTIARY: &[(f64, f64)] = &[
        (0.0, -165.0),
        (105.0, 160.0),
        (140.0, -105.0),
        (204.0, 101.0),
        (253.0, -101.0),
        (278.0, -160.0),
        (300.0, -170.0),
        (333.0, -165.0),
    ];
    pub(super) const EXPRESSIVE_NEUTRAL: &[(f64, f64)] = &[
        (0.0, 10.0),
        (71.0, 0.0),
        (124.0, 10.0),
        (253.0, 0.0),
        (278.0, 10.0),
        (300.0, 0.0),
    ];
    /// The secondary accent and the surfaces of the vibrant style.
    pub(super) const VIBRANT: &[(f64, f64)] = &[
        (0.0, -14.0),
        (38.0, 10.0),
        (105.0, -14.0),
        (140.0, 10.0),
        (333.0, -14.0),
    ];
    pub(super) const VIBRANT_TERTIARY: &[(f64, f64)] = &[
        (0.0, -72.0),
        (38.0, 35.0),
        (71.0, 24.0),
        (105.0, -24.0),
        (140.0, 62.0),
        (161.0, 50.0),
        (253.0, 62.0),
        (333.0, -72.0),
    ];
    pub(super) const NEUTRAL_TERTIARY: &[(f64, f64)] = &[
        (0.0, -32.0),
        (38.0, 26.0),
        (105.0, 10.0),
        (161.0, -39.0),
        (204.0, 24.0),
        (278.0, -15.0),
        (333.0, -32.0),
    ];
    pub(super) const TONAL_SPOT_TERTIARY: &[(f64, f64)] = &[
        (0.0, -40.0),
        (20.0, 48.0),
        (71.0, -32.0),
        (161.0, 40.0),
        (333.0, -32.0),
    ];
    /// Not a turn but the hue of errors itself, which keeps away from that of the seed.
    pub(super) const ERROR: &[(f64, f64)] = &[
        (0.0, 12.0),
        (3.0, 22.0),
        (13.0, 32.0),
        (23.0, 12.0),
        (33.0, 22.0),
        (43.0, 32.0),
        (153.0, 22.0),
        (273.0, 12.0),
    ];
}

/// A palette that knows at which tones it can show its chroma.
struct Ramp {
    palette: TonalPalette,
    lightest: OnceCell<f64>,
    darkest: OnceCell<f64>,
}

impl Ramp {
    fn new(hue: f64, chroma: f64) -> Self {
        Self {
            palette: TonalPalette::new(hue, chroma),
            lightest: OnceCell::new(),
            darkest: OnceCell::new(),
        }
    }

    /// The lightest tone with the chroma of the palette, kept in a range (`tMaxC`).
    fn light(&self, low: f64, high: f64) -> f64 {
        let own = self.lightest.get_or_init(|| best_tone(self.palette, true));
        between(low, high, *own)
    }

    /// The darkest one (`tMinC`).
    fn deep(&self, low: f64, high: f64) -> f64 {
        let own = self.darkest.get_or_init(|| best_tone(self.palette, false));
        between(low, high, *own)
    }

    fn is_cyan(&self) -> bool {
        is_cyan(self.palette.hue)
    }
}

/// Goes from white down or from black up, a tone at a time, until the palette has its chroma. If
/// it never has, this is the tone where it has most (`findBestToneForChroma`).
fn best_tone(palette: TonalPalette, down: bool) -> f64 {
    let chroma_at = |tone: f64| measure(palette.at(tone)).chroma;
    let (mut tone, step) = if down { (100.0, -1.0) } else { (0.0, 1.0) };
    let (mut best, mut most) = (tone, chroma_at(tone));
    while most < palette.chroma && (0.0..=100.0).contains(&tone) {
        tone += step;
        let chroma = chroma_at(tone);
        if chroma > most {
            (best, most) = (tone, chroma);
        }
    }
    best
}

/// The colour at `tone` with a multiple of the chroma. Yellow of tone 99 is half way between those
/// at 98 and 100 (`tonal_palette.ts`).
fn at(palette: TonalPalette, tone: f64, times: f64) -> Rgb {
    let palette = TonalPalette::new(palette.hue, palette.chroma * times);
    if (tone - 99.0).abs() < 1e-9 && is_yellow(palette.hue) {
        let [r, g, b] = palette.at(98.0);
        let [r2, g2, b2] = palette.at(100.0);
        return [(r, r2), (g, g2), (b, b2)].map(|(a, b)| a.midpoint(b) + ((a ^ b) & 1));
    }
    palette.at(tone)
}

/// The tones 50 to 64 are too dark for dark ink and too light for light ink, so nothing that
/// carries something has them.
fn settle(tone: f64) -> f64 {
    if tone >= 57.0 {
        tone.clamp(65.0, 100.0)
    } else {
        tone.clamp(0.0, 49.0)
    }
}

fn newer(ask: Ask) -> Colours {
    let Ask {
        style, dark, level, ..
    } = ask;
    let hue = measure(ask.seed).hue;
    let pick = |in_dark: f64, in_light: f64| ask.pick(in_dark, in_light);
    let error = part_of(hue, turns::ERROR);
    // Primary, secondary, tertiary, error, and what the surfaces are made of.
    let [primary, secondary, tertiary, error, neutral] = match style {
        Style::Neutral => {
            let blue = is_blue(hue);
            [
                (hue, if blue { 12.0 } else { 8.0 }),
                (hue, if blue { 6.0 } else { 4.0 }),
                (rotated(hue, turns::NEUTRAL_TERTIARY), 20.0),
                (error, 50.0),
                (hue, 1.4),
            ]
        }
        Style::Vibrant => [
            (hue, 74.0),
            (rotated(hue, turns::VIBRANT), 56.0),
            (rotated(hue, turns::VIBRANT_TERTIARY), 56.0),
            (error, 80.0),
            (rotated(hue, turns::VIBRANT), 28.0),
        ],
        Style::Expressive => {
            let ground = rotated(hue, turns::EXPRESSIVE_NEUTRAL);
            let in_dark = if is_yellow(ground) { 6.0 } else { 14.0 };
            [
                (hue, pick(36.0, 48.0)),
                (rotated(hue, turns::EXPRESSIVE_SECONDARY), pick(16.0, 24.0)),
                (rotated(hue, turns::EXPRESSIVE_TERTIARY), 48.0),
                (error, 64.0),
                (ground, pick(in_dark, 18.0)),
            ]
        }
        Style::TonalSpot | Style::Monochrome | Style::Content => [
            (hue, pick(26.0, 32.0)),
            (hue, 16.0),
            (rotated(hue, turns::TONAL_SPOT_TERTIARY), 28.0),
            (error, 60.0),
            (hue, 5.0),
        ],
    }
    .map(|(hue, chroma)| Ramp::new(hue, chroma));

    let ground = neutral.palette;
    let yellow = is_yellow(ground.hue);
    let vibrant = style == Style::Vibrant;
    // Light surfaces are lighter if they are yellow and darker if they are vibrant.
    let step = |in_dark: f64, yellowish: f64, strong: f64, usual: f64| {
        if dark {
            in_dark
        } else if yellow {
            yellowish
        } else if vibrant {
            strong
        } else {
            usual
        }
    };
    // More chroma, the farther a surface is from the page.
    let more = |spot: f64, neutral: f64, strong: f64, expressive: [f64; 2]| match style {
        Style::Neutral => neutral,
        Style::Vibrant => strong,
        Style::Expressive => {
            let [yellowish, usual] = expressive;
            if yellow { yellowish } else { usual }
        }
        Style::TonalSpot | Style::Monochrome | Style::Content => spot,
    };
    let (dim, bright) = (step(4.0, 90.0, 85.0, 87.0), step(18.0, 99.0, 97.0, 98.0));
    let farthest = more(1.7, 2.5, 1.36, [2.7, 1.75]);
    let containers = [
        at(ground, pick(0.0, 100.0), 1.0),
        at(
            ground,
            step(6.0, 98.0, 95.0, 96.0),
            more(1.25, 1.3, 1.08, [1.3, 1.15]),
        ),
        at(
            ground,
            step(9.0, 96.0, 92.0, 94.0),
            more(1.4, 1.6, 1.15, [1.6, 1.3]),
        ),
        at(
            ground,
            step(12.0, 94.0, 90.0, 92.0),
            more(1.5, 1.9, 1.22, [1.95, 1.45]),
        ),
        at(
            ground,
            step(15.0, 92.0, 88.0, 90.0),
            more(1.7, 2.2, 1.29, [2.3, 1.6]),
        ),
    ];
    // What has the least contrast to the ink: dark ink is hardest to read on the dimmest surface,
    // light ink on the brightest.
    let hardest = if dark { bright } else { dim };
    let ink = |curve: Curve| foreground(hardest, curve.at(level));
    // The vibrant style colours its text by hue alone.
    let words = more(1.7, 2.2, 1.0, [pick(3.0, 2.3), 1.6]);
    let first = if dark { Curve::R11 } else { Curve::R9 };
    let on_surface = if vibrant {
        let strong = TonalPalette::new(ground.hue, ground.chroma * 1.1);
        fit(best_tone(strong, true), hardest, first, level)
    } else {
        ink(first)
    };
    let second = if dark { Curve::R6 } else { Curve::R4_5 };
    let inverse = pick(98.0, 4.0);

    let family = |ramp: &Ramp, role: f64, containers: [f64; 2], on_container: Curve| {
        let [in_light, in_dark] = containers;
        let settled = |tone: f64| {
            if level > 0.0 {
                settle(fit(tone, hardest, Curve::R1_5, level))
            } else {
                tone
            }
        };
        let container = settled(if dark { in_dark } else { in_light });
        // The accent is at least five tones farther from the page than its container.
        let role = if dark {
            between(container + 5.0, 100.0, role)
        } else {
            between(0.0, container - 5.0, role)
        };
        let role = settle(fit(role, hardest, Curve::R4_5, level));
        let fixed = settled(in_light);
        let fixed_dim = (fixed - 5.0).clamp(0.0, 100.0);
        let paint = |tone: f64| at(ramp.palette, tone, 1.0);
        let on = |ground: f64, curve: Curve| paint(foreground(ground, curve.at(level)));
        Family {
            role: paint(role),
            on: on(role, Curve::R6),
            container: paint(container),
            on_container: on(container, on_container),
            fixed: paint(fixed),
            fixed_dim: paint(fixed_dim),
            on_fixed: on(fixed_dim, Curve::R7),
            on_fixed_variant: on(fixed_dim, Curve::R4_5),
        }
    };
    let cyan_or = |ramp: &Ramp, usual: f64| if ramp.is_cyan() { 88.0 } else { usual };

    let p = &primary;
    let (role, shades) = match style {
        Style::Neutral => (pick(80.0, 40.0), [90.0, 30.0]),
        Style::Vibrant => {
            let most = cyan_or(p, 98.0);
            let shades = [p.light(66.0, cyan_or(p, 93.0)), p.deep(66.0, 93.0)];
            (p.light(0.0, most), shades)
        }
        Style::Expressive => {
            let in_light = if is_yellow(p.palette.hue) { 25.0 } else { 98.0 };
            let most = pick(cyan_or(p, 98.0), in_light);
            let shades = [p.light(78.0, cyan_or(p, 90.0)), p.deep(30.0, 93.0)];
            (p.light(0.0, most), shades)
        }
        Style::TonalSpot | Style::Monochrome | Style::Content => {
            let role = if dark { 80.0 } else { p.light(0.0, 100.0) };
            (role, [p.light(0.0, 90.0), p.deep(35.0, 93.0)])
        }
    };
    let primary_family = family(p, role, shades, Curve::R6);
    let q = &secondary;
    let role = match style {
        Style::Vibrant => q.light(0.0, pick(90.0, 98.0)),
        Style::Neutral if dark => q.deep(0.0, 98.0),
        _ if dark => 80.0,
        _ => q.light(0.0, 100.0),
    };
    let shades = match style {
        Style::Vibrant => [q.light(84.0, 90.0), q.deep(30.0, 40.0)],
        Style::Expressive => [q.light(90.0, 95.0), 15.0],
        _ => [90.0, 25.0],
    };
    let secondary = family(q, role, shades, Curve::R6);
    let t = &tertiary;
    let role = match style {
        Style::Vibrant | Style::Expressive => t.light(0.0, cyan_or(t, pick(98.0, 100.0))),
        _ => t.light(0.0, pick(98.0, 100.0)),
    };
    let shades = match style {
        Style::Neutral => [t.light(0.0, 96.0), t.light(0.0, 93.0)],
        Style::Vibrant => [t.light(72.0, 100.0), t.light(0.0, 93.0)],
        Style::Expressive => [100.0, 93.0].map(|most| t.light(75.0, cyan_or(t, most))),
        _ => [t.light(0.0, 100.0), t.light(0.0, 93.0)],
    };
    let tertiary = family(t, role, shades, Curve::R6);
    let e = &error;
    let role = if dark {
        e.deep(0.0, 98.0)
    } else {
        e.light(0.0, 100.0)
    };
    let error = family(
        e,
        role,
        [e.light(0.0, 90.0), e.deep(30.0, 93.0)],
        Curve::R4_5,
    );

    Colours {
        surface: at(ground, step(4.0, 99.0, 97.0, 98.0), 1.0),
        dim: at(ground, dim, if dark { 1.0 } else { farthest }),
        bright: at(ground, bright, if dark { farthest } else { 1.0 }),
        containers,
        on_surface: at(ground, on_surface, words),
        on_surface_variant: at(ground, ink(second), words),
        outline: at(ground, ink(Curve::R3), words),
        outline_variant: at(ground, ink(Curve::R1_5), words),
        inverse_surface: at(ground, inverse, 1.0),
        inverse_on_surface: at(ground, foreground(inverse, Curve::R7.at(level)), 1.0),
        inverse_primary: at(
            p.palette,
            fit(p.light(0.0, 100.0), inverse, Curve::R6, level),
            1.0,
        ),
        primary: primary_family,
        secondary,
        tertiary,
        error,
    }
}

// ---- The rules of 2021 -------------------------------------------------------------------------

/// The curves of `color_spec_2021.ts`, by what they are for.
const ON: Curve = Curve(4.5, 7.0, 11.0, 21.0);
const ON_VARIANT: Curve = Curve(3.0, 4.5, 7.0, 11.0);
const ACCENT: Curve = Curve(3.0, 4.5, 7.0, 7.0);
const CONTAINER: Curve = Curve(1.0, 1.0, 3.0, 4.5);
const OUTLINE: Curve = Curve(1.5, 3.0, 4.5, 7.0);

/// Least difference between the tones of an accent and its container.
const APART: f64 = 10.0;

/// The tones a family starts from, before its contrast is looked at.
struct Tones {
    role: f64,
    on: f64,
    container: f64,
    on_container: f64,
    fixed: f64,
    fixed_dim: f64,
    on_fixed: f64,
    on_fixed_variant: f64,
}

fn older(ask: Ask) -> Colours {
    let Ask { dark, level, .. } = ask;
    let seed = measure(ask.seed);
    let Hct { hue, chroma, tone } = seed;
    let pick = |in_dark: f64, in_light: f64| ask.pick(in_dark, in_light);
    let content = ask.style == Style::Content;
    let own = |chroma: f64| TonalPalette::new(hue, if content { chroma } else { 0.0 });
    let primary = own(chroma);
    let secondary = own((chroma - 32.0).max(chroma * 0.5));
    let tertiary = if content { analogue(seed) } else { own(0.0) };
    let error = TonalPalette::new(25.0, 84.0);
    let (ground, ground_variant) = (own(chroma / 8.0), own(chroma / 8.0 + 4.0));

    let step = |in_dark: Curve, in_light: Curve| if dark { in_dark } else { in_light }.at(level);
    let dim = step(Curve(6.0, 6.0, 6.0, 6.0), Curve(87.0, 87.0, 80.0, 75.0));
    let bright = step(Curve(24.0, 24.0, 29.0, 34.0), Curve(98.0, 98.0, 98.0, 98.0));
    let containers = [
        step(Curve(4.0, 4.0, 2.0, 0.0), Curve(100.0, 100.0, 100.0, 100.0)),
        step(Curve(10.0, 10.0, 11.0, 12.0), Curve(96.0, 96.0, 96.0, 95.0)),
        step(Curve(12.0, 12.0, 16.0, 20.0), Curve(94.0, 94.0, 92.0, 90.0)),
        step(Curve(17.0, 17.0, 21.0, 25.0), Curve(92.0, 92.0, 88.0, 85.0)),
        step(Curve(22.0, 22.0, 26.0, 30.0), Curve(90.0, 90.0, 84.0, 80.0)),
    ];
    let hardest = if dark { bright } else { dim };
    let on = |tone: f64, ground: f64, curve: Curve| fit(tone, ground, curve, level);
    let family = |palette: TonalPalette, start: Tones| {
        let (container, role) = pair(
            ask,
            hardest,
            [(start.container, CONTAINER), (start.role, ACCENT)],
            false,
        );
        // Of the two fixed ones the lighter is nearer to a light page and farther from a dark one.
        let (lighter, darker) = ((start.fixed, CONTAINER), (start.fixed_dim, CONTAINER));
        let (fixed, fixed_dim) = if dark {
            let (near, far) = pair(ask, hardest, [darker, lighter], true);
            (far, near)
        } else {
            pair(ask, hardest, [lighter, darker], true)
        };
        Family {
            role: palette.at(role),
            on: palette.at(on(start.on, role, ON)),
            container: palette.at(container),
            on_container: palette.at(on(start.on_container, container, ON_VARIANT)),
            fixed: palette.at(fixed),
            fixed_dim: palette.at(fixed_dim),
            on_fixed: palette.at(on_both(start.on_fixed, [fixed_dim, fixed], ON, level)),
            on_fixed_variant: palette.at(on_both(
                start.on_fixed_variant,
                [fixed_dim, fixed],
                ON_VARIANT,
                level,
            )),
        }
    };
    let usual = Tones {
        role: pick(80.0, 40.0),
        on: pick(20.0, 100.0),
        container: pick(30.0, 90.0),
        on_container: pick(90.0, 30.0),
        fixed: 90.0,
        fixed_dim: 80.0,
        on_fixed: 10.0,
        on_fixed_variant: 30.0,
    };
    let [first, second, third] = if content {
        // The containers keep the tone of the seed, or go to where they can keep its chroma.
        let shades = [
            tone,
            chroma_tone(secondary, pick(30.0, 90.0), !dark),
            liked(measure(tertiary.at(tone))).tone,
        ];
        shades.map(|container| Tones {
            container,
            on_container: foreground(container, 4.5),
            ..usual
        })
    } else {
        [
            Tones {
                role: pick(100.0, 0.0),
                on: pick(10.0, 90.0),
                container: pick(85.0, 25.0),
                on_container: pick(0.0, 100.0),
                fixed: 40.0,
                fixed_dim: 30.0,
                on_fixed: 100.0,
                on_fixed_variant: 90.0,
            },
            Tones {
                on: pick(10.0, 100.0),
                container: pick(30.0, 85.0),
                on_container: pick(90.0, 10.0),
                fixed: 80.0,
                fixed_dim: 70.0,
                on_fixed_variant: 25.0,
                ..usual
            },
            Tones {
                role: pick(90.0, 25.0),
                on: pick(10.0, 90.0),
                container: pick(60.0, 49.0),
                on_container: pick(0.0, 100.0),
                fixed: 40.0,
                fixed_dim: 30.0,
                on_fixed: 100.0,
                on_fixed_variant: 90.0,
            },
        ]
    };
    let inverse = pick(90.0, 20.0);
    Colours {
        surface: ground.at(pick(6.0, 98.0)),
        dim: ground.at(dim),
        bright: ground.at(bright),
        containers: containers.map(|tone| ground.at(tone)),
        on_surface: ground.at(on(pick(90.0, 10.0), hardest, ON)),
        on_surface_variant: ground_variant.at(on(pick(80.0, 30.0), hardest, ON_VARIANT)),
        outline: ground_variant.at(on(pick(60.0, 50.0), hardest, OUTLINE)),
        outline_variant: ground_variant.at(on(pick(30.0, 80.0), hardest, CONTAINER)),
        inverse_surface: ground.at(inverse),
        inverse_on_surface: ground.at(on(pick(20.0, 95.0), inverse, ON)),
        inverse_primary: primary.at(on(pick(40.0, 80.0), inverse, ACCENT)),
        primary: family(primary, first),
        secondary: family(secondary, second),
        tertiary: family(tertiary, third),
        error: family(
            error,
            Tones {
                on_container: if content {
                    pick(90.0, 30.0)
                } else {
                    pick(90.0, 10.0)
                },
                ..usual
            },
        ),
    }
}

/// Two fills that belong together, the one nearer to the page first. Each has its contrast to the
/// page, they are [`APART`], and neither has a tone from 50 to 60, where no ink is good. With
/// `together` they lie on the same side of that gap.
fn pair(ask: Ask, page: f64, [near, far]: [(f64, Curve); 2], together: bool) -> (f64, f64) {
    let away = ask.pick(1.0, -1.0);
    let [mut near, mut far] = [near, far].map(|(tone, curve)| fit(tone, page, curve, ask.level));
    if (far - near) * away < APART {
        far = (near + APART * away).clamp(0.0, 100.0);
        if (far - near) * away < APART {
            near = (far - APART * away).clamp(0.0, 100.0);
        }
    }
    let gap = |tone: f64| (50.0..60.0).contains(&tone);
    let edge = ask.pick(60.0, 49.0);
    if gap(near) || (gap(far) && together) {
        near = edge;
        far = if ask.dark {
            far.max(near + APART)
        } else {
            far.min(near - APART)
        };
    } else if gap(far) {
        far = edge;
    }
    (near, far)
}

/// The tone for what stands on two fills, the first of which is the one it is fitted to.
fn on_both(tone: f64, grounds: [f64; 2], curve: Curve, level: f64) -> f64 {
    let [first, second] = grounds;
    let ratio = curve.at(level);
    let tone = fit(tone, first, curve, level);
    if contrast(first, tone) >= ratio && contrast(second, tone) >= ratio {
        return tone;
    }
    let [light, _] = reaching(first.max(second), ratio);
    let [_, dark] = reaching(first.min(second), ratio);
    if prefers_light(first) || prefers_light(second) {
        light.unwrap_or(100.0)
    } else {
        dark.or(light).unwrap_or(0.0)
    }
}

/// Moves a tone to where the palette has the chroma it asks for, or as near to it as it gets
/// (`color_spec_2021.ts`, `findDesiredChromaByTone`).
fn chroma_tone(palette: TonalPalette, tone: f64, down: bool) -> f64 {
    let off = |chroma: f64| (chroma - palette.chroma).abs();
    let mut tone = tone;
    let mut closest = measure(palette.at(tone)).chroma;
    let mut peak = closest;
    while closest < palette.chroma && (0.0..=100.0).contains(&tone) {
        tone += if down { -1.0 } else { 1.0 };
        let next = measure(palette.at(tone)).chroma;
        if peak > next || off(next) < 0.4 {
            break;
        }
        if off(next) < off(closest) {
            closest = next;
        }
        peak = peak.max(next);
    }
    tone
}

/// The first hue clockwise that is a sixth of all the change in warmth around the wheel away
/// (`temperature_cache.ts`, `analogous`).
fn analogue(seed: Hct) -> TonalPalette {
    let start = seed.hue.round();
    let around = |step: u16| solve(start + f64::from(step), seed.chroma, seed.tone);
    let changes: Vec<f64> = (0..360)
        .map(|step| warmth(around(step)))
        .collect::<Vec<_>>()
        .windows(2)
        .map(|pair| match pair {
            [a, b] => (a - b).abs(),
            _ => 0.0,
        })
        .collect();
    let sixth = changes.iter().sum::<f64>() / 6.0;
    let mut travelled = 0.0;
    let mut steps = 0;
    for change in changes {
        travelled += change;
        steps += 1;
        if travelled >= sixth {
            break;
        }
    }
    let Hct { hue, chroma, .. } = liked(measure(around(steps)));
    TonalPalette::new(hue, chroma)
}

/// Dark yellow greens are the colours that people like least, so they are made lighter
/// (`dislike_analyzer.ts`).
fn liked(color: Hct) -> Hct {
    let disliked = (90.0..=111.0).contains(&color.hue.round())
        && color.chroma.round() > 16.0
        && color.tone.round() < 65.0;
    if disliked {
        measure(solve(color.hue, color.chroma, 70.0))
    } else {
        color
    }
}
