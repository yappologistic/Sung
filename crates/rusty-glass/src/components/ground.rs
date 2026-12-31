//! What a control on glass has to know of the glass.

use std::cell::OnceCell;

use rune::{Color, El, Live};

use crate::colour::{self, Encoded};
use crate::env::{Air, Env};
use crate::group::{self, Piece};
use crate::material::{BODY_CONTRAST, Film, Glass, Look, SYMBOL_CONTRAST};
use crate::material3::{Fill, Hct, Role, Scheme, state};
use crate::stage::Stage;

/// The glass that solid controls lie on: its ink, and opaque colours that can be told from it and
/// read on it, whatever moves behind.
///
/// [`Toolbar`](super::Toolbar) makes one for what it carries. A piece of the app's own gives one to
/// [`of`](Self::of), and a page or a dialog, where there is no glass, is one by
/// [`solid`](Self::solid).
///
/// ```
/// use rune::{Color, El, row};
/// use rusty_glass::Stage;
/// use rusty_glass::components::{Ground, Slider};
/// use rusty_glass::material3::Seed;
///
/// struct Player { glass: Stage, volume: f32 }
///
/// fn volume(player: &Player) -> El {
///     let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
///     let mut group = player.glass.group("volume");
///     let piece = group.piece("volume", scheme.glass()).size(312.0, 64.0).pill();
///     let ground = Ground::of(&scheme, &piece);
///     let slider = Slider::new("level", "Volume", player.volume)
///         .width(264.0)
///         .on_change(|player: &mut Player, volume, _| player.volume = volume)
///         .on(&ground);
///     let piece = piece.child(slider).el();
///     group.el(row().child(piece))
/// }
/// # let _ = volume(&Player { glass: Stage::new(), volume: 0.4 });
/// ```
#[derive(Clone, Debug)]
pub struct Ground<'a> {
    scheme: &'a Scheme,
    stage: Stage,
    env: Env,
    glass: Glass,
    ink: Live<Color>,
    /// The look of an opaque page. Glass has one that depends on the conditions.
    page: Option<Look>,
    /// Its quiet ink and its films of the pointer and of a press, once something asks for them. All
    /// that lies on one bar has the same.
    layers: OnceCell<(Encoded, [Film; 2])>,
    /// Whether it is a bar that stands, which has no room for anything long that lies.
    standing: bool,
    /// The group of its piece, whose keys are its own.
    group: Option<u32>,
}

impl<'a> Ground<'a> {
    /// The ground that `piece` is. Make it before the piece gets the controls as its content.
    pub fn of(scheme: &'a Scheme, piece: &Piece<'_>) -> Self {
        Self {
            group: Some(piece.group()),
            ..Self::new(scheme, piece.stage(), piece.glass(), &piece.ink())
        }
    }

    /// An opaque surface in the colours of `fill`, such as a page, a card or a dialog: Material's
    /// controls with no glass under them. Settings mostly stand on one, because glass is for what
    /// floats.
    ///
    /// ```
    /// use rune::{Color, El, col};
    /// use rusty_glass::Stage;
    /// use rusty_glass::components::{Ground, Switch};
    /// use rusty_glass::material3::{Fill, Seed};
    ///
    /// struct App { glass: Stage, sounds: bool }
    ///
    /// fn settings(app: &App) -> El {
    ///     let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
    ///     let page = Fill { color: scheme.surface, ink: scheme.on_surface };
    ///     let ground = Ground::solid(&scheme, &app.glass, page);
    ///     let sounds = Switch::new("sounds", "Sounds", app.sounds)
    ///         .on_press(|app: &mut App| app.sounds = !app.sounds);
    ///     col().fill(page.color).child(sounds.on(&ground))
    /// }
    /// # let _ = settings(&App { glass: Stage::new(), sounds: true });
    /// ```
    pub fn solid(scheme: &'a Scheme, stage: &Stage, fill: Fill) -> Self {
        let glass = Glass::regular(fill.color, fill.ink);
        let mut ground = Self::new(scheme, stage, glass, &Live::new(glass.ink()));
        ground.env.strength = 0.0;
        // Glass would turn white or black with increased contrast. The page is the app's, and has
        // the colour it has: only the ink can do more.
        let mut look = glass.opaque(fill.color);
        if ground.env.increased_contrast {
            look.ink = colour::pole(look.tone);
        }
        ground.ink = Live::new(colour::decode(look.ink));
        ground.page = Some(look);
        ground
    }

