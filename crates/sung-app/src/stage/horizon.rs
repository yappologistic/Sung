//! The sound as a landscape at dusk: ridges that rise with the music and travel away to the
//! horizon, where the cover is the sun.
//!
//! Each ridge is the spectrum of one moment, and the newest is at the feet of whoever looks. The
//! low notes are in the middle, the high ones at the sides, and the same on both.

use std::sync::LazyLock;

use rune::{Color, El, ElementShader, Live, Pixels, ShaderSpec, SurfaceFit, col, el};
use sung_model::{BANDS, Scene, Track};
use sung_theme::{Theme, metrics, motion, shape, space, type_scale};
use sung_ui::line;

use super::tints::{Shades, mix};
use super::{Place, beat, ease, flying};
use crate::App;
use crate::layout::Layout;
use crate::ring::Pose;

static HORIZON: LazyLock<ShaderSpec> =
    LazyLock::new(|| ShaderSpec::new(include_str!("horizon.wgsl")));

/// What draws it.
pub(super) fn shader() -> ShaderSpec {
    HORIZON.clone()
}

/// How many moments are kept: a power of two, more than the ridges there are.
const ROWS: usize = 64;
/// Ridges in a second.
const PACE: f32 = 9.0;
/// How long the land takes to set out and to stand still, in seconds.
const EASES: f32 = 0.5;
/// The sky's share of the height.
const SKY: f32 = 0.52;
/// The side of the sun, at most, and as shares of the room.
const SUN: [f32; 3] = [340.0, 0.36, 0.42];

/// How far the middle of the sun is above the horizon, in shares of its side.
const SET: f32 = 0.24;
/// How long the land melts where the words stand beside it, as a share of the window.
const MELTS: f32 = 0.16;

/// Where the title and the artist end, from the top.
fn title_ends() -> f32 {
    metrics::HEADER
        + space::S
        + type_scale::TITLE_LARGE.line_height
        + type_scale::BODY_LARGE.line_height
}

/// The land.
pub(super) struct Horizon {
    /// The moments, one row of bands each, as the picture has them.
    heights: Vec<u8>,
    pixels: Pixels,
    /// The row of the newest ridge.
    row: usize,
    /// How far that has gone, in ridges, and how fast it goes.
    went: f32,
    pace: f32,
    /// The bands now, each on its spring.
    bands: [Pose; BANDS],
    beat: Pose,
    live: [Live<f32>; 3],
}

impl Default for Horizon {
    fn default() -> Self {
        let mut land = Self {
            heights: vec![0; ROWS * BANDS * 4],
            pixels: Pixels::new(),
            row: 0,
            went: 0.0,
            pace: 0.0,
            bands: [Pose::default(); BANDS],
            beat: Pose::default(),
            live: [0.0; 3].map(Live::new),
        };
        for pixel in land.heights.as_chunks_mut::<4>().0 {
            pixel[3] = u8::MAX;
        }
        land.show();
        land
    }
}

impl Horizon {
    /// Goes on. Returns whether it still moves. Without `bands` nothing plays: the land stays as it
    /// is and the sun rests.
    pub(super) fn go(&mut self, bands: Option<&[f32; BANDS]>, seconds: f32, still: bool) -> bool {
        if still {
            return false;
        }
        let plays = bands.is_some();
        self.pace = ease(self.pace, f32::from(u8::from(plays)), seconds, EASES);
        let mut moves = self.beat.go(motion::DEFAULT_EFFECTS, beat(bands), seconds);
        if let Some(bands) = bands {
            for (now, band) in self.bands.iter_mut().zip(bands) {
                let to = if band.is_finite() {
                    band.clamp(0.0, 1.0)
                } else {
                    0.0
                };
                now.go(motion::DEFAULT_EFFECTS, to, seconds);
            }
        }
        self.went += self.pace * PACE * seconds;
        while self.went >= 1.0 {
            self.went -= 1.0;
            self.row = (self.row + 1) % ROWS;
        }
        if plays {
            // The newest ridge is still being made while it comes in.
            self.write();
            self.show();
        }
        moves |= plays || self.pace > 0.0;
        #[expect(clippy::cast_precision_loss, reason = "64 rows")]
        let row = self.row as f32;
        let [went, at, swell] = &self.live;
        went.set(self.went);
        at.set(row);
        swell.set(self.beat.at);
        moves
    }

