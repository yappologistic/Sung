//! Glass for a window that has no graphics card yet.
//!
//! Rune can open a window before it has a device, and paints the first frames itself. With glass
//! that it could not paint it would wait: for the driver, the device and every pipeline, which with
//! a cold driver cache takes seconds. So glass is painted here as well, as it looks over a page that
//! has little to bend: everything but the lens and the blur, over the picture as it lies there. A test holds that over a plain page nobody can
//! tell this picture from the one the card draws a moment later.
//!
//! The formulas are those of `glass.wgsl`, where they are explained. Everything is in encoded
//! values, which is what such a window is made of.

use std::ops::Range;

use rune::compose::CpuEffectSite;

use crate::colour::{self, Encoded};
use crate::render::{BLEED, Draw, Shape, Style};
use crate::shape::{self, Body, Field};

const WEIGHTS: Encoded = [0.2126, 0.7152, 0.0722];
/// Toward the light, above and to the left.
const LIGHT: [f32; 2] = [-0.552_4, -0.833_6];

fn grey(e: Encoded) -> f32 {
    e.iter().zip(WEIGHTS).map(|(v, w)| v * w).sum()
}

fn smoothstep(from: f32, to: f32, v: f32) -> f32 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn body(shape: &Shape) -> Body {
    let [x, y, w, h] = shape.rect;
    Body {
        centre: [x, y],
        half: [w, h],
        radii: shape.radii,
        reach: shape.fx[0],
    }
}

/// Paints the group at `site`.
pub(crate) fn paint(site: &mut CpuEffectSite<'_>, draw: &Draw) {
    let Some(backdrop) = site.backdrop else {
        return;
    };
    let bodies: Vec<Body> = draw.shapes.iter().map(body).collect();
    let mut light = Light::default();
    let mut memo = Memo::default();
    let [left, top, width, height] = site.scissor;
    let [across, down] = around(&bodies, BLEED * site.scale);
    for y in within(down, site.origin[1], top..top + height) {
        for x in within(across, site.origin[0], left..left + width) {
            let p = [centre(x) + site.origin[0], centre(y) + site.origin[1]];
            let Some((field, shape, own)) = nearest(p, &bodies, &draw.shapes, site.scale) else {
                continue;
            };
            if field.distance > BLEED * site.scale {
                continue;
            }
            let clip = site.clip_alpha(p);
            let Some([r, g, b, there]) = backdrop.get_premul_rgba(x, y).filter(|_| clip > 0.0)
            else {
                continue;
            };
            // Glass shows what is behind it, and where nothing is it is not to be seen.
            if there <= 0.0 {
                continue;
            }
            let under = [r, g, b].map(|v| v / there);
            let mut mix = || {
                pixel(
                    light.of(under),
                    p,
                    (field, &shape),
                    (&bodies, &draw.shapes),
                    (draw.style, site.scale),
                )
            };
            // Within a piece, clear of its edge, the place itself has no part in it.
            let paint = match own.filter(|_| field.distance <= -0.5) {
                Some(piece) => memo.of((under, field, piece), mix),
                None => mix(),
            };
            site.target
                .blend_over_rgba(x, y, paint.map(|v| v * clip * there));
        }
    }
}

/// From where to where the pieces go, across and down, with as much around them. A piece that joins
/// another fills the notch between them and nothing beyond their box.
fn around(bodies: &[Body], more: f32) -> [(f32, f32); 2] {
    let side = |place: fn([f32; 2]) -> f32| {
        bodies
            .iter()
            .fold((f32::MAX, f32::MIN), |(from, to), body| {
                let (at, far) = (place(body.centre), place(body.half) + more);
                (from.min(at - far), to.max(at + far))
            })
    };
    [side(|[x, _]| x), side(|[_, y]| y)]
}

/// Those of `pixels` that lie between two places. The first pixel is at `origin`.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a place before the first pixel becomes the first, one far behind the last the last"
)]
fn within((from, to): (f32, f32), origin: f32, pixels: Range<u32>) -> Range<u32> {
    let first = (from - origin).floor() as u32;
    let last = (to - origin).ceil() as u32;
    first.max(pixels.start)..last.min(pixels.end)
}

/// The colour of the last pixel and its luminance. Neighbours are often of one colour, and the
/// luminance is what costs most of all here.
#[derive(Default)]
struct Light {
    colour: Encoded,
    luminance: f32,
}