    /// The ground that a piece of `glass` is, whose ink is `ink`: [`of`](Self::of) for a piece that
    /// is out of reach.
    pub fn new(scheme: &'a Scheme, stage: &Stage, glass: Glass, ink: &Live<Color>) -> Self {
        Self {
            scheme,
            stage: stage.clone(),
            env: stage.env(),
            glass,
            ink: ink.clone(),
            page: None,
            layers: OnceCell::new(),
            standing: false,
            group: None,
        }
    }

    /// `key` for the stage, which knows all controls of the window.
    pub(super) fn scoped(&self, key: &str) -> String {
        match self.group {
            Some(group) => group::scoped(group, key),
            None => key.to_owned(),
        }
    }

    /// The scheme everything on it is coloured from.
    pub fn scheme(&self) -> &'a Scheme {
        self.scheme
    }

    /// The glass itself.
    pub fn glass(&self) -> Glass {
        self.glass
    }

    /// The conditions it was made under.
    pub fn env(&self) -> &Env {
        &self.env
    }

    /// The ink for icons and words that stand on the bare glass. It follows changes of the glass.
    pub fn ink(&self) -> &Live<Color> {
        &self.ink
    }

    /// A quieter ink for second lines. It can be read on a [`fill`](Self::fill) and on a
    /// [`film`](Self::film) as well.
    pub fn quiet(&self) -> Color {
        let (quiet, _) = self.layers();
        colour::decode(quiet)
    }

    /// Material's state layer on glass, such as [`state::HOVER`]: `share` of the ink as a film that
    /// lets the glass through. It has as much of the tone in it as ink needs to be read there, a
    /// [`quiet`](Self::quiet) one too.
    pub fn film(&self, share: f32) -> Color {
        let (look, (quiet, _)) = (self.look(), self.layers());
        look.film(share, (quiet, look.floor), None).color()
    }

    /// An opaque surface with `share` of the ink in it, for what must not show what is under it.
    pub fn fill(&self, share: f32) -> Color {
        colour::decode(self.look().fill(share))
    }

    /// The full ink as it is now, for what cannot follow the glass, such as a focus ring.
    pub fn line(&self) -> Color {
        colour::decode(self.look().ink)
    }

    /// The surface under what is chosen, and the ink on it. With increased contrast it is the ink
    /// of the glass, and what stands on it has the tone. The ink has 4.5 to 1, for words.
    ///
    /// On a page the two are the scheme's own. On glass they may be another tone of the same colour,
    /// because Material tells what is chosen from what is not by a quieter ink on the rest, and
    /// glass has no room for a quieter ink. So the ink here has 7 to 1 where the fill leaves room
    /// for it, and is never weaker than that of the glass would be. A dark surface is lighter than
    /// its glass over any backdrop, or it would be a hole in it. A light one is darker than the tone
    /// of its glass: Material's `secondary_container` has the lightness of the glass, and would be
    /// gone where the glass is solid.
    pub fn chosen(&self, role: Role) -> (Color, Color) {
        if self.env.increased_contrast {
            let look = self.look();
            return (colour::decode(look.ink), colour::decode(look.tone));
        }
        let Fill { mut color, ink } = self.scheme.fill(role);
        let glass = self.page.is_none().then(|| self.look());
        if let Some(look) = &glass {
            let apart = |light: f32, dark: f32| light + 0.05 >= (dark + 0.05) * RAISED;
            color = if look.side() < 0.5 {
                let [_, lightest] = look.extremes().map(colour::luminance);
                move_to(color, DEEPEST, |under| {
                    apart(colour::luminance(under), lightest)
                })
            } else {
                let tone = colour::luminance(look.tone);
                move_to(color, 0.0, |under| apart(tone, colour::luminance(under)))
            };
        }
        let under = colour::encode(color);
        // What is chosen is never quieter than its neighbours, which have the ink of the glass.
        let wanted = glass.map_or(BODY_CONTRAST, |look| {
            colour::contrast(under, look.ink).max(STRONG)
        });
        let pole = colour::decode(colour::pole(under));
        let ink = shade(ink, Hct::of(pole).tone, |ink| {
            colour::contrast(under, ink) >= wanted
        });
        (color, ink)
    }

    /// `color` for a thing that lies on the bare glass and has to be seen there, such as the track
    /// of a slider: moved toward the ink until it has 3 to 1 over any backdrop, which is what a
    /// graphic needs. With increased contrast it is the ink.
    pub fn accent(&self, color: Color) -> Color {
        self.seen(color, SYMBOL_CONTRAST * LIGHT, 0.0)
    }

    fn layers(&self) -> (Encoded, [Film; 2]) {
        *self.layers.get_or_init(|| layers(&self.look()))
    }

    fn look(&self) -> Look {
        self.page
            .unwrap_or_else(|| Air::from(&self.env).look(&self.glass))
    }

    /// `color`, moved toward the ink of the glass until it has `floor` over any backdrop, and the
    /// `least` under the films of the pointer and of a press.
    fn seen(&self, color: Color, floor: f32, least: f32) -> Color {
        let look = self.look();
        if self.env.increased_contrast {
            return colour::decode(look.ink);
        }
        let (_, [hover, press]) = self.layers();
        let hovered = look.beneath(Some(hover));
        let held = hovered.map(|under| press.over(under));
        let under = hovered.iter().chain(held.as_flattened());
        let holds = |color: Encoded| {
            look.worst(color) >= floor
                && under
                    .clone()
                    .all(|under| colour::contrast(*under, color) >= least)
        };
        let end = f64::from(100.0 * (1.0 - look.side()));
        let color = shade(color, end, holds);
        if holds(colour::encode(color)) {
            color
        } else {
            colour::decode(look.ink)
        }
    }
}