    fn write(&mut self) {
        let rows = self.heights.as_chunks_mut::<4>().0;
        let from = self.row * BANDS;
        for (pixel, band) in rows.iter_mut().skip(from).zip(&self.bands) {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "within a byte"
            )]
            let high = (band.at.clamp(0.0, 1.0) * 255.0).round() as u8;
            *pixel = [high, high, high, u8::MAX];
        }
    }

    fn show(&self) {
        #[expect(clippy::cast_possible_truncation, reason = "36 and 64")]
        let (wide, high) = (BANDS as u32, ROWS as u32);
        self.pixels.set(wide, high, self.heights.clone());
    }
}

/// Where the horizon is, from the top.
fn line_at(layout: &Layout) -> f32 {
    (layout.height * SKY).round()
}

/// The sun, whose lower third has set.
pub(super) fn place(layout: &Layout, [wide, _]: [f32; 2]) -> Place {
    let line = line_at(layout);
    let [most, of_wide, of_high] = SUN;
    // Whatever the window is, the title stands clear of it.
    let clear = (line - title_ends() - space::L) / (0.5 + SET);
    let side = most.min(wide * of_wide).min(layout.height * of_high);
    let side = side.min(clear).max(metrics::TARGET).round();
    Place {
        x: (wide * 0.5).round(),
        y: (line - side * SET).round(),
        side,
    }
}

/// The land under its sky, and the title in it.
pub(super) fn view(app: &App, t: &Theme, track: &Track) -> El {
    let layout = app.layout.get();
    // Told by this very window: what the pictures follow is told a moment later.
    let beside = super::beside(&layout, app.full);
    let place = super::place(Scene::Horizon, &layout, beside);
    let line_at = line_at(&layout);
    let half = place.side * 0.5;
    let sun = || flying(app, track, place.side, shape::full(place.side));
    let shades = app.tints(Scene::Horizon, track.art.as_ref(), t.dark);
    let still = Horizon::default;
    let kept;
    let land = if let Some(land) = app.scenery.horizon.as_deref() {
        land
    } else {
        kept = still();
        &kept
    };
    let stand = app.scenery.stand.lives();
    let [went, row, swell] = &land.live;
    let mut shader = ElementShader::new(&*HORIZON)
        .hide_while_compiling()
        .uniform_f32(line_at)
        .live_f32(&stand[0])
        .live_f32(&stand[1])
        .uniform_f32(half)
        .live_f32(went)
        .live_f32(row)
        .live_f32(swell)
        .uniform_f32(if t.dark { 1.0 } else { 0.0 });
    for shade in &shades {
        shader = shader.live_color(shade);
    }
    let shader = shader
        .uniform_f32(title_ends())
        .texture_fit(&land.pixels, SurfaceFit::Stretch);
    let travels = app.travels();
    let picture = el()
        .absolute(0.0, 0.0)
        .size(layout.width, layout.height)
        .a11y_hidden()
        // Its own cover takes the haze and the light of the sky, once the one that flew is there.
        .children((!travels).then(|| {
            el().absolute(place.x - half, place.y - half)
                .frame_motion(motion::DEFAULT_SPATIAL)
                .child(
                    crate::parts::song_cover(
                        app,
                        track.art.as_ref(),
                        place.side,
                        crate::parts::Slot::Page,
                    )
                    .round()
                    .build(),
                )
        }))
        .shader(shader);
    let picture = super::melt(picture, &layout, beside, MELTS);
    let picture = (!app.scenery.plain.get()).then_some(picture);
    let flying = el()
        .absolute(place.x - half, place.y - half)
        .size(place.side, place.side)
        .frame_motion(motion::DEFAULT_SPATIAL)
        .opacity(if travels || app.scenery.plain.get() {
            1.0
        } else {
            0.0
        })
        .child(sun());
    let words = col()
        .key(format!("horizon words {}", track.id.0))
        .transition(motion::through())
        .absolute(space::HUGE, metrics::HEADER + space::S)
        .w(layout.width - 2.0 * space::HUGE - beside)
        .items_center()
        .child(line(&*track.title, type_scale::TITLE_LARGE, t.on_surface))
        .child(line(
            track.artist_line(),
            type_scale::BODY_LARGE,
            t.on_surface_variant,
        ));
    el().w_full()
        .h_full()
        .children(picture)
        .child(flying)
        .child(words)
}

/// The sky above, the sky at the horizon, the light and the ground: the colour of the cover from
/// dusk to dark, or on a light window from morning to noon.
pub(super) fn shades(dark: bool, ground: Color, light: Color) -> Shades {
    if dark {
        [
            mix(ground, Color::BLACK, 0.72),
            mix(ground, light, 0.10),
            light,
            mix(ground, Color::BLACK, 0.86),
        ]
    } else {
        [
            mix(ground, Color::WHITE, 0.35),
            mix(ground, Color::WHITE, 0.55),
            light,
            mix(ground, Color::WHITE, 0.45),
        ]
    }
}