impl Light {
    fn of(&mut self, colour: Encoded) -> (Encoded, f32) {
        if self.colour.map(f32::to_bits) != colour.map(f32::to_bits) {
            *self = Self {
                colour,
                luminance: colour::luminance(colour),
            };
        }
        (self.colour, self.luminance)
    }
}

/// The pixels that were mixed last, by what they were mixed from. A page is mostly of one colour,
/// and along a straight edge the distance to it stays the same, so nearly all of a bar or a list is
/// the same few hundred pixels again. Mixing one takes about as long as thirty look-ups, and the
/// first frame of a window waits for all of them.
struct Memo(Vec<([u32; 7], [f32; 4])>);

/// How many are kept. A power of two.
const KEPT: usize = 1024;

impl Default for Memo {
    fn default() -> Self {
        // No distance is this one, so none of them is found.
        Self(vec![([f32::NAN.to_bits(); 7], [0.0; 4]); KEPT])
    }
}

impl Memo {
    /// What `mix` makes of this colour, at this place in the piece with this number.
    fn of(
        &mut self,
        (under, field, piece): (Encoded, Field, u32),
        mix: impl FnOnce() -> [f32; 4],
    ) -> [f32; 4] {
        let [red, green, blue] = under.map(f32::to_bits);
        let [across, down] = field.normal.map(f32::to_bits);
        let distance = field.distance.to_bits();
        let key = [red, green, blue, distance, across, down, piece];
        let hash = key.iter().fold(0_u32, |hash, part| {
            (hash.rotate_left(5) ^ part).wrapping_mul(0x9e37_79b9)
        });
        // The upper bits are the ones that depend on all parts.
        let Some(slot) = self.0.get_mut((hash >> 16) as usize % KEPT) else {
            return mix();
        };
        if slot.0 != key {
            *slot = (key, mix());
        }
        slot.1
    }
}

/// The outline at `p`, and the material there: that of the nearest piece, whose number is given as
/// well, or of all if another is close or lies over it. `k` is the scale.
fn nearest(
    p: [f32; 2],
    bodies: &[Body],
    shapes: &[Shape],
    k: f32,
) -> Option<(Field, Shape, Option<u32>)> {
    let mut found: Option<(Field, &Shape, u32)> = None;
    let mut second = f32::MAX;
    let mut reach = 0.0_f32;
    for ((body, shape), number) in bodies.iter().zip(shapes).zip(0..) {
        let field = body.field(p);
        reach = reach.max(body.reach);
        match found {
            Some((first, ..)) if first.distance <= field.distance => {
                second = second.min(field.distance);
            }
            _ => {
                second = found.map_or(second, |(first, ..)| first.distance);
                found = Some((field, shape, number));
            }
        }
    }
    let (first, shape, number) = found?;
    let joins = reach >= 0.5 && second - first.distance < reach;
    let field = if joins {
        shape::union(p, bodies)?
    } else {
        first
    };
    // Farther away than this no other piece has a share in it.
    let alone = second - first.distance.max(0.0) > 1.5 * RAMP * k;
    let shape = if alone {
        *shape
    } else {
        matter(p, bodies, shapes, k)
    };
    Some((field, shape, alone.then_some(number)))
}

/// Points over which the material of one piece goes over into that of another, at most.
const RAMP: f32 = 10.0;

