//! Pictures for the wall, computed. Colourful, with hard edges and fine lines, because that is
//! what a lens has to show.

use rune::Pixels;

/// Pixels per side: enough for a picture 256 points wide at scale 2.
const SIDE: u16 = 512;
/// Samples per side of a pixel that has an edge in it.
const FINE: u8 = 3;
/// How many different pictures there are.
pub(crate) const COUNT: usize = 12;

type Rgb = [f32; 3];

fn hex(v: u32) -> Rgb {
    let [_, r, g, b] = v.to_be_bytes();
    [r, g, b].map(|c| f32::from(c) / 255.0)
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    let ([ar, ag, ab], [br, bg, bb]) = (a, b);
    [ar + (br - ar) * t, ag + (bg - ag) * t, ab + (bb - ab) * t]
}

/// 1 inside, 0 outside. `d` is a distance in picture widths. Edges are smoothed later, for all
/// kinds of them alike.
fn inside(d: f32) -> f32 {
    if d < 0.0 { 1.0 } else { 0.0 }
}

fn disc(x: f32, y: f32, cx: f32, cy: f32, r: f32) -> f32 {
    inside((x - cx).hypot(y - cy) - r)
}

#[expect(clippy::many_single_char_names, reason = "coordinates and channels")]
fn colour(picture: usize, x: f32, y: f32) -> Rgb {
    let wave = |f: f32, p: f32| (x * f + p).sin();
    match picture {
        // A low sun in bands over water.
        0 => {
            let sky = mix(hex(0x00ff_5f6d), hex(0x00ff_c371), y * 1.5);
            let sun = disc(x, y, 0.5, 0.52, 0.27)
                * if y > 0.52 && (y * 24.0).fract() > 0.55 {
                    0.0
                } else {
                    1.0
                };
            let sea = mix(hex(0x002a_0845), hex(0x0064_41a5), (y - 0.62) * 3.0);
            mix(
                mix(sky, hex(0x00ff_f3c4), sun),
                sea,
                inside(0.68 - y) * (1.0 - sun * 0.6),
            )
        }
        // Nested arcs.
        1 => {
            let ring = (x.hypot(1.0 - y) * 7.0).floor();
            let palette = [
                0x000b_132b,
                0x001c_2541,
                0x003a_506b,
                0x005b_c0be,
                0x00f4_f1de,
                0x00f2_cc8f,
                0x00e0_7a5f,
                0x0081_b29a,
                0x003d_405b,
                0x00f4_f1de,
            ];
            let pick = palette
                .iter()
                .enumerate()
                .find(|(i, _)| f32::from(u8::try_from(*i).unwrap_or(0)) >= ring);
            hex(pick.map_or(0, |(_, c)| *c))
        }
        // Hills.
        2 => {
            let mut c = mix(hex(0x00fa_d0c4), hex(0x00ff_d1ff), y * 2.0);
            c = mix(c, hex(0x00ff_ffff), disc(x, y, 0.72, 0.24, 0.09));
            for (i, h) in [0x00a1_8cd1, 0x007b_6fc4, 0x004e_4a9a, 0x002b_2a60]
                .into_iter()
                .enumerate()
            {
                let i = f32::from(u8::try_from(i).unwrap_or(0));
                let top =
                    0.42 + i * 0.14 + 0.05 * wave(5.0 + i * 1.7, i * 2.1) + 0.02 * wave(17.0, i);
                c = mix(c, hex(h), inside(top - y));
            }
            c
        }
        // Checkers that shrink toward the middle.
        3 => {
            let (u, v) = (x - 0.5, y - 0.5);
            let r = u.hypot(v).max(0.02);
            let a = (v.atan2(u) * 16.0 / std::f32::consts::TAU).floor() + (r.ln() * 5.0).floor();
            if a.rem_euclid(2.0) < 1.0 {
                mix(hex(0x0000_f5a0), hex(0x0000_d9f5), y)
            } else {
                hex(0x0005_151c)
            }
        }
        // Three overlapping discs on cream.
        4 => {
            let mut c = hex(0x00fa_f3e0);
            for (cx, cy, h) in [
                (0.36, 0.38, 0x00ef_476f),
                (0.64, 0.42, 0x00ff_d166),
                (0.48, 0.66, 0x0011_8ab2),
            ] {
                let ink = hex(h);
                let [r, g, b] = c;
                let over = [r * ink[0], g * ink[1], b * ink[2]];
                c = mix(c, over, disc(x, y, cx, cy, 0.25));
            }
            c
        }
        // Slanted stripes in warm colours.
        5 => {
            let s = ((x + y * 0.6) * 9.0).rem_euclid(5.0);
            hex(if s < 1.0 {
                0x0026_4653
            } else if s < 2.0 {
                0x002a_9d8f
            } else if s < 3.0 {
                0x00e9_c46a
            } else if s < 4.0 {
                0x00f4_a261
            } else {
                0x00e7_6f51
            })
        }
        // Light through mist.
        6 => {
            let glow =
                |cx: f32, cy: f32, w: f32| (-((x - cx).powi(2) + (y - cy).powi(2)) / w).exp();
            let mut c = hex(0x000f_0c29);
            c = mix(c, hex(0x007f_00ff), glow(0.2, 0.2, 0.09));
            c = mix(c, hex(0x00e1_00ff), glow(0.8, 0.35, 0.07));
            c = mix(c, hex(0x0000_c6ff), glow(0.45, 0.85, 0.08));
            mix(c, hex(0x00ff_ffff), glow(0.62, 0.52, 0.006) * 0.9)
        }
        // A grid of dots that grow.
        7 => {
            let (u, v) = ((x * 12.0).fract() - 0.5, (y * 12.0).fract() - 0.5);
            let grow = 0.12 + 0.36 * ((x * 12.0).floor() + (y * 12.0).floor()) / 22.0;
            mix(
                hex(0x00ff_0054),
                hex(0x00ff_e5ec),
                inside((u.hypot(v) - grow) / 12.0),
            )
        }
        // Waves as lines.
        8 => {
            let line =
                (y * 22.0 + 1.6 * wave(9.0, 0.0) * (1.0 - (x - 0.5).abs() * 2.0)).rem_euclid(1.0);
            mix(
                hex(0x0008_141f),
                mix(hex(0x0064_dfdf), hex(0x00f8_fff4), y),
                inside(((line - 0.5).abs() - 0.17) / 22.0),
            )
        }
        // A quarter moon.
        9 => {
            let c = mix(hex(0x0013_39a4), hex(0x004c_c9f0), y);
            let moon = disc(x, y, 0.5, 0.46, 0.27) * (1.0 - disc(x, y, 0.62, 0.38, 0.24));
            mix(c, hex(0x00ff_e66d), moon)
        }
        // Blocks.
        10 => {
            let (i, j) = ((x * 4.0).floor(), (y * 4.0).floor());
            let pick = (i * 3.0 + j * 5.0 + (i * j).rem_euclid(3.0)).rem_euclid(5.0);
            hex(if pick < 1.0 {
                0x00f9_4144
            } else if pick < 2.0 {
                0x00f9_c74f
            } else if pick < 3.0 {
                0x0090_be6d
            } else if pick < 4.0 {
                0x0027_7da1
            } else {
                0x00f7_f7f2
            })
        }
        // A leaf green field with one red point.
        _ => {
            let rays = ((y - 0.95).atan2(x - 0.5) * 24.0).sin();
            let c = mix(
                hex(0x001b_4332),
                hex(0x0052_b788),
                inside(-rays * 0.01) * (1.0 - y * 0.6),
            );
            mix(c, hex(0x00ff_4d6d), disc(x, y, 0.5, 0.32, 0.13))
        }
    }
}

