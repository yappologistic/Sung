//! What the person has asked of every application, and the state of the window.

use rune::{Color, Cx};

use crate::colour;
use crate::material::{Glass, Look};
use crate::motion::{EFFECT, Value};
use crate::render::Style;

/// The strength the material was tuned at.
pub(crate) const TUNED: f32 = 0.5;
/// The strength at which glass is frosted: a dense tone over a blurred picture.
pub(crate) const FROSTED: f32 = 0.25;

/// Conditions the material answers to: what the person asked of the system, and how much glass the
/// app wants.
///
/// Read it in the view with [`Env::of`] and hand it to [`Stage::set_env`](crate::Stage::set_env).
///
/// ```
/// use rune::{Color, Cx};
/// use rusty_glass::{Env, Stage};
///
/// struct App { glass: Stage, amount_of_glass: f32 }
///
/// fn set(app: &App, cx: &Cx<App>) {
///     app.glass.set_env(Env {
///         // From a slider in the settings. The system's wishes win over it.
///         strength: app.amount_of_glass,
///         ..Env::of(cx, Color::BLACK)
///     });
/// }
/// ```
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent answers of the system"
)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Env {
    /// Nothing travels, grows or overshoots. Pieces appear in place.
    pub reduced_motion: bool,
    /// Glass is nearly solid and does not bend its backdrop.
    pub reduced_transparency: bool,
    /// Glass is solid with an outline in its ink.
    pub increased_contrast: bool,
    /// Every piece has a thin outline in its ink and stays the glass it is, for people who want to
    /// see where a control ends. macOS 27 has this as a setting of its own, Show Borders
    /// (<https://developer.apple.com/documentation/swiftui/environmentvalues/accessibilityshowborders>).
    /// Rune does not ask the system for it, so [`Env::of`] says no and the application may offer
    /// it.
    pub show_borders: bool,
    /// The light under a press is faint. It is for people whom flashes disturb: the systems of Apple
    /// have it as Reduce Bright Effects since their versions 26.4
    /// (<https://support.apple.com/en-us/123075>). Rune does not ask the system for this one either.
    pub reduced_bright_effects: bool,
    /// Glass recedes in a window that is not in use.
    pub focused: bool,
    /// How much glass, from 0 to 1. At 0 it is as solid as with
    /// [`reduced_transparency`](Self::reduced_transparency). At 0.25 it is frosted: a dense tone
    /// over a blurred picture. At 0.5 it is liquid, as it was designed: a faint sharp picture in a
    /// haze, and a thick rim that bends it and catches light. At 1 the picture is sharp, and the
    /// glass is as clear and bends as much as it can while everything on it can still be read. A
    /// change glides, and may come with every frame.
    pub strength: f32,
    /// Colour of the keyboard focus ring. It lies on the page, 2 points outside the glass, so it
    /// is the page's ink and not the glass's. A thin stroke in black or white, whichever is its
    /// opposite, lies inside of it: over a picture one of the two always shows.
    pub ring: Color,
}

impl Default for Env {
    fn default() -> Self {
        Self {
            reduced_motion: false,
            reduced_transparency: false,
            increased_contrast: false,
            show_borders: false,
            reduced_bright_effects: false,
            focused: true,
            strength: TUNED,
            ring: Color::WHITE,
        }
    }
}