/// For the parts of a control that lie on one another.
impl Ground<'_> {
    /// `color` as it can be seen in every frame while the glass is on its way from another look, on
    /// the glass or on a thing there in the colour `under`, or `None` where the glass rests. What
    /// was chosen for the glass it will be can be lost on the one it still is.
    pub(super) fn on_its_way(&self, color: Color, under: Option<Color>) -> Option<Live<Color>> {
        if self.page.is_some() {
            return None;
        }
        // It keeps as much as it will have, up to what is asked of words with a colour.
        let look = self.look();
        let will = look.worst(colour::encode(under.unwrap_or(color)));
        let floor = will.clamp(SYMBOL_CONTRAST * LIGHT, BODY_CONTRAST * READ_WELL);
        self.stage.tint(&self.ink, &look, color, under, floor)
    }

    /// Words or a symbol in `color` on the bare glass.
    pub(super) fn written(&self, el: El, color: Color) -> El {
        let el = el.color(color);
        match self.on_its_way(color, None) {
            Some(live) => el.live_text_color(&live),
            None => el,
        }
    }

    /// A symbol in `color` on a part of a control in the colour `under`.
    pub(super) fn drawn_over(&self, el: El, color: Color, under: Color) -> El {
        let el = el.color(color);
        match self.on_its_way(color, Some(under)) {
            Some(live) => el.live_text_color(&live),
            None => el,
        }
    }

    /// A part of a control on the bare glass, filled with `color`.
    pub(super) fn filled(&self, el: El, color: Color) -> El {
        let el = el.fill(color);
        match self.on_its_way(color, None) {
            Some(live) => el.live_fill(&live),
            None => el,
        }
    }

    /// The same for a thing that lies on a part of a control in the colour `under`.
    pub(super) fn filled_over(&self, el: El, color: Color, under: Color) -> El {
        let el = el.fill(color);
        match self.on_its_way(color, Some(under)) {
            Some(live) => el.live_fill(&live),
            None => el,
        }
    }

    /// The same for a border of this width.
    pub(super) fn edged(&self, el: El, width: f32, color: Color) -> El {
        let el = el.border(width, color);
        match self.on_its_way(color, None) {
            Some(live) => el.live_border(&live),
            None => el,
        }
    }

    /// The stage that moves what is on it.
    pub(super) fn stage(&self) -> &Stage {
        &self.stage
    }

    /// Whether it is glass and not a page.
    pub(super) fn glazed(&self) -> bool {
        self.page.is_none()
    }

    /// The part of a track that a value has not reached. A graphic at most lies on it, so it lets
    /// more of the glass through than what carries words.
    pub(super) fn track(&self) -> Color {
        let look = self.look();
        look.film(TRACK, (look.ink, SYMBOL_CONTRAST), None).color()
    }

    /// The layer of the pointer.
    pub(super) fn hovered(&self) -> Color {
        let (_, [hover, _]) = self.layers();
        hover.color()
    }

    /// The layer of a press. It lies over that of the pointer, as in `Ripple.kt`, which draws both.
    pub(super) fn pressed(&self) -> Color {
        let (_, [_, press]) = self.layers();
        press.color()
    }

    /// A `fill` under the pointer and pressed: Material's state layers of the `ink` on it. Where
    /// they would leave the ink less than 4.5 to 1 they are of its opposite, black or white.
    pub(crate) fn answers((fill, ink): (Color, Color)) -> [Color; 2] {
        let layers = |of: Color| [state::HOVER, state::PRESSED].map(|v| state::layer(fill, of, v));
        let on = colour::encode(ink);
        let [hover, pressed] = layers(ink);
        if colour::contrast(colour::encode(pressed), on) >= BODY_CONTRAST {
            [hover, pressed]
        } else {
            layers(colour::decode(colour::pole(on)))
        }
    }

    /// The ground of a bar that stands if `standing`.
    pub(super) fn standing(mut self, standing: bool) -> Self {
        self.standing = standing;
        self
    }

    /// The accent for the words of a text button on a page or a dialog, where Material's own can be
    /// read. Glass has none.
    pub(super) fn text_button(&self) -> Option<Color> {
        let primary = self.scheme.primary;
        (self.page).map(|_| self.seen(primary, BODY_CONTRAST, SYMBOL_CONTRAST))
    }

    pub(super) fn stands(&self) -> bool {
        self.standing
    }

    /// `el` with changes that are there at once where nothing may travel. The app can ask for that
    /// on its own, and Rune only knows what the system asks for.
    pub(super) fn paced(&self, el: El) -> El {
        if self.env.reduced_motion {
            el.instant_changes()
        } else {
            el
        }
    }

    /// `el` that takes `scale` of its size while its control is held, unless nothing may travel.
    pub(super) fn squeezed(&self, el: El, [x, y]: [f32; 2]) -> El {
        if self.env.reduced_motion {
            el
        } else {
            el.group_press_scale_xy(x, y)
        }
    }

    /// `color` for a few words on the bare glass, moved like an [`accent`](Self::accent) until it
    /// is read well over any backdrop.
    pub(super) fn words(&self, color: Color) -> Color {
        self.seen(color, BODY_CONTRAST * READ_WELL, BODY_CONTRAST * LIGHT)
    }

    /// `ink` for a thing on `fill`, or black or white where it could not be seen there.
    pub(super) fn over(fill: Color, ink: Color) -> Color {
        let under = colour::encode(fill);
        if colour::contrast(under, colour::encode(ink)) >= SYMBOL_CONTRAST {
            ink
        } else {
            colour::decode(colour::pole(under))
        }
    }
}

