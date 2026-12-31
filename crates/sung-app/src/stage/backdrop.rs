//! What lies behind the now playing page: its colours at rest, the same colours wandering, the
//! cover itself, a picture of the person's own, or nothing.

use std::sync::LazyLock;
use std::sync::mpsc::{Receiver, channel};

use rune::{Color, El, ElementShader, Live, Pixels, ShaderSpec, el};
use sung_model::{Art, BANDS, Backdrop, Scene};
use sung_theme::fields::{self, FIELDS};
use sung_theme::wash::{self, Strength};
use sung_theme::{Theme, metrics, motion};

use crate::App;
use crate::ring::Pose;

static DRIFT: LazyLock<ShaderSpec> = LazyLock::new(|| ShaderSpec::new(include_str!("drift.wgsl")));

/// How fast the currents go: the quickest is round in half a minute, and all of them together never.
const PACE: f32 = 0.3;
/// As many of the lowest bands are the beat: up to about 160 Hz.
const LOW: usize = 5;
/// How long the wandering takes to begin and to end, in seconds.
const EASES: f32 = 0.6;

/// The colours of the cover on their way.
pub(super) struct Drift {
    way: Live<f32>,
    swell: Live<f32>,
    beat: Pose,
    /// How fast it wanders now, from 0 to 1.
    pace: f32,
    at: f32,
    /// When it was moved on last, while it moves.
    pub(super) last: Option<f64>,
}

impl Default for Drift {
    fn default() -> Self {
        Self {
            way: Live::new(0.0),
            swell: Live::new(0.0),
            beat: Pose::default(),
            pace: 0.0,
            at: 0.0,
            last: None,
        }
    }
}

