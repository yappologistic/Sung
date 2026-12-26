//! A picture like a photograph, computed: branches, feathered leaves and berries before a sky out
//! of focus. Flat shapes hide what a lens does. Fine detail shows it.

use std::f32::consts::TAU;

use rune::Pixels;

const WIDTH: u16 = 1344;
const HEIGHT: u16 = 840;

type Rgb = [f32; 3];
type Point = [f32; 2];

const BARK: Rgb = [0.17, 0.13, 0.14];
const STEM: Rgb = [0.42, 0.40, 0.26];
const LEAF: Rgb = [0.84, 0.83, 0.62];
const BERRY: Rgb = [0.62, 0.38, 0.10];

/// Numbers from 0 to 1, the same in every run.
struct Dice(u32);

impl Dice {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        f32::from(u16::try_from(self.0 >> 16).unwrap_or(0)) / 65535.0
    }

    /// Between `-by` and `by`.
    fn off(&mut self, by: f32) -> f32 {
        (self.next() * 2.0 - 1.0) * by
    }
}

fn along([x, y]: Point, angle: f32, length: f32) -> Point {
    [x + angle.cos() * length, y + angle.sin() * length]
}

struct Canvas(Vec<Rgb>);

impl Canvas {
    fn sky() -> Self {
        let mut all = Vec::with_capacity(usize::from(WIDTH) * usize::from(HEIGHT));
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let (u, v) = (
                    f32::from(x) / f32::from(WIDTH),
                    f32::from(y) / f32::from(HEIGHT),
                );
                let haze = 0.5 + 0.5 * (u * 4.1 + (v * 3.3).sin()).sin();
                all.push([
                    0.33 + 0.20 * haze * (1.0 - v) + 0.10 * v,
                    0.48 + 0.08 * haze - 0.05 * v,
                    0.58 + 0.07 * (1.0 - v) - 0.10 * haze * v,
                ]);
            }
        }
        Self(all)
    }

    /// Lays `ink` where `cover` says so, within `reach` of the box around two points.
    fn lay(&mut self, a: Point, b: Point, reach: f32, ink: Rgb, cover: impl Fn(Point) -> f32) {
        let low = [a[0].min(b[0]) - reach, a[1].min(b[1]) - reach];
        let high = [a[0].max(b[0]) + reach, a[1].max(b[1]) + reach];
        let within = |v: u16, low: f32, high: f32| (low..=high).contains(&f32::from(v));
        for (y, line) in (0..HEIGHT).zip(self.0.chunks_exact_mut(usize::from(WIDTH))) {
            if !within(y, low[1], high[1]) {
                continue;
            }
            for (x, pixel) in (0..WIDTH).zip(line) {
                if !within(x, low[0], high[0]) {
                    continue;
                }
                let share = cover([f32::from(x), f32::from(y)]).clamp(0.0, 1.0);
                for (value, ink) in pixel.iter_mut().zip(ink) {
                    *value += (ink - *value) * share;
                }
            }
        }
    }

    /// A line that gets thinner from `a` to `b`, lit from above.
    fn stroke(&mut self, a: Point, b: Point, [thick, thin]: [f32; 2], ink: Rgb) {
        let way = [b[0] - a[0], b[1] - a[1]];
        let square = (way[0] * way[0] + way[1] * way[1]).max(1e-3);
        let near = move |p: Point, lift: f32| {
            let from = [p[0] - a[0], p[1] - a[1] + lift];
            let t = ((from[0] * way[0] + from[1] * way[1]) / square).clamp(0.0, 1.0);
            let radius = thick + (thin - thick) * t;
            (
                (from[0] - way[0] * t).hypot(from[1] - way[1] * t) - radius,
                radius,
            )
        };
        self.lay(a, b, thick + 2.0, ink, |p| 0.5 - near(p, 0.0).0);
        if thick > 3.0 {
            self.lay(a, b, thick + 2.0, ink.map(|v| v * 1.9 + 0.08), |p| {
                let (d, radius) = near(p, thick * 0.45);
                (0.5 - d - radius * 0.62) * 0.55
            });
        }
    }

    fn disc(&mut self, centre: Point, radius: f32, soft: f32, ink: Rgb, share: f32) {
        self.lay(centre, centre, radius + soft, ink, |p| {
            let d = (p[0] - centre[0]).hypot(p[1] - centre[1]) - radius;
            (0.5 - d / soft).clamp(0.0, 1.0) * share
        });
    }

    /// A stem with leaflets on both sides.
    fn feather(&mut self, at: Point, angle: f32, length: f32, dice: &mut Dice) {
        let mut spot = at;
        let mut turn = angle;
        for step in 0..26_u8 {
            let t = f32::from(step) / 26.0;
            let next = along(spot, turn, length / 26.0);
            self.stroke(spot, next, [1.5, 1.2], STEM);
            let size = length * 0.24 * (t * 2.6 + 0.5).sin().max(0.12);
            for side in [-1.0, 1.0] {
                let to = turn + side * (1.05 + dice.off(0.08));
                let shine = 0.72 + 0.34 * dice.next();
                self.stroke(
                    next,
                    along(next, to, size),
                    [1.9, 0.6],
                    LEAF.map(|v| v * shine),
                );
            }
            spot = next;
            turn += 0.02;
        }
    }

    fn berry(&mut self, at: Point, radius: f32) {
        self.disc(at, radius, 1.5, BERRY.map(|v| v * 0.62), 1.0);
        let lit = [at[0] - radius * 0.22, at[1] - radius * 0.25];
        self.disc(
            lit,
            radius * 0.55,
            radius * 0.7,
            BERRY.map(|v| v * 1.4),
            0.9,
        );
        let spark = [at[0] - radius * 0.38, at[1] - radius * 0.42];
        self.disc(spark, radius * 0.13, 1.5, [1.0, 0.98, 0.9], 0.95);
    }

    fn branch(&mut self, at: Point, angle: f32, thick: f32, dice: &mut Dice) {
        let (mut spot, mut turn, mut thick) = (at, angle, thick);
        // Each piece is thinner than the last, so it ends.
        while thick > 1.6 {
            let next = along(spot, turn, 26.0 + thick * 3.2);
            self.stroke(spot, next, [thick, thick * 0.9], BARK);
            let side = if dice.next() > 0.5 { 1.0 } else { -1.0 };
            let grows = dice.next();
            if grows < 0.5 {
                self.branch(
                    next,
                    turn + side * (0.55 + dice.off(0.25)),
                    thick * 0.55,
                    dice,
                );
            } else if grows < 0.75 {
                // A thorn.
                let tip = along(next, turn + side * 1.2, 9.0 + thick * 2.0);
                self.stroke(next, tip, [thick * 0.4, 0.5], BARK);
            } else if grows < 0.9 {
                let hang = along(next, turn + side * 1.1, 24.0 + dice.next() * 20.0);
                self.stroke(next, hang, [1.6, 1.2], STEM);
                self.berry(hang, 11.0 + dice.next() * 8.0);
            }
            spot = next;
            turn += dice.off(0.24);
            thick *= 0.9;
        }
    }
}