impl Env {
    /// The system's settings, with `ring` as the colour of the focus ring.
    pub fn of<S: 'static>(cx: &Cx<S>, ring: Color) -> Self {
        Self {
            reduced_motion: cx.is_reduced_motion(),
            reduced_transparency: cx.system_reduced_transparency(),
            increased_contrast: cx.system_increased_contrast(),
            show_borders: false,
            reduced_bright_effects: false,
            focused: cx.window_focused(),
            strength: TUNED,
            ring,
        }
    }

    /// A quieter ink for `glass` under these conditions, as [`Glass::ink_at`] gives for glass as
    /// it was designed. Clearer glass leaves less room between the ink and the worst backdrop, so
    /// a quiet ink on it is stronger.
    pub fn ink_at(&self, glass: &Glass, strength: f32) -> Color {
        Air::from(self).look(glass).ink_at(strength, &[])
    }

    /// The same for text that has a [`fill`](Self::fill) of up to `share` under it at times, as the
    /// second line of a row that answers the pointer.
    pub fn ink_on(&self, glass: &Glass, share: f32, strength: f32) -> Color {
        let look = Air::from(self).look(glass);
        look.ink_at(strength, &[look.fill(share)])
    }

    /// An opaque surface on `glass`, with `share` of its ink: see [`Glass::fill`].
    pub fn fill(&self, glass: &Glass, share: f32) -> Color {
        colour::decode(Air::from(self).look(glass).fill(share))
    }

    /// The same as a film that lets the glass through, for what has no edge of its own, such as the
    /// row under the pointer: Material's state layer, for glass. The share is that of the layer, as
    /// [`state::HOVER`](crate::material3::state::HOVER).
    ///
    /// The ink of the glass can be read on it over anything. Where the layer alone would take it
    /// below its contrast the film has some of the tone in it as well, as little as that needs. For
    /// a quieter ink than that, take a [`fill`](Self::fill) and [`ink_on`](Self::ink_on).
    pub fn film(&self, glass: &Glass, share: f32) -> Color {
        let look = Air::from(self).look(glass);
        look.film(share, (look.ink, look.floor), None).color()
    }

    /// The surface under what is chosen, and the ink on it. With increased contrast a grey would
    /// not be told from the glass, and it is the other way round: a surface of ink, and what
    /// stands on it in the tone.
    pub fn chosen(&self, glass: &Glass, share: f32) -> (Color, Color) {
        let look = Air::from(self).look(glass);
        if self.increased_contrast {
            (colour::decode(look.ink), colour::decode(look.tone))
        } else {
            (colour::decode(look.fill(share)), colour::decode(look.ink))
        }
    }
}

/// What the stage draws by in one frame. The system answers yes or no and a slider moves in
/// steps, and here both are on their way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Air {
    pub reduced_motion: bool,
    pub contrast: bool,
    /// The share of the light under a press.
    pub glow: f32,
    /// How much glass, 0 to 1. Reduced transparency is 0.
    strength: f32,
    /// 1 in the window in use, 0 in another.
    focus: f32,
    /// 1 when the outline of increased contrast is there.
    outline: f32,
    /// 1 when the thin line round every piece is there.
    line: f32,
}

impl From<&Env> for Air {
    fn from(env: &Env) -> Self {
        let [strength, focus, outline, line] = Weather::targets(env);
        Self {
            reduced_motion: env.reduced_motion,
            contrast: env.increased_contrast,
            glow: if env.reduced_bright_effects {
                FAINT
            } else {
                1.0
            },
            strength,
            focus,
            outline,
            line,
        }
    }
}

/// The values of [`Air`] on their springs.
#[derive(Debug, Default)]
pub(crate) struct Weather(Option<[Value; 4]>);

impl Weather {
    fn targets(env: &Env) -> [f32; 4] {
        let strength = if env.reduced_transparency || !env.strength.is_finite() {
            0.0
        } else {
            env.strength.clamp(0.0, 1.0)
        };
        let part = |on: bool| if on { 1.0 } else { 0.0 };
        [
            strength,
            part(env.focused),
            part(env.increased_contrast),
            part(env.show_borders),
        ]
    }

    /// Takes over new targets. The first ones are there at once: nothing was seen before.
    pub(crate) fn aim(&mut self, env: &Env) {
        let targets = Self::targets(env);
        if let Some(values) = &mut self.0 {
            for (value, to) in values.iter_mut().zip(targets) {
                value.to = to;
            }
        } else {
            self.0 = Some(targets.map(Value::resting));
        }
    }

    /// Returns whether anything will look different in the next frame.
    pub(crate) fn step(&mut self, dt: f32) -> bool {
        let Some(values) = &mut self.0 else {
            return false;
        };
        let moving = values.iter().any(|value| !value.rests());
        for value in values {
            value.step(EFFECT, dt, 0.0005);
        }
        moving
    }

