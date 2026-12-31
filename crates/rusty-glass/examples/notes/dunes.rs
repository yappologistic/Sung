//! Dunes by day and by night, computed: broad shapes with soft light for a head of a page, and fine
//! ripples in the sand, by which one sees what a lens does.

use std::f32::consts::PI;

use rune::Pixels;

type Rgb = [f32; 3];

/// One line of dunes: where its crest is in picture heights, how far that swings, and how often and
/// where it begins to.
struct Ridge {
    top: f32,
    swing: f32,
    often: f32,
    start: f32,
    lit: Rgb,
    shade: Rgb,
}

struct Sky {
    /// From the top to the horizon.
    colours: [Rgb; 3],
    disc: Rgb,
    glow: Rgb,
    /// How strong the glow is far from the disc.
    wide: f32,
    radius: f32,
    stars: bool,
}

/// The middle of the sun, or the moon, in picture heights.
const SUN: [f32; 2] = [1.72, 0.27];

const fn hex(v: u32) -> Rgb {
    let [_, r, g, b] = v.to_be_bytes();
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0]
}

const DAY: Sky = Sky {
    colours: [hex(0x00f6_b89a), hex(0x00fc_d9b8), hex(0x00ff_f0dc)],
    disc: hex(0x00ff_faf0),
    glow: hex(0x00ff_f4dc),
    wide: 0.25,
    radius: 0.105,
    stars: false,
};

const NIGHT: Sky = Sky {
    colours: [hex(0x0008_0a1e), hex(0x0017_1a45), hex(0x0045_3066)],
    disc: hex(0x00fd_f1df),
    glow: hex(0x00c7_9ac0),
    wide: 0.10,
    radius: 0.085,
    stars: true,
};

/// Back to front.
fn ridges(night: bool) -> [Ridge; 4] {
    // Colours in light and in shade.
    let [first, second, third, last] = if night {
        [
            [0x006a_4a86, 0x0035_2c63],
            [0x007d_4a7c, 0x002c_2356],
            [0x008a_4a63, 0x0020_1a44],
            [0x007e_3d45, 0x0016_1230],
        ]
    } else {
        [
            [0x00f4_b79c, 0x00e0_a0a4],
            [0x00f0_9a72, 0x00c9_7a86],
            [0x00e6_7a4c, 0x00a4_566f],
            [0x00cf_5a36, 0x0076_375a],
        ]
    };
    let ridge = |[top, swing, often, start]: [f32; 4], colours: [u32; 2]| {
        let [lit, shade] = colours.map(hex);
        Ridge {
            top,
            swing,
            often,
            start,
            lit,
            shade,
        }
    };
    [
        ridge([0.44, 0.045, 2.30, 0.4], first),
        ridge([0.51, 0.070, 1.70, 2.6], second),
        ridge([0.62, 0.085, 1.45, 5.1], third),
        ridge([0.77, 0.080, 1.25, 1.2], last),
    ]
}

impl Ridge {
    /// Where the crest is at `x`. It is sharp at its heights and wide in its hollows.
    fn at(&self, x: f32) -> f32 {
        let wave = (x * self.often + self.start).sin();
        let sharp = 1.0 - 2.0 * (0.5 - 0.5 * wave).powf(0.72);
        let small = 0.28 * (x * self.often * 2.3 + self.start * 1.7).sin();
        self.top - self.swing * (sharp + small)
    }
}

fn mix([ar, ag, ab]: Rgb, [br, bg, bb]: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    [ar + (br - ar) * t, ag + (bg - ag) * t, ab + (bb - ab) * t]
}

fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A number from 0 to 1 for a place, the same in every run.
fn chance(x: f32, y: f32) -> f32 {
    ((x * 12.9898 + y * 78.233).sin() * 43_758.547).rem_euclid(1.0)
}