/// The material at `p`, as `matter` in the shader has it: pieces are painted back to front, and an
/// upper one covers what lies under it. A message that goes back behind a bar is not seen in it.
fn matter(p: [f32; 2], bodies: &[Body], shapes: &[Shape], k: f32) -> Shape {
    let away = |i: usize| bodies.get(i).map_or(f32::MAX, |b| b.field(p).distance);
    let (mut lead, mut next) = ((f32::MAX, 0), (f32::MAX, 0));
    for i in 0..bodies.len() {
        let far = away(i);
        if far < lead.0 {
            (lead, next) = ((far, i), lead);
        } else if far < next.0 {
            next = (far, i);
        }
    }
    let mut all = Shape::default();
    for (i, shape) in shapes.iter().enumerate() {
        let rival = if i == lead.1 { next } else { lead };
        let theirs = shapes.get(rival.1).map_or(0.0, |s| s.fx[0]);
        let ramp = (shape.fx[0].max(theirs) * 0.4)
            .min(2.0 * RAMP * k)
            .max(0.75)
            * 0.5;
        // The larger of the rival's distance and 0, without the corner where they are equal.
        let ahead = away(i) - f32::midpoint(rival.0, rival.0.hypot(ramp));
        // The lowest lies under all others.
        let share = if i == 0 {
            1.0
        } else {
            1.0 - smoothstep(-ramp, ramp, ahead)
        };
        let mix = |mut all: [f32; 4], own: [f32; 4]| {
            for (v, own) in all.iter_mut().zip(own) {
                *v = lerp(*v, own, share);
            }
            all
        };
        let half = shape.rect[2].min(shape.rect[3]);
        let round = shape.radii.iter().fold(half, |least, r| least.min(*r));
        all = Shape {
            rect: mix(all.rect, [shape.rect[0], shape.rect[1], half, half]),
            radii: mix(all.radii, [round; 4]),
            tone: mix(all.tone, shape.tone),
            ink: mix(all.ink, shape.ink),
            fx: mix(all.fx, shape.fx),
            touch: mix(all.touch, shape.touch),
            more: mix(all.more, shape.more),
        };
    }
    all
}

/// Points by which a piece may be farther away than the nearest one and still have a say in the
/// shadow, `NEAR` in the shader.
const NEAR: f32 = 10.0;

/// Premultiplied colour to lay over `under`.
#[expect(clippy::many_single_char_names, reason = "the names of the formula")]
fn pixel(
    (under, bright): (Encoded, f32),
    p: [f32; 2],
    (field, shape): (Field, &Shape),
    (bodies, shapes): (&[Body], &[Shape]),
    (style, k): (Style, f32),
) -> [f32; 4] {
    let presence = shape.fx[1];
    let cover = (0.5 - field.distance).clamp(0.0, 1.0);
    let mut shade = 0.0;
    if cover < 1.0 {
        let (cast, high) = caster(p, bodies, shapes, k);
        let down = lerp(5.0, 8.0, high) * k;
        let below = bodies
            .iter()
            .map(|body| body.field([p[0], p[1] - down]).distance)
            .fold(f32::MAX, f32::min);
        let bleed = BLEED * k;
        shade = lerp(0.15, 0.20, high) / (1.0 + (below / (lerp(4.6, 7.0, high) * k)).exp())
            + 0.10 * (-field.distance.max(0.0) / (1.3 * k)).exp();
        shade *= cast * style.shadow * lerp(1.7, 1.0, bright.sqrt());
        shade *= 1.0 - smoothstep(bleed * 0.6, bleed, field.distance);
    }
    if cover <= 0.0 {
        return [0.0, 0.0, 0.0, shade];
    }
    let [r, g, b] = glass(under, bright, field, shape, (style, k));
    let alpha = cover * smoothstep(0.0, 0.3, presence);
    [
        r * alpha,
        g * alpha,
        b * alpha,
        alpha + (1.0 - alpha) * shade,
    ]
}

/// How strong a shadow falls at `p`, and how high the piece lies that casts it: of the pieces that
/// are about as near.
fn caster(p: [f32; 2], bodies: &[Body], shapes: &[Shape], k: f32) -> (f32, f32) {
    let away = |body: &Body| body.field(p).distance;
    let least = bodies.iter().map(away).fold(f32::MAX, f32::min);
    let mut found = (0.0_f32, 0.0_f32);
    for (body, shape) in bodies.iter().zip(shapes) {
        let near = (1.0 - (away(body) - least) / (NEAR * k)).clamp(0.0, 1.0);
        let half = shape.rect[2].min(shape.rect[3]);
        found.0 = found.0.max(near * shape.fx[1]);
        found.1 = found.1.max(near * smoothstep(40.0, 68.0, half / k));
    }
    found
}