/// All pictures, once, at the start.
pub(crate) fn all() -> Vec<Pixels> {
    (0..COUNT)
        .map(|picture| paint(picture, [SIDE, SIDE]))
        .collect()
}

/// One picture, on as many threads as there are. What is wider than high shows more of the same.
pub(crate) fn paint(picture: usize, [width, height]: [u16; 2]) -> Pixels {
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let rows: Vec<u16> = (0..height).collect();
    let bands = rows.chunks(rows.len().div_ceil(threads).max(1));
    let rgba = std::thread::scope(|scope| {
        let bands: Vec<_> = bands
            .map(|band| scope.spawn(move || paint_rows(picture, [width, height], band)))
            .collect();
        bands
            .into_iter()
            .flat_map(|band| band.join().unwrap_or_default())
            .collect()
    });
    Pixels::from_rgba(u32::from(width), u32::from(height), rgba)
}

/// Every pixel gets one sample, at the corners, and those with an edge between their corners get
/// more. Few do, and that takes a fraction of the time. Plain loops: this has to be quick in a
/// build for debugging as well.
#[expect(
    clippy::many_single_char_names,
    reason = "corners, coordinates and channels"
)]
fn paint_rows(picture: usize, [width, height]: [u16; 2], rows: &[u16]) -> Vec<u8> {
    let scale = 1.0 / f32::from(height);
    let line = |row: f32| -> Vec<Rgb> {
        (0..=width)
            .map(|column| colour(picture, f32::from(column) * scale, row * scale))
            .collect()
    };
    let mut rgba = Vec::with_capacity(rows.len() * usize::from(width) * 4);
    let mut above = line(rows.first().copied().map_or(0.0, f32::from));
    for row in rows {
        let row = f32::from(*row);
        let below = line(row + 1.0);
        let mut column = 0.0;
        for (above, below) in above.windows(2).zip(below.windows(2)) {
            let ([a, b], [c, d]) = (above, below) else {
                continue;
            };
            let mut shown = *a;
            if differ(a, b) || differ(a, c) || differ(a, d) {
                shown = [0.0; 3];
                for v in 0..FINE {
                    let y = (row + (f32::from(v) + 0.5) / f32::from(FINE)) * scale;
                    for u in 0..FINE {
                        let x = (column + (f32::from(u) + 0.5) / f32::from(FINE)) * scale;
                        let [r, g, b] = colour(picture, x, y);
                        let [red, green, blue] = shown;
                        shown = [red + r, green + g, blue + b];
                    }
                }
                shown = shown.map(|v| v / f32::from(FINE).powi(2));
            }
            let [r, g, b] = shown;
            rgba.extend_from_slice(&[rune_byte(r), rune_byte(g), rune_byte(b), 255]);
            column += 1.0;
        }
        above = below;
    }
    rgba
}

fn differ([red, green, blue]: &Rgb, [r, g, b]: &Rgb) -> bool {
    (red - r).abs() + (green - g).abs() + (blue - b).abs() > 0.08
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to a byte"
)]
fn rune_byte(v: f32) -> u8 {
    (v * 255.0).round().clamp(0.0, 255.0) as u8
}