/// Glass of a colour, for a button that is a piece by itself. More colour is more emphasis, so what
/// stands on it is not greyer than on the plain glass beside it. Material's inks for the containers
/// are, and here they have the tone of `on_surface` in their own hue. An ink of the other side, dark
/// among light ones, is told from the rest anyway and stays.
pub(super) fn coloured(scheme: &Scheme, role: Role) -> Glass {
    let plain = scheme.fill(Role::Surface);
    let Fill { color, mut ink } = scheme.fill(role);
    let takes_light = |color| colour::pole(colour::encode(color))[0] > 0.5;
    let light = takes_light(color);
    let (own, tone) = (Hct::of(ink), Hct::of(plain.ink).tone);
    if light == takes_light(plain.color) && (tone > own.tone) == light {
        ink = Hct { tone, ..own }.color();
    }
    Fill { color, ink }.glass().prominent()
}

/// The tone of `color` that is nearest to its own on the way to the tone `end` and `holds`, or that
/// of the end. Hue and chroma stay as far as the tone has them: mixed with an ink, a colour would
/// turn grey.
fn shade(color: Color, end: f64, holds: impl Fn(Encoded) -> bool) -> Color {
    if holds(colour::encode(color)) {
        return color;
    }
    let own = Hct::of(color);
    let at = |tone: f64| Hct { tone, ..own }.color();
    let (mut short, mut far) = (own.tone, end);
    // Seven halves are less than one tone.
    for _ in 0..7 {
        let middle = f64::midpoint(short, far);
        if holds(colour::encode(at(middle))) {
            far = middle;
        } else {
            short = middle;
        }
    }
    at(far)
}