    pub(crate) fn air(&self, env: &Env) -> Air {
        let mut air = Air::from(env);
        if let Some(values) = &self.0 {
            [air.strength, air.focus, air.outline, air.line] =
                values.map(|value| value.at.clamp(0.0, 1.0));
        }
        air
    }
}

/// What is left of the light under a press for someone who asked for less of it.
const FAINT: f32 = 0.25;
/// Opacity that glass gains in a window that is not in use, and the shares of rim and shadow it
/// keeps there.
const AWAY: [f32; 3] = [0.08, 0.6, 0.5];
/// Light on the rim, and blur as a share of what the size of the piece asks for, at strengths 0,
/// [`FROSTED`], [`TUNED`] and 1.
const RIM: [f32; 4] = [0.5, 1.0, 1.5, 1.9];
const FROST: [f32; 4] = [2.0, 1.0, 1.0, 1.0];

/// Between four values at strengths 0, [`FROSTED`], [`TUNED`] and 1.
fn along([none, frosted, tuned, full]: [f32; 4], strength: f32) -> f32 {
    let part = |from: f32, to: f32, a: f32, b: f32| from + (to - from) * ((strength - a) / (b - a));
    if strength <= FROSTED {
        part(none, frosted, 0.0, FROSTED)
    } else if strength <= TUNED {
        part(frosted, tuned, FROSTED, TUNED)
    } else {
        part(tuned, full, TUNED, 1.0)
    }
}

impl Air {
    /// How far the window is out of use, for glass. Solid glass does not answer to it.
    fn away(&self) -> f32 {
        (1.0 - self.focus) * (self.strength / FROSTED).min(1.0)
    }

    /// The look of `glass` under these conditions.
    pub(crate) fn look(&self, glass: &Glass) -> Look {
        if self.contrast {
            return glass.outlined();
        }
        let mut look = glass.at(self.strength);
        let [denser, ..] = AWAY;
        look.density = (look.density + denser * self.away()).min(1.0);
        look
    }

    /// How a group is painted under these conditions. `frost` is the blur in points.
    pub(crate) fn style(&self, frost: f32) -> Style {
        let [_, rim, shadow] = AWAY.map(|share| 1.0 + (share - 1.0) * self.away());
        let glass = 1.0 - self.outline;
        Style {
            lens: (self.strength / FROSTED).min(1.0) * glass,
            liquid: along([0.0, 0.0, 1.0, 2.0], self.strength) * glass,
            rim: along(RIM, self.strength) * rim * glass,
            shadow,
            border: (BORDER * self.outline).max(LINE * self.line),
            frost: frost * along(FROST, self.strength),
            around: frost,
        }
    }
}