/// The picture.
pub(crate) fn picture() -> Pixels {
    let mut dice = Dice(0x2b99_2ddf);
    let mut canvas = Canvas::sky();
    let (width, height) = (f32::from(WIDTH), f32::from(HEIGHT));
    for _ in 0..26 {
        let at = [dice.next() * width, dice.next() * height];
        let tone = if dice.next() > 0.45 {
            [0.20, 0.24, 0.20]
        } else {
            [0.86, 0.80, 0.58]
        };
        canvas.disc(at, 18.0 + dice.next() * 34.0, 40.0, tone, 0.42);
    }
    for _ in 0..13 {
        let at = [dice.next() * width, dice.next() * height];
        canvas.feather(
            at,
            dice.next() * TAU,
            130.0 + dice.next() * 120.0,
            &mut dice,
        );
    }
    for (x, y, angle, thick) in [
        (0.0, 0.36, 0.22, 13.0),
        (0.30, 0.0, 0.85, 17.0),
        (1.0, 0.62, 3.45, 15.0),
        (0.12, 1.0, -0.95, 11.0),
        (0.74, 1.0, -1.9, 12.0),
        (0.86, 0.0, 2.1, 10.0),
    ] {
        canvas.branch([x * width, y * height], angle, thick, &mut dice);
    }
    for _ in 0..7 {
        let at = [dice.next() * width, dice.next() * height];
        canvas.feather(at, dice.next() * TAU, 110.0 + dice.next() * 90.0, &mut dice);
    }
    let rgba = canvas
        .0
        .into_iter()
        .flat_map(|[r, g, b]| [byte(r), byte(g), byte(b), 255])
        .collect();
    Pixels::from_rgba(u32::from(WIDTH), u32::from(HEIGHT), rgba)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to a byte"
)]
fn byte(v: f32) -> u8 {
    (v * 255.0).round().clamp(0.0, 255.0) as u8
}