/// `color` in the tone nearest to its own that `holds`, lighter or darker up to `end`, and as
/// colourful for its distance from black or white as it was. With the chroma it had it would look
/// grey.
fn move_to(color: Color, end: f64, holds: impl Fn(Encoded) -> bool) -> Color {
    let own = Hct::of(color);
    let lighter = end > 0.0;
    if lighter && own.tone >= end {
        return color;
    }
    let tone = Hct::of(shade(color, end, holds)).tone;
    let from = |tone: f64| if lighter { tone } else { 100.0 - tone };
    let chroma = own.chroma * (from(tone) / from(own.tone).max(1.0)).max(1.0);
    Hct {
        chroma,
        tone,
        ..own
    }
    .color()
}

/// The quiet ink, the film under the pointer, and that of a press over it.
fn layers(look: &Look) -> (Encoded, [Film; 2]) {
    let quiet = colour::encode(look.ink_at(QUIET, &[look.fill(state::PRESSED)]));
    let hover = look.film(state::HOVER, (quiet, look.floor), None);
    let press = look.film(state::PRESSED, (quiet, look.floor), Some(hover));
    (quiet, [hover, press])
}

/// What an accent has to spare for the light that lies on the glass as it is drawn.
const LIGHT: f32 = 1.04;

/// How far coloured words stay above the least contrast of text. They are few, and say what to do.
const READ_WELL: f32 = 1.25;

/// Contrast of the ink on what is chosen, where the fill leaves room for it: WCAG 2.2 success
/// criterion 1.4.6 (<https://www.w3.org/TR/WCAG22/#contrast-enhanced>).
const STRONG: f32 = 7.0;

/// Contrast of a dark surface to its glass over white, where that is lightest, and of a light one
/// to the tone of its glass. It is seen, and leaves room for the ink on it.
const RAISED: f32 = 1.3;

/// The lightest tone such a surface gets. Above 49 light ink can no longer be read well
/// (`color_spec_2025.ts`, `primary`).
const DEEPEST: f64 = 49.0;

/// The share of the ink in the part of a track beyond the value.
const TRACK: f32 = 0.24;