/// Points of the outline in the ink that increased contrast draws.
const BORDER: f32 = 1.5;
/// The same for people who only want to see the edges.
const LINE: f32 = 1.0;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material::SYMBOL_CONTRAST;
    use crate::material3::state;

    /// Strengths from 0 to 1 in this many steps: finer than any slider.
    const STEPS: u16 = 400;

    fn glasses() -> Vec<Glass> {
        let mut all = vec![Glass::clear()];
        let mut state = 0x2545_F491_u32;
        let mut colour = || {
            let mut next = || {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                f32::from(u16::try_from(state >> 16).unwrap()) / 65535.0
            };
            colour::decode([next(), next(), next()])
        };
        let mut pairs = vec![(Color::WHITE, Color::BLACK), (Color::BLACK, Color::WHITE)];
        pairs.extend((0..60).map(|_| (colour(), colour())));
        for (tone, ink) in pairs {
            for make in [Glass::regular, Glass::icon] {
                all.extend([make(tone, ink), make(tone, ink).prominent()]);
            }
        }
        all
    }

    fn at(strength: f32) -> Air {
        Air::from(&Env {
            strength,
            ..Env::default()
        })
    }

    /// The window that has the keyboard is told from the others by its glass.
    #[test]
    fn glass_steps_back_in_a_window_that_is_not_in_front() {
        let look = |focused: bool| {
            let env = Env {
                focused,
                ..Env::default()
            };
            Air::from(&env).look(&Glass::regular(Color::WHITE, Color::BLACK))
        };
        assert!(look(false).density > look(true).density + 0.02);
    }

    #[test]
    fn everything_can_be_read_and_nothing_turns_back_at_any_strength() {
        for glass in glasses() {
            let mut last: Option<Look> = None;
            for step in 0..=STEPS {
                let look = at(f32::from(step) / f32::from(STEPS)).look(&glass);
                let contrast = look.worst(look.ink);
                assert!(contrast >= look.floor - 2e-3, "{contrast} at {step}");
                assert!(look.floor >= SYMBOL_CONTRAST);
                let quiet = colour::encode(look.ink_at(0.6, &[]));
                assert!(look.worst(quiet) >= look.floor - 2e-3, "quiet at {step}");
                // Under the pointer glass has more of its tone.
                let on_tone = colour::contrast(look.tone, quiet);
                assert!(
                    on_tone >= look.floor - 2e-3,
                    "{on_tone} on the tone at {step}"
                );
                if let Some(last) = last {
                    let less = |before: f32, after: f32, most: f32| {
                        // A quarter of a level out of 255 cannot be seen.
                        assert!(after <= before + 1e-3, "{before} to {after} at {step}");
                        assert!(before - after < most, "{before} to {after} at {step}");
                    };
                    // Each stage is 100 steps long and changes a share by 1 at most.
                    less(last.density, look.density, 0.0105);
                    less(last.soft, look.soft, 0.0105);
                    // What is left between the darkest and the lightest outcome.
                    let range = |look: &Look| {
                        let [dark, light] = look.extremes();
                        light.iter().zip(dark).map(|(l, d)| l - d).sum::<f32>()
                    };
                    less(-range(&last), -range(&look), 0.03);
                }
                last = Some(look);
            }
        }
    }

    /// A film keeps the ink readable over black and over white, whichever way the window blends, and
    /// lets most of the glass through.
    #[test]
    fn a_film_lets_the_glass_through_and_its_ink_be_read() {
        for glass in glasses() {
            for strength in [0.0, 0.25, 0.5, 0.75, 1.0] {
                let look = at(strength).look(&glass);
                for share in [0.0, 0.08, 0.10, 0.16, 0.3] {
                    let film = look.film(share, (look.ink, look.floor), None);
                    let over = look.beneath(Some(film));
                    let worst = over.map(|under| colour::contrast(under, look.ink));
                    let worst = worst.into_iter().fold(f32::MAX, f32::min);
                    assert!(worst >= look.floor - 2e-3, "{worst} at {strength}, {share}");
                    // As much ink as was asked for, however much of the tone there is beside it.
                    let ink = |i: usize| (film.colour[i] - look.tone[i]) * film.alpha;
                    for i in 0..3 {
                        let asked = (look.ink[i] - look.tone[i]) * share;
                        assert!((ink(i) - asked).abs() < 1e-3 || film.alpha >= 1.0);
                    }
                    let few = share <= state::PRESSED && look.worst(look.ink) > 1.25 * look.floor;
                    assert!(!few || film.alpha < 0.5, "{} for {share}", film.alpha);
                }
            }
        }
        assert!(
            at(0.5)
                .look(&Glass::clear())
                .film(0.0, ([1.0; 3], 3.0), None)
                .alpha
                < 0.5
        );
    }

    #[test]
    fn text_on_a_fill_can_be_read_at_any_strength() {
        for glass in glasses() {
            for (strength, contrast) in [(0.0, false), (0.5, false), (1.0, false), (0.5, true)] {
                let env = Env {
                    strength,
                    increased_contrast: contrast,
                    ..Env::default()
                };
                let floor = Air::from(&env).look(&glass).floor - 2e-3;
                let read = |fill: Color, ink: Color| {
                    colour::contrast(colour::encode(fill), colour::encode(ink))
                };
                for share in [0.08, 0.10, 0.14, 0.20, 0.9] {
                    let fill = env.fill(&glass, share);
                    assert!(fill.a >= 1.0);
                    let on = env.ink_on(&glass, share, 0.6);
                    assert!(
                        read(fill, on) >= floor,
                        "quiet on {share}: {}",
                        read(fill, on)
                    );
                    // The same ink stands on bare glass when nothing points at the row.
                    let look = Air::from(&env).look(&glass);
                    assert!(look.worst(colour::encode(on)) >= floor);
                    let (chosen, ink) = env.chosen(&glass, share);
                    assert!(
                        read(chosen, ink) >= floor,
                        "chosen {share}: {}",
                        read(chosen, ink)
                    );
                    if contrast {
                        // Told from the glass by more than a graphic needs.
                        assert!(read(chosen, colour::decode(look.tone)) >= SYMBOL_CONTRAST);
                    }
                }
            }
        }
        // A share that leaves room is given as asked.
        let light = Glass::regular(Color::WHITE, Color::BLACK);
        let [level, ..] = colour::encode(light.fill(0.1));
        assert!((level - 0.955 * 0.9).abs() < 1e-3, "{level}");
    }

    #[test]
    fn the_whole_group_follows_the_strength_without_a_step() {
        let parts = |style: Style| {
            [
                style.lens,
                style.liquid,
                style.rim,
                -style.frost,
                style.shadow,
                style.border,
            ]
        };
        let mut last = parts(at(0.0).style(8.0));
        for step in 1..=STEPS {
            let now = parts(at(f32::from(step) / f32::from(STEPS)).style(8.0));
            for (now, last) in now.iter().zip(last) {
                // Points of blur, the largest of them, go from 16 to 8 in 100 steps.
                assert!((0.0..0.085).contains(&(now - last)), "{last} to {now}");
            }
            last = now;
        }
    }

    #[test]
    fn the_system_wins_over_the_setting() {
        let glass = Glass::regular(Color::WHITE, Color::BLACK);
        let none = at(0.0);
        let solid = Air::from(&Env {
            reduced_transparency: true,
            strength: 1.0,
            ..Env::default()
        });
        assert_eq!(solid, none);
        let strong = |strength| {
            Air::from(&Env {
                increased_contrast: true,
                strength,
                ..Env::default()
            })
        };
        assert_eq!(strong(1.0).look(&glass), strong(0.0).look(&glass));
        assert!(strong(1.0).look(&glass).density >= 1.0);
        assert!(strong(1.0).style(8.0).lens <= 0.0);
        // A window out of use does not make solid glass different.
        let away = Air::from(&Env {
            focused: false,
            strength: 0.0,
            ..Env::default()
        });
        assert_eq!(away.style(8.0), none.style(8.0));
        assert_eq!(away.look(&glass), none.look(&glass));
        assert_eq!(at(f32::NAN), none);
    }

    #[test]
    fn a_dragged_strength_glides_and_follows() {
        let to = |strength| Env {
            strength,
            ..Env::default()
        };
        let mut weather = Weather::default();
        weather.aim(&to(0.0));
        assert!(!weather.step(0.006), "it glided to where it began");
        // One second of dragging at 165 frames a second, from none to all.
        let mut last = 0.0;
        for frame in 1..=165_u8 {
            let aim = f32::from(frame) / 165.0;
            weather.aim(&to(aim));
            assert!(weather.step(1.0 / 165.0));
            let now = weather.air(&to(aim)).strength;
            assert!((0.0..0.02).contains(&(now - last)), "{last} to {now}");
            assert!(aim - now < 0.06, "{now} trails {aim}");
            last = now;
        }
        // And a jump of the target is not a jump of the glass.
        weather.aim(&to(0.0));
        weather.step(1.0 / 165.0);
        assert!(last - weather.air(&to(0.0)).strength < 0.05);
        let frames = (0..200).take_while(|_| weather.step(1.0 / 165.0)).count();
        assert!((10..60).contains(&frames), "{frames}");
        assert_eq!(weather.air(&to(0.0)).strength.to_bits(), 0.0_f32.to_bits());
    }
}