fn sky(sky: &Sky, x: f32, y: f32) -> Rgb {
    let [top, middle, foot] = sky.colours;
    let mut c = if y < 0.3 {
        mix(top, middle, y / 0.3)
    } else {
        mix(middle, foot, (y - 0.3) / 0.25)
    };
    let [sun_x, sun_y] = SUN;
    let away = (x - sun_x).hypot(y - sun_y);
    let near = away * away;
    let glow = 0.75 * (-near / 0.09).exp() + sky.wide * (-near / 0.5).exp();
    c = mix(c, sky.glow, glow);
    if sky.stars {
        // At most one in each square of a grid.
        let cell = 0.045;
        let (column, row) = ((x / cell).floor(), (y / cell).floor());
        if chance(column, row) > 0.62 {
            let star = (
                (column + 0.2 + 0.6 * chance(column + 91.0, row)) * cell,
                (row + 0.2 + 0.6 * chance(column, row + 57.0)) * cell,
            );
            let size = 0.0008 + 0.0016 * chance(column + 7.0, row + 3.0).powi(3);
            let off = (x - star.0).hypot(y - star.1);
            let bright = 1.0 - smooth(size * 0.5, size * 1.6, off);
            c = mix(c, [1.0, 0.95, 0.92], 0.9 * bright * (1.0 - y / 0.5));
        }
    }
    let edge = 0.0008;
    let disc = 1.0 - smooth(sky.radius - edge, sky.radius + edge, away);
    mix(c, sky.disc, disc)
}

/// The dune numbered `k` from the back, `down` below its crest.
fn sand(ridge: &Ridge, light: &Sky, k: f32, x: f32, down: f32) -> Rgb {
    let [_, _, haze] = light.colours;
    // The line between light and shade winds down from where the crest is highest.
    let bend = (down * 15.0 + k * 1.9).sin() - (k * 1.9).sin();
    let along = x + down * (1.5 - 0.1 * k) + 0.055 * bend * smooth(0.0, 0.12, down);
    let step = 0.004;
    let slope = (ridge.at(along + step) - ridge.at(along - step)) / (2.0 * step);
    let side = 0.35 - slope * 3.2 - down * 0.9;
    let lit = smooth(-0.12 - 1.2 * down, 0.32 + 1.2 * down, side);
    let mut c = mix(ridge.shade, ridge.lit, lit);

    let lines = down * (95.0 - 13.0 * k)
        + 0.9 * (x * 7.0 + k * 2.0).sin()
        + 0.5 * (x * 17.0 + down * 20.0).sin();
    let height = (0.019 + 0.014 * k) * smooth(0.0, 0.05, down) * (0.35 + 0.65 * lit);
    let ripple = 1.0 + height * (lines * PI).sin();
    c = c.map(|v| v * ripple);

    let crest = 1.0 - smooth(0.0, 0.008 + 0.002 * k, down);
    c = mix(c, light.glow, 0.5 * crest * (0.25 + 0.75 * lit));
    // What is far away goes over into the air.
    let far = (0.34 - 0.07 * k).max(0.0);
    mix(c, haze, far * smooth(0.0, 0.22, down))
}

fn colour(light: &Sky, ridges: &[Ridge], x: f32, y: f32) -> Rgb {
    let mut c = sky(light, x, y);
    let mut k = 0.0;
    for ridge in ridges {
        let down = y - ridge.at(x);
        if down > -0.001 {
            let own = sand(ridge, light, k, x, down.max(0.0));
            c = mix(c, own, smooth(-0.0008, 0.0008, down));
        }
        k += 1.0;
    }
    c
}

/// The picture in this many pixels, on as many threads as there are.
pub(crate) fn picture(night: bool, [width, height]: [u16; 2]) -> Pixels {
    let light = if night { &NIGHT } else { &DAY };
    let ridges = &ridges(night);
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let rows: Vec<u16> = (0..height).collect();
    let bands = rows.chunks(rows.len().div_ceil(threads).max(1));
    let rgba = std::thread::scope(|scope| {
        let paint = |band: &[u16]| {
            let mut rgba = Vec::with_capacity(band.len() * usize::from(width) * 4);
            for row in band {
                for column in 0..width {
                    let (x, y) = (f32::from(column) + 0.5, f32::from(*row) + 0.5);
                    let scale = 1.0 / f32::from(height);
                    let c = colour(light, ridges, x * scale, y * scale);
                    // Noise of one step hides that a wide sky has few of them.
                    rgba.extend(c.map(|v| byte(v, chance(x + v, y))));
                    rgba.push(255);
                }
            }
            rgba
        };
        let bands: Vec<_> = bands.map(|band| scope.spawn(move || paint(band))).collect();
        bands
            .into_iter()
            .flat_map(|band| band.join().unwrap_or_default())
            .collect()
    });
    Pixels::from_rgba(u32::from(width), u32::from(height), rgba)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to a byte"
)]
fn byte(v: f32, noise: f32) -> u8 {
    (v * 255.0 + noise).clamp(0.0, 255.0) as u8
}