/// Colour of the material over `under`.
fn glass(
    under: Encoded,
    bright: f32,
    field: Field,
    shape: &Shape,
    (style, k): (Style, f32),
) -> Encoded {
    let [tr, tg, tb, density] = shape.tone;
    let [ir, ig, ib, lift] = shape.ink;
    let [_, presence, _, clear] = shape.fx;
    let [side, rim, _, pool] = shape.more;
    let chroma = shape.touch[3];
    let (tone, liquid) = ([tr, tg, tb], style.liquid.min(1.0));
    let inside = (-field.distance).max(0.0);
    let half = shape.rect[2].min(shape.rect[3]);
    let depth = shoulder(half, shape.radii, style.liquid, k);
    let pale = grey(tone);
    let drowned = bright * (1.0 - pale);
    let against = drowned.max((1.0 - bright) * pale);

    let level = grey(under);
    let mut e = strengthen(under, level, lerp(1.0, chroma, presence), liquid);
    let dim = 1.0 - 0.36 * clear * smoothstep(0.3, 1.0, level);
    let beyond = (style.liquid - 1.0).max(0.0);
    let brim = (1.0 - inside / (depth * (1.0 - 0.3 * liquid - 0.1 * beyond))).clamp(0.0, 1.0);
    let open = 1.0
        - lerp(0.34, 0.5, liquid)
            * brim
            * brim
            * style.lens
            * (1.0 - clear)
            * (1.0 - lerp(0.6, 0.92, liquid) * against);
    let pool = pool * (smoothstep(0.0, 0.6, inside / half) + 2.4 * against.powi(4));
    let before = e.map(|v| v * dim);
    e = squeeze(before, side, lift * open * presence, liquid);
    e = amber(e, before, side, liquid);
    e = colour::mix(e, tone, (density + pool).min(1.0) * open * presence);

    let [nx, ny] = field.normal;
    let facing = (nx * LIGHT[0] + ny * LIGHT[1]) / nx.hypot(ny).max(1e-4);
    let least = lerp(0.16, lerp(0.06, 0.24, pale), liquid);
    let lobe = least + (1.0 - least) * facing * facing * if facing > 0.0 { 1.0 } else { 0.72 };
    let wide = lerp(4.0, lerp(1.8, 3.0, pale), liquid);
    let fall = |width: f32| (-inside / (width * k)).exp();
    let line = fall(lerp(0.9, 1.0, liquid)) * lerp(0.66, 1.25, liquid)
        + fall(wide) * lerp(0.15, 0.30, liquid);
    let caught = lerp(lerp(0.55, 0.95, liquid), 1.3, level);
    let gleam = style.rim * presence;
    let light = line * lobe * caught * gleam * rim * (1.0 - lerp(0.75, 0.45, liquid) * drowned);
    let shoulder = (fall(6.0) - fall(1.2)) * (0.35 + 0.65 * lobe) * caught;
    let round = shape.radii.iter().fold(half, |least, r| least.min(*r));
    let dome = (1.0 - inside / (0.5 * half).min(round.max(1.0))).clamp(0.0, 1.0);
    let lit_side = facing * dome * liquid * gleam;
    let shade = lerp(0.03, 0.13, pale) * shoulder * gleam * (1.0 - 0.6 * liquid)
        + lit_side.max(0.0) * dome * lerp(0.10, 0.12, pale);
    let gather = (-lit_side).max(0.0).powf(lerp(3.0, 1.5, pale))
        * lerp(0.13, 0.45, pale)
        * (1.0 - 0.6 * drowned);
    e = e.map(|v| (v - shade).max(0.0));
    e = colour::mix(e, [1.0; 3], gather);
    let edge = (inside - 0.4 * k) / (0.7 * k);
    let fine = (-edge * edge).exp() * bright * pale * liquid * gleam;
    let strongest = under.iter().fold(0.2_f32, |most, v| most.max(*v));
    let tint = under.map(|v| lerp(1.0, v / strongest, 0.3));
    e = colour::mix(e, tint, (light * 1.25).clamp(0.0, 1.0) * (1.0 - fine));
    e = e.map(|v| v - 0.10 * fine * (1.25 - 0.5 * facing));
    if style.border > 0.0 {
        let share = (style.border * k - inside + 0.5).clamp(0.0, 1.0);
        e = colour::mix(e, [ir, ig, ib], share);
    }
    e.map(|v| v.clamp(0.0, 1.0))
}

/// Depth of the rim.
fn shoulder(half: f32, radii: [f32; 4], liquid: f32, k: f32) -> f32 {
    let round = radii.iter().fold(half, |least, r| least.min(*r));
    let frosted = (half * 0.62).min(30.0 * k).min(round);
    let beyond = (liquid - 1.0).max(0.0);
    let drop = (half * 0.5).min(8.0 * k + 0.18 * half) * (1.45 + 0.25 * beyond);
    let drop = drop.min((1.35 * round).max(10.0 * k));
    lerp(frosted, drop, liquid.min(1.0))
        .max(5.0 * k)
        .min(0.85 * half)
}