/// How strong the low notes are, from 0 to 1.
pub(super) fn beat(bands: Option<&[f32; BANDS]>) -> f32 {
    let low = bands.map_or(0.0, |bands| {
        #[expect(clippy::cast_precision_loss, reason = "five")]
        let count = LOW as f32;
        bands.iter().take(LOW).sum::<f32>() / count
    });
    if low.is_finite() {
        low.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Something that turns by itself gets its speed and loses it bit by bit, as a disc or water does.
/// `now` is on its way to `to` for `seconds`, and `eases` is how long that takes for two thirds.
pub(super) fn ease(now: f32, to: f32, seconds: f32, eases: f32) -> f32 {
    let next = now + (to - now) * (1.0 - (-seconds / eases).exp());
    if (next - to).abs() < 0.004 { to } else { next }
}

impl Drift {
    /// Goes on. Returns whether it still moves. Without `bands` nothing plays.
    pub(super) fn go(&mut self, bands: Option<&[f32; BANDS]>, seconds: f32, still: bool) -> bool {
        if still {
            return false;
        }
        let to = f32::from(u8::from(bands.is_some()));
        self.pace = ease(self.pace, to, seconds, EASES);
        self.at += self.pace * PACE * seconds;
        let swells = self.beat.go(motion::SLOW_EFFECTS, beat(bands), seconds);
        self.way.set(self.at);
        self.swell.set(self.beat.at);
        bands.is_some() || self.pace > 0.0 || swells
    }
}

/// What a cover gives, worked out once for it.
#[derive(Default)]
pub(super) struct Drawn {
    from: Option<(String, bool)>,
    strength: u8,
    fields: Option<[Color; FIELDS]>,
    soft: Option<Pixels>,
    /// The file of the person's picture and how bright it is.
    bright: Option<(String, f32)>,
    softened: Softened,
}

/// The person's picture made softer.
#[derive(Default)]
struct Softened {
    /// The file and how soft, of what was asked for last.
    wanted: Option<Which>,
    /// It on its way.
    coming: Option<Receiver<Option<Soft>>>,
    /// The last one that arrived, and nothing for a file that is no picture.
    here: Option<(Which, Option<Pixels>)>,
}

/// A file and how soft the picture in it is made, in percent.
type Which = (String, u8);
/// A picture as it comes from the thread that made it.
type Soft = (u32, u32, Vec<u8>);

/// The longer side of the picture that is made softer, in pixels. It is drawn as large as the
/// window, and what that loses is less than it is to lose.
const FROM: u16 = 480;

impl Softened {
    /// The picture in `file` as soft as that. Until it is there the last one stays, or nothing. It
    /// is read and made once, on a thread of its own.
    fn follow(&mut self, app: &App, file: &str, softness: u8) -> Option<&(Which, Option<Pixels>)> {
        let wanted = (file.to_owned(), softness);
        if self.wanted.as_ref() != Some(&wanted) {
            let (read, waker) = (app.covers.reader(file, FROM), app.bell().waker());
            let (give, take) = channel();
            let made = std::thread::Builder::new()
                .name("soft".into())
                .spawn(move || {
                    let soft = read().and_then(|(wide, high, rgba)| {
                        let sides = (usize::try_from(wide).ok()?, usize::try_from(high).ok()?);
                        let share = f32::from(softness) / 100.0;
                        let soft = fields::soften(&rgba, sides.0, sides.1, share)?;
                        Some((wide, high, soft))
                    });
                    // Nobody may want it any more.
                    let _ = give.send(soft);
                    waker();
                });
            self.coming = made.is_ok().then_some(take);
            self.wanted = Some(wanted);
        }
        self.here.as_ref()
    }

    /// Takes it once it is made. Returns whether it is there now.
    fn arrive(&mut self) -> bool {
        let made = self
            .coming
            .as_ref()
            .and_then(|coming| coming.try_recv().ok());
        let Some((which, made)) = self.wanted.clone().zip(made) else {
            return false;
        };
        self.coming = None;
        let pixels = made.map(|(wide, high, soft)| {
            let pixels = Pixels::new();
            pixels.set(wide, high, soft);
            pixels
        });
        self.here = Some((which, pixels));
        true
    }
}

impl Drawn {
    /// Whether a picture has been made softer since the last time.
    pub(super) fn arrive(&mut self) -> bool {
        self.softened.arrive()
    }

    /// Follows the cover of the song. Until it is there the last one's colours stay.
    fn follow(&mut self, app: &App, art: &Art, dark: bool) -> bool {
        let strength = app.vividness();
        let alike = self.strength == strength;
        let same = |(from, was): &(String, bool)| alike && *from == *art.0 && *was == dark;
        if self.from.as_ref().is_some_and(same) {
            return true;
        }
        let small = metrics::HEADER_COVER_COMPACT;
        let image = app.covers.song(&art.0, small, app.scale.get());
        if let Some((wide, high, rgba)) = image.to_rgba()
            && let (Ok(wide), Ok(high)) = (usize::try_from(wide), usize::try_from(high))
        {
            self.from = Some((art.0.to_string(), dark));
            self.strength = strength;
            let strength = Strength::new(f32::from(strength) / 100.0);
            self.fields = fields::fields(&rgba, wide, high, dark, strength);
            self.soft = fields::soft(&rgba, wide, high, dark, strength).map(|soft| {
                #[expect(clippy::cast_possible_truncation, reason = "384")]
                let side = wash::SIDE as u32;
                let pixels = Pixels::new();
                pixels.set(side, side, soft);
                pixels
            });
        }
        self.from.is_some()
    }

    /// How dark a picture has to be made.
    fn shade(&mut self, app: &App, file: &str, ink: Color, wanted: u8) -> f32 {
        let known = self.bright.as_ref().filter(|(of, _)| of == file);
        let bright = known.map(|(_, bright)| *bright).or_else(|| {
            let small = metrics::HEADER_COVER_COMPACT;
            let image = app.covers.song(file, small, app.scale.get());
            let (wide, high, rgba) = image.to_rgba()?;
            let (wide, high) = (usize::try_from(wide).ok()?, usize::try_from(high).ok()?);
            let bright = fields::brightest(&rgba, wide, high)?;
            self.bright = Some((file.to_owned(), bright));
            Some(bright)
        });
        // Until it is known, as if it were white.
        fields::shade(bright.unwrap_or(1.0), ink, f32::from(wanted) / 100.0)
    }
}

/// What lies behind the page in place of its colours at rest. Nothing if those are chosen, or if
/// there is nothing to make it of.
pub(crate) fn background(app: &App, t: &Theme) -> Option<El> {
    let stage = &app.now.settings.stage;
    let track = app.now.player.track.as_ref()?;
    let full = |key: String| {
        el().key(key)
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .inert()
            .a11y_hidden()
            .transition(motion::over(motion::SLOW_EFFECTS))
    };
    let mut drawn = app.scenery.drawn.borrow_mut();
    let chosen = app.backdrop();
    if chosen != Backdrop::Picture || stage.softness == 0 {
        drawn.softened = Softened::default();
    }
    match chosen {
        Backdrop::Quiet => None,
        Backdrop::Black => Some(full("backdrop black".to_owned()).fill(Color::BLACK)),
        Backdrop::Picture => {
            let file = stage.picture.as_ref()?;
            let layout = app.layout.get();
            let art = Art::own("", file)?;
            let large = layout.width.max(layout.height);
            let black = drawn.shade(app, &art.0, t.on_surface_variant, stage.shade);
            let (key, pixels) = if stage.softness == 0 {
                let picture = app.covers.once(&art.0, large, app.scale.get());
                (format!("backdrop {file}"), Some(picture.pixels().clone()))
            } else {
                match drawn.softened.follow(app, &art.0, stage.softness) {
                    Some(((of, softness), soft)) => {
                        (format!("backdrop {of} {softness}"), soft.clone())
                    }
                    None => (format!("backdrop {file} coming"), None),
                }
            };
            Some(
                full(key)
                    .fill(Color::BLACK)
                    .children(pixels.map(|pixels| {
                        el().absolute(0.0, 0.0)
                            .w_full()
                            .h_full()
                            .pixels_fit(&pixels, rune::SurfaceFit::Fill)
                    }))
                    .child(
                        el().absolute(0.0, 0.0)
                            .w_full()
                            .h_full()
                            .motion(motion::DEFAULT_EFFECTS)
                            .fill(Color::BLACK.alpha(black)),
                    ),
            )
        }
        Backdrop::Drift => {
            let art = track.art.as_ref()?;
            if !drawn.follow(app, art, t.dark) {
                return None;
            }
            let (from, _) = drawn.from.as_ref()?;
            let shader = ElementShader::new(&*DRIFT).texture(drawn.soft.as_ref()?);
            let is_dark = if t.dark { 1.0 } else { 0.0 };
            let rest = Live::new(0.0);
            let drift = app.scenery.drift.as_ref();
            let [way, swell] = drift.map_or([&rest, &rest], |drift| [&drift.way, &drift.swell]);
            Some(
                full(format!("drift {from} {}", t.dark))
                    .fill(t.surface)
                    .shader(shader.live_f32(way).live_f32(swell).uniform_f32(is_dark)),
            )
        }
        Backdrop::Cover => {
            let art = track.art.as_ref()?;
            if !drawn.follow(app, art, t.dark) {
                return None;
            }
            let (from, _) = drawn.from.as_ref()?;
            Some(
                full(format!("soft {from} {}", t.dark))
                    .pixels_fit(drawn.soft.as_ref()?, rune::SurfaceFit::Fill),
            )
        }
    }
}

impl App {
    /// How strong the colours behind the page are, in percent. The stage that is made of them has
    /// them half way nearer to vivid.
    fn vividness(&self) -> u8 {
        let chosen = self.now.settings.stage.strength.min(100);
        if self.full.is_some() && self.scene() == Scene::Flow {
            50 + chosen / 2
        } else {
            chosen
        }
    }

    /// The most common colour of the cover, held to what words can be read on, and the colour it is
    /// known by, as a light. A cover without one gives the accent of the window.
    pub(super) fn field(&self, art: Option<&Art>, dark: bool) -> [Color; 2] {
        let t = self.theme();
        let seed = self.background.borrow().seed();
        let light = seed.map_or(t, |seed| Theme::neutral(dark, false).with_cover(seed));
        let fields = art.and_then(|art| self.fields(art, dark));
        [fields.map_or(t.surface, |[first, ..]| first), light.accent]
    }

    /// The colours that wander behind the page, once the cover is there.
    pub(super) fn fields(&self, art: &Art, dark: bool) -> Option<[Color; FIELDS]> {
        let mut drawn = self.scenery.drawn.borrow_mut();
        let there = drawn.follow(self, art, dark);
        drawn.fields.filter(|_| there)
    }

    /// The cover as soft as it lies behind the page, once it is there.
    pub(super) fn softly(&self, art: &Art, dark: bool) -> Option<Pixels> {
        let mut drawn = self.scenery.drawn.borrow_mut();
        let there = drawn.follow(self, art, dark);
        drawn.soft.clone().filter(|_| there)
    }
}