/// Strength of the ink of second lines.
const QUIET: f32 = 0.75;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material3::{Seed, Style};

    /// Material keeps its accent apart from every surface, so nothing has to be moved there,
    /// however clear the glass of the window is.
    #[test]
    fn a_page_leaves_the_accent_as_it_is() {
        let stage = Stage::new();
        stage.set_env(Env {
            strength: 1.0,
            ..Env::default()
        });
        for style in Style::ALL {
            for seed in [0x0067_50a4, 0x00ff_e000, 0x0000_7a3d] {
                for dark in [false, true] {
                    let scheme = Seed::new(Color::srgb(seed)).style(style).scheme(dark);
                    let highest = scheme.surface_container_highest;
                    for color in [scheme.surface, scheme.surface_container_high, highest] {
                        let ink = scheme.on_surface;
                        let ground = Ground::solid(&scheme, &stage, Fill { color, ink });
                        let accent = ground.accent(scheme.primary);
                        assert_eq!(accent.hex(), scheme.primary.hex(), "{style:?} {dark}");
                        let words = ground.text_button().map(Color::hex);
                        assert_eq!(words, Some(scheme.primary.hex()), "{style:?} {dark}");
                    }
                }
            }
        }
    }

    #[test]
    fn what_stands_on_coloured_glass_is_not_greyer_than_on_plain_glass() {
        let mut stronger = 0;
        for style in Style::ALL {
            for seed in [0x0067_50a4, 0x00ff_e000, 0x0000_7a3d, 0x00ff_ffff] {
                for dark in [false, true] {
                    let scheme = Seed::new(Color::srgb(seed)).style(style).scheme(dark);
                    let plain = Hct::of(scheme.glass().ink()).tone;
                    for role in Role::ALL {
                        let name = format!("{style:?} {seed:06x} {dark} {role:?}");
                        let glass = coloured(&scheme, role);
                        assert!(glass.worst_contrast() >= BODY_CONTRAST - 0.05, "{name}");
                        let [has, own] = [glass.ink(), scheme.fill(role).ink].map(Hct::of);
                        // An ink of the other side has nothing beside it to be weaker than.
                        if (has.tone > 50.0) == (plain > 50.0) {
                            let short = if dark {
                                plain - has.tone
                            } else {
                                has.tone - plain
                            };
                            assert!(short < 1.0, "{name}: tone {} for {plain}", has.tone);
                        }
                        if (has.tone - own.tone).abs() > 1.0 {
                            stronger += 1;
                            let turned = (has.hue - own.hue).abs();
                            let grey = own.chroma.min(has.chroma) < 8.0;
                            assert!(
                                grey || turned.min(360.0 - turned) < 12.0,
                                "{name}: {turned}"
                            );
                        }
                    }
                }
            }
        }
        assert!(stronger > 50, "{stronger}");
    }

    #[test]
    fn an_accent_can_be_seen_over_anything_and_is_kept_where_it_can() {
        let mut kept = 0;
        for style in Style::ALL {
            for seed in [0x0067_50a4, 0x00ff_e000, 0x0000_7a3d, 0x00ff_ffff] {
                for dark in [false, true] {
                    let scheme = Seed::new(Color::srgb(seed)).style(style).scheme(dark);
                    for strength in [0.0, 0.5, 1.0] {
                        let stage = Stage::new();
                        let env = Env {
                            strength,
                            ..Env::default()
                        };
                        stage.set_env(env);
                        let glass = scheme.glass();
                        let ink = Live::new(glass.ink());
                        let ground = Ground::new(&scheme, &stage, glass, &ink);
                        let accent = ground.accent(scheme.primary);
                        let worst = Air::from(&env).look(&glass).worst(colour::encode(accent));
                        assert!(worst >= SYMBOL_CONTRAST - 2e-3, "{style:?} {dark}: {worst}");
                        kept += usize::from(accent.hex() == scheme.primary.hex());
                    }
                }
            }
        }
        assert!(kept > 60, "only {kept} accents are the scheme's own");
    }

    /// What is chosen is never darker than dark glass, and its ink is strong. The hue stays.
    #[test]
    fn what_is_chosen_stands_out_from_glass_in_every_scheme() {
        let roles = [
            Role::Primary,
            Role::Secondary,
            Role::SecondaryContainer,
            Role::TertiaryContainer,
            Role::Error,
        ];
        for style in Style::ALL {
            for seed in [0x0067_50a4, 0x00ff_e000, 0x0000_7a3d, 0x00ff_ffff] {
                for dark in [false, true] {
                    for strength in [0.0, 0.5, 1.0] {
                        let scheme = Seed::new(Color::srgb(seed)).style(style).scheme(dark);
                        let stage = Stage::new();
                        let env = Env {
                            strength,
                            ..Env::default()
                        };
                        stage.set_env(env);
                        let glass = scheme.glass();
                        let live = Live::new(glass.ink());
                        let ground = Ground::new(&scheme, &stage, glass, &live);
                        let [_, bright] = Air::from(&env).look(&glass).extremes();
                        for role in roles {
                            let name = format!("{style:?} {seed:x} {dark} {strength} {role:?}");
                            let own = scheme.fill(role).color;
                            let (fill, ink) = ground.chosen(role);
                            let [under, on] = [fill, ink].map(colour::encode);
                            let seen = colour::contrast(under, on);
                            assert!(seen >= BODY_CONTRAST - 0.05, "{name}: ink {seen}");
                            // What is chosen is not the quietest thing on its bar, whatever the
                            // ink of the glass would be on it.
                            let plain = colour::contrast(under, colour::encode(glass.ink()));
                            assert!(seen >= plain - 0.05, "{name}: ink {seen}, plain {plain}");
                            let states = Ground::answers((fill, ink)).map(colour::encode);
                            for state in states {
                                let seen = colour::contrast(state, on);
                                assert!(seen >= BODY_CONTRAST - 0.05, "{name}: layer {seen}");
                                assert_ne!(state, under, "{name}: no answer");
                            }
                            let [rest, hover, press] =
                                [under, states[0], states[1]].map(colour::luminance);
                            assert_eq!(hover > rest, press > hover, "{name}: two ways");
                            if dark {
                                let [fill, glass] = [under, bright].map(colour::luminance);
                                assert!(fill > glass, "{name}: a hole, {fill} in {glass}");
                            } else {
                                // At any strength it can be told from the glass when that is solid,
                                // and is Material's own where that could be already.
                                let tone = colour::encode(scheme.fill(Role::Surface).color);
                                let apart = |of| {
                                    let of = colour::encode(of);
                                    let less = colour::luminance(of) < colour::luminance(tone);
                                    if less {
                                        colour::contrast(tone, of)
                                    } else {
                                        1.0
                                    }
                                };
                                assert!(apart(fill) >= RAISED - 0.02, "{name}: {}", apart(fill));
                                assert!(fill == own || apart(own) < RAISED, "{name}: moved");
                            }
                            let [had, has] = [own, fill].map(Hct::of);
                            // Another tone has more chroma, or it would be a grey among colours.
                            // Not where it was a grey to begin with, or the screen has no more.
                            let grey = had.chroma < 4.0;
                            let from = |of: Hct| if dark { of.tone } else { 100.0 - of.tone };
                            let rich = has.chroma / from(has) >= 0.9 * had.chroma / from(had);
                            let end = Hct {
                                chroma: 200.0,
                                ..has
                            }
                            .color();
                            let full = has.chroma >= 0.9 * Hct::of(end).chroma;
                            assert!(
                                rich || full || grey || fill == own,
                                "{name}: {had:?} to {has:?}"
                            );
                            if had.chroma > 12.0 && has.chroma > 12.0 {
                                let turned = (had.hue - has.hue).abs();
                                assert!(turned.min(360.0 - turned) < 6.0, "{name}: {turned}");
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_dot_that_could_not_be_seen_is_black_or_white() {
        let [white, black] = [Color::WHITE, Color::BLACK];
        let light = Color::srgb(0x00ee_eeee);
        for (fill, ink, seen) in [
            (white, light, black),
            (black, black, white),
            (white, black, black),
        ] {
            assert_eq!(Ground::over(fill, ink).hex(), seen.hex());
        }
    }
}