fn strengthen(e: Encoded, grey: f32, by: f32, liquid: f32) -> Encoded {
    let from = e.map(|v| v - grey);
    let up = from.iter().fold(f32::MIN, |most, v| most.max(*v));
    let down = -from.iter().fold(f32::MAX, |least, v| least.min(*v));
    let room = (((1.0 - grey) / up.max(1e-3)).min(grey / down.max(1e-3)) - 1.0).max(0.0);
    let more = (by - 1.0).max(0.0);
    let gain = lerp(by, 1.0 + more * room / (more + room).max(1e-3), liquid);
    from.map(|v| (grey + v * gain).clamp(0.0, 1.0))
}

/// How much green a darkened yellow gives up, `AMBER` in the shader.
const AMBER: f32 = 0.7;

fn amber(e: Encoded, before: Encoded, side: f32, liquid: f32) -> Encoded {
    let most = |e: Encoded| e.into_iter().fold(0.0, f32::max);
    let lost = (1.0 - most(e) / most(before).max(1e-3)).clamp(0.0, 1.0);
    let [r, g, b] = e;
    let yellow = (r.min(g) - b).max(0.0);
    [r, g - AMBER * yellow * lost * (1.0 - side) * liquid, b]
}

/// Share of the squeeze, `SQUEEZE` in the shader.
const SQUEEZE: f32 = 0.6;

fn squeeze(e: Encoded, side: f32, lift: f32, liquid: f32) -> Encoded {
    let l = lift.min(0.99);
    let q = SQUEEZE * liquid * l / (1.0 - l);
    let most = e.iter().fold(0.0_f32, |most, v| most.max((v - side).abs()));
    e.map(|v| side + (v - side) * (1.0 - l) * (1.0 + q) / (1.0 + q * most))
}

#[expect(
    clippy::cast_precision_loss,
    reason = "pixels of a window, exact up to 16 million"
)]
fn centre(pixel: u32) -> f32 {
    pixel as f32 + 0.5
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only the pixels that glass or its shadow can be on are looked at: the window is a hundred
    /// times as large as a button.
    #[test]
    fn no_pixel_is_looked_at_that_no_glass_is_near() {
        let body = |x, y| Body {
            centre: [x, y],
            half: [50.0, 20.0],
            ..Body::default()
        };
        let [across, down] = around(&[body(300.0, 200.0), body(420.0, 210.0)], 10.0);
        assert_eq!((across, down), ((240.0, 480.0), (170.0, 240.0)));
        assert_eq!(within(across, 0.0, 0..2560), 240..480);
        assert_eq!(within(across, 100.5, 0..2560), 139..380);
        assert_eq!(within(across, 0.0, 300..310), 300..310);
        assert!(within(across, 0.0, 500..510).is_empty());
        assert_eq!(within((-30.0, 20.0), 0.0, 0..2560), 0..20);
        assert!(within(around(&[], 10.0)[0], 0.0, 0..2560).is_empty());
    }

    /// A pixel is mixed once for all that are made of the same, and never taken for another one,
    /// however many there are.
    #[test]
    fn a_pixel_is_mixed_once_and_not_mistaken() {
        let mut memo = Memo::default();
        let field = |distance| Field {
            distance,
            normal: [1.0, 0.0],
        };
        let mut mixed = 0;
        for _ in 0..500 {
            memo.of(([0.2, 0.4, 0.6], field(-3.0), 1), || {
                mixed += 1;
                [0.5; 4]
            });
        }
        assert_eq!(mixed, 1);
        let up = Field {
            distance: -3.0,
            normal: [0.0, -1.0],
        };
        let mut own = 0.0;
        // Those that differ in one thing come first, while the one above is still there.
        let alike = [
            ([0.3, 0.4, 0.6], field(-3.0), 1),
            ([0.2, 0.5, 0.6], field(-3.0), 1),
            ([0.2, 0.4, 0.7], field(-3.0), 1),
            ([0.2, 0.4, 0.6], up, 1),
            ([0.2, 0.4, 0.6], field(-3.0), 2),
        ];
        let many = (0..3000_u16).map(|n| ([0.2, 0.4, 0.6], field(-4.0 - f32::from(n)), 1));
        let others = alike.into_iter().chain(many);
        for one in others {
            own += 1.0;
            assert_eq!(memo.of(one, || [own; 4]), [own; 4], "{one:?}");
        }
    }
}
