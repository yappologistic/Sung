//! The outline of glass: rounded boxes, and how neighbouring ones join.
//!
//! The shader draws with the same maths. This copy is for tests and for anyone who needs to know
//! where the glass is.
//!
//! # The join
//!
//! The usual smooth minimum of two distances lowers the field wherever two shapes are equally
//! near, whether there is a notch to fill or not
//! (<https://iquilezles.org/articles/smin/>). Two pills of the same height that overlap would
//! grow taller. Glass must not: a button that slides out from behind another keeps its height.
//!
//! So the join proposes the usual fill and then holds it back at the convex hull of the pair. For
//! any direction `v`, `p·v - max(Ha(v), Hb(v))` is a lower bound of the distance to that hull,
//! where `H` is a shape's reach along `v`. The bound is taken along the axes, along both normals
//! and their blend, and along the common tangent of the two corner circles that face the point.
//! With the tangent the held field is continuous and has slope 1, so it can be antialiased and
//! shaded as it is.
//!
//! # More than two
//!
//! Pairs are joined one at a time, and what they fill is added up. What it is added to matters: the
//! distance to the nearest shape has a crease wherever two are equally near. One pair alone fills
//! it exactly. Two pairs that meet there would fill it a little too far, and a fine line would stay
//! in the outline. So the fills are measured from an outline in which every pair is joined over
//! half its reach already. Between two shapes that has no crease, and for one pair it changes
//! nothing.

/// An axis-aligned box with four corner radii.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Body {
    /// Centre.
    pub centre: [f32; 2],
    /// Half of width and height.
    pub half: [f32; 2],
    /// Top left, top right, bottom right, bottom left. Capped at half the shorter side.
    pub radii: [f32; 4],
    /// How near another shape must be for the two to join. 0 never joins.
    pub reach: f32,
}

/// Radius for a corner inside of another one, `gap` from its sides: `outer - gap`.
///
/// Both are then drawn round one centre, and the room between them is the same all the way. It is
/// never less than `least`, which keeps a corner far inside from being square.
///
/// Glass near the corner of a window or a card should have it
/// (<https://developer.apple.com/documentation/swiftui/concentricrectangle>), and so should what
/// stands on glass close to its edge. For Material's own shapes, which go down to a square corner,
/// [`material3::shape::inside`](crate::material3::shape::inside) is shorter.
///
/// ```
/// use rusty_glass::shape::concentric;
///
/// // A button 8 points from the sides of a card with corners of 28.
/// assert_eq!(concentric(28.0, 8.0, 4.0), 20.0);
/// assert_eq!(concentric(28.0, 40.0, 4.0), 4.0);
/// ```
pub const fn concentric(outer: f32, gap: f32, least: f32) -> f32 {
    (outer - gap.max(0.0)).max(least).max(0.0)
}

/// Distance to an outline and the outward unit normal there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Field {
    /// Negative inside.
    pub distance: f32,
    /// Direction in which the distance grows fastest.
    pub normal: [f32; 2],
}

fn dot(a: [f32; 2], b: [f32; 2]) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

fn unit(v: [f32; 2]) -> [f32; 2] {
    let length = v[0].hypot(v[1]).max(1e-4);
    [v[0] / length, v[1] / length]
}

fn sign(v: f32) -> f32 {
    if v >= 0.0 { 1.0 } else { -1.0 }
}

impl Body {
    /// Corner radius in the quadrant `side` points to.
    fn radius(&self, side: [f32; 2]) -> f32 {
        let [tl, tr, br, bl] = self.radii;
        let radius = match (side[0] > 0.0, side[1] > 0.0) {
            (false, false) => tl,
            (true, false) => tr,
            (true, true) => br,
            (false, true) => bl,
        };
        radius.min(self.half[0]).min(self.half[1])
    }

    /// Exact distance and normal of this shape alone.
    #[expect(clippy::many_single_char_names, reason = "the names of the formula")]
    pub fn field(&self, p: [f32; 2]) -> Field {
        let q = [p[0] - self.centre[0], p[1] - self.centre[1]];
        let side = [sign(q[0]), sign(q[1])];
        let r = self.radius(side);
        let x = q[0].abs() - self.half[0] + r;
        let y = q[1].abs() - self.half[1] + r;
        if x > 0.0 && y > 0.0 {
            let length = x.hypot(y);
            Field {
                distance: length - r,
                normal: [side[0] * x / length, side[1] * y / length],
            }
        } else if x > y {
            Field {
                distance: x - r,
                normal: [side[0], 0.0],
            }
        } else {
            Field {
                distance: y - r,
                normal: [0.0, side[1]],
            }
        }
    }

    /// Largest `x·v` over the points `x` of the shape.
    pub fn reach_along(&self, v: [f32; 2]) -> f32 {
        let (centre, r) = self.corner(v);
        dot(centre, v) + r
    }

    /// Centre and radius of the corner circle on the side `v` points to.
    fn corner(&self, v: [f32; 2]) -> ([f32; 2], f32) {
        let side = [sign(v[0]), sign(v[1])];
        let r = self.radius(side);
        (
            [
                self.centre[0] + side[0] * (self.half[0] - r),
                self.centre[1] + side[1] * (self.half[1] - r),
            ],
            r,
        )
    }
}

/// Normal of the line that touches the corner circles of both shapes on the side of `v`.
#[expect(clippy::many_single_char_names, reason = "the names of the formula")]
fn tangent(a: &Body, b: &Body, v: [f32; 2]) -> [f32; 2] {
    let ((ca, ra), (cb, rb)) = (a.corner(v), b.corner(v));
    let d = [cb[0] - ca[0], cb[1] - ca[1]];
    let length = d[0].hypot(d[1]);
    let c = (ra - rb) / length.max(1e-3);
    if length < 1e-3 || c.abs() >= 1.0 {
        return v;
    }
    let t = [d[0] / length, d[1] / length];
    let q = [-t[1], t[0]];
    let s = (1.0 - c * c).sqrt() * sign(dot(q, v));
    [t[0] * c + q[0] * s, t[1] * c + q[1] * s]
}

/// Lower bound of the distance from `p` to the hull of `a` and `b`, and the normal of the line
/// that gives it. `None` where it is no less than `least`.
#[expect(clippy::many_single_char_names, reason = "the names of the formula")]
fn hull(p: [f32; 2], a: &Body, b: &Body, normals: [[f32; 2]; 3], least: f32) -> Option<Field> {
    let line = |v: [f32; 2]| Field {
        distance: dot(p, v) - a.reach_along(v).max(b.reach_along(v)),
        normal: v,
    };
    let farther = |a: Field, b: Field| if b.distance > a.distance { b } else { a };
    let across = farther(line([1.0, 0.0]), line([-1.0, 0.0]));
    let down = farther(line([0.0, 1.0]), line([0.0, -1.0]));
    let sides = farther(across, down);
    if sides.distance >= least {
        return None;
    }
    let [first, second, between] = normals;
    let found = farther(farther(line(first), line(second)), line(between));
    if found.distance >= least {
        return None;
    }
    // On a flat side the normal does not say which corners the common tangent touches, so the
    // corners mirrored on either axis are tried as well. Any line that has both shapes on one side
    // is a valid bound, so trying more of them cannot be wrong.
    let [x, y] = between;
    let touching = |v: [f32; 2]| line(tangent(a, b, v));
    let found = farther(found, touching([x, y]));
    let found = farther(farther(found, touching([-x, y])), touching([x, -y]));
    Some(farther(found, sides))
}

/// The outline of all `bodies` together. `None` when there are none.
///
/// ```
/// use rusty_glass::shape::{Body, union};
///
/// let drop = |x: f32| Body {
///     centre: [x, 0.0],
///     half: [20.0, 20.0],
///     radii: [20.0; 4],
///     reach: 12.0,
/// };
/// // Between two drops with 4 points of room between them there is glass: the neck of a join.
/// let between = [22.0, 0.0];
/// assert!(drop(0.0).field(between).distance > 0.0);
/// let joined = union(between, &[drop(0.0), drop(44.0)]);
/// assert!(joined.is_some_and(|field| field.distance < 0.0));
/// ```
///
/// Every pair is joined on its own. What the pairs fill is added with the power 4, which is close
/// to taking the deepest, without the ridge where one fill ends on a shape and the next begins.
/// Two shapes join when either of them reaches. The order of `bodies` does not matter.
///
/// In the very middle between two shapes the distance is level and grows in no direction. The
/// normal there is that of the nearest shape.
pub fn union(p: [f32; 2], bodies: &[Body]) -> Option<Field> {
    let (joined, _) = joined(p, bodies, 1.0)?;
    let [x, y] = joined.normal;
    let length = x.hypot(y);
    if length > 1e-4 {
        return Some(Field {
            normal: [x / length, y / length],
            ..joined
        });
    }
    let least = |a: Field, b: Field| if b.distance < a.distance { b } else { a };
    let normal = bodies.iter().map(|b| b.field(p)).reduce(least)?.normal;
    Some(Field { normal, ..joined })
}

/// The same with the normal that light and lens take, as the shader has it: near the gradient, and
/// without its sudden turns. `scale` is how many pixels of `p` a point has.
pub(crate) fn lit(p: [f32; 2], bodies: &[Body], scale: f32) -> Option<Field> {
    let (joined, normal) = joined(p, bodies, scale)?;
    Some(Field { normal, ..joined })
}

/// The outline with the gradient for a normal, shorter than 1 where the distance is nearly level,
/// and next to it the normal of [`lit`].
fn joined(p: [f32; 2], bodies: &[Body], scale: f32) -> Option<(Field, [f32; 2])> {
    let nothing = Field {
        distance: 0.0,
        normal: [0.0; 2],
    };
    let mut fields: Few<Field, 16> = Few::new(nothing);
    for body in bodies {
        fields.push(body.field(p));
    }
    let least = |a: Field, b: Field| if b.distance < a.distance { b } else { a };
    let alone = fields.iter().copied().reduce(least)?;
    let mut pairs: Few<Pair, 6> = Few::new(Pair {
        eased: nothing,
        whole: nothing,
        lit: [0.0; 2],
    });
    let each = || bodies.iter().zip(fields.iter()).enumerate();
    for (index, first) in each() {
        for (_, second) in each().skip(index + 1) {
            let (near, far) = if first.1.distance <= second.1.distance {
                (first, second)
            } else {
                (second, first)
            };
            if let Some(pair) = join(p, near, far, alone.distance, scale)
                && pair.whole.distance < alone.distance
            {
                pairs.push(pair);
            }
        }
    }
    let mut every = pairs.iter();
    Some(match (every.next(), every.next()) {
        (None, _) => (alone, alone.normal),
        (Some(pair), None) => (pair.whole, pair.lit),
        _ => {
            let eased = fill(alone, pairs.iter().map(|pair| pair.eased));
            let outline = fill(eased, pairs.iter().map(|pair| pair.whole));
            (outline, mean(alone, &pairs))
        }
    })
}

/// What the pairs say of the direction, those that fill more with more weight.
fn mean(alone: Field, pairs: &Few<Pair, 6>) -> [f32; 2] {
    let mut weight = 0.0;
    let mut turn = [0.0; 2];
    for pair in pairs.iter() {
        let cube = (alone.distance - pair.whole.distance).powi(3);
        weight += cube;
        turn[0] += cube * (pair.lit[0] - alone.normal[0]);
        turn[1] += cube * (pair.lit[1] - alone.normal[1]);
    }
    let share = 1.0 / f32::max(weight, 1e-12);
    [
        alone.normal[0] + turn[0] * share,
        alone.normal[1] + turn[1] * share,
    ]
}

/// Two shapes that join.
#[derive(Clone, Copy)]
struct Pair {
    /// Over half the reach.
    eased: Field,
    /// Over all of it.
    whole: Field,
    /// Its normal for the light.
    lit: [f32; 2],
}

/// A list that needs memory of its own only past `N`. A pixel is no place to ask for some, and few
/// ever have more.
struct Few<T, const N: usize> {
    first: [T; N],
    count: usize,
    more: Vec<T>,
}

impl<T: Copy, const N: usize> Few<T, N> {
    /// `any` fills what is not in use.
    fn new(any: T) -> Self {
        Self {
            first: [any; N],
            count: 0,
            more: Vec::new(),
        }
    }

    fn push(&mut self, item: T) {
        if let Some(slot) = self.first.get_mut(self.count) {
            *slot = item;
            self.count += 1;
        } else {
            self.more.push(item);
        }
    }

    fn iter(&self) -> impl Iterator<Item = &T> {
        self.first.iter().take(self.count).chain(&self.more)
    }
}

/// Adds up what `pairs` fill below `from`. The normal is the gradient, whatever its length.
fn fill(from: Field, pairs: impl Iterator<Item = Field>) -> Field {
    let mut sum = 0.0;
    let mut turn = [0.0; 2];
    for pair in pairs {
        let fill = (from.distance - pair.distance).max(0.0);
        let cube = fill * fill * fill;
        sum += cube * fill;
        turn[0] += cube * (pair.normal[0] - from.normal[0]);
        turn[1] += cube * (pair.normal[1] - from.normal[1]);
    }
    let fill = sum.sqrt().sqrt();
    let cube = fill * fill * fill;
    // Less than any pixel shows.
    if cube <= 1e-12 {
        return from;
    }
    Field {
        distance: from.distance - fill,
        normal: [
            from.normal[0] + turn[0] / cube,
            from.normal[1] + turn[1] / cube,
        ],
    }
}

/// The fields of two shapes that reach each other, joined over half the reach and over all of it.
/// The normals are gradients: short where the distance is nearly level.
///
/// `None` as well where they are seen to be no less than `least` before all of the hull is known,
/// which takes most of the time: a joined field is never less than the fill alone, and never less
/// than the distance from any line that has both shapes on one side. So nothing changes for a
/// caller that has no use for such a pair, and in a crowd nearly all of them are.
fn join(
    p: [f32; 2],
    (a, first): (&Body, &Field),
    (b, second): (&Body, &Field),
    least: f32,
    scale: f32,
) -> Option<Pair> {
    let reach = a.reach.max(b.reach);
    let gap = second.distance - first.distance;
    if reach < 0.5 || gap >= reach {
        return None;
    }
    // The gradient of the filled field, exactly.
    let slope = |near: f32| mix(first.normal, second.normal, 0.5 * near.sqrt());
    let filled = |near: f32, reach: f32| first.distance - near * near.sqrt() * reach * FILL;
    let near = 1.0 - gap / reach;
    if filled(near, reach) >= least {
        return None;
    }
    let normals = [first.normal, second.normal, unit(slope(near))];
    let hull = hull(p, a, b, normals, least)?;
    let over = |reach: f32| {
        let near = (1.0 - gap / reach).max(0.0);
        let filled = filled(near, reach);
        if filled < hull.distance {
            Field {
                distance: hull.distance.min(first.distance),
                normal: hull.normal,
            }
        } else {
            Field {
                distance: filled,
                normal: slope(near),
            }
        }
    };
    // As in the shader, which says why.
    let ease = 4.0 * scale;
    let held = ((hull.distance - filled(near, reach) + ease) / (2.0 * ease)).clamp(0.0, 1.0);
    let held = held * held * (3.0 - 2.0 * held);
    let soft = mix(first.normal, second.normal, 0.5 * near);
    Some(Pair {
        eased: over(EASED * reach),
        whole: over(reach),
        lit: mix(soft, hull.normal, held),
    })
}

fn mix(a: [f32; 2], b: [f32; 2], share: f32) -> [f32; 2] {
    [
        a[0] * (1.0 - share) + b[0] * share,
        a[1] * (1.0 - share) + b[1] * share,
    ]
}

/// Share of the reach over which pairs are joined before the fills of several are added up.
const EASED: f32 = 0.5;

/// Deepest fill of a notch, as a share of the reach, for a fill that goes with the power 1.5 of
/// nearness. A third is the one value for which the two sides meet without a corner, since the
/// slope at equal distance has to be a half. The usual power of 2 with a quarter is as smooth, and
/// leaves a tighter neck.
const FILL: f32 = 1.0 / 3.0;

#[cfg(test)]
mod tests {
    use super::*;

    /// The same sum over every pair there is.
    fn plain(p: [f32; 2], bodies: &[Body]) -> Option<(Field, [f32; 2])> {
        let fields: Vec<_> = bodies.iter().map(|b| b.field(p)).collect();
        let fields: Vec<_> = bodies.iter().zip(&fields).collect();
        let alone = fields.iter().map(|(_, field)| **field);
        let alone = alone.reduce(|a, b| if b.distance < a.distance { b } else { a })?;
        let mut pairs = Few::new(Pair {
            eased: alone,
            whole: alone,
            lit: [0.0; 2],
        });
        for (index, one) in fields.iter().enumerate() {
            for other in &fields[index + 1..] {
                let one_first = one.1.distance <= other.1.distance;
                let (near, far) = if one_first {
                    (one, other)
                } else {
                    (other, one)
                };
                if let Some(pair) = join(p, *near, *far, f32::INFINITY, 1.0)
                    && pair.whole.distance < alone.distance
                {
                    pairs.push(pair);
                }
            }
        }
        Some(match (pairs.count, pairs.iter().next()) {
            (1, Some(pair)) => (pair.whole, pair.lit),
            (_, None) => (alone, alone.normal),
            _ => {
                let eased = fill(alone, pairs.iter().map(|pair| pair.eased));
                let outline = fill(eased, pairs.iter().map(|pair| pair.whole));
                (outline, mean(alone, &pairs))
            }
        })
    }

    #[test]
    fn pairs_that_fill_nothing_are_passed_over_without_a_trace() {
        // Numbers from 0 to 1 that look random and are the same in every run.
        let mut state = 0x9e37_79b9_u32;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            f32::from(u16::try_from(state >> 16).unwrap()) / 65_536.0
        };
        let bits = |(field, [right, down]): (Field, [f32; 2])| {
            let [x, y] = field.normal;
            [field.distance, x, y, right, down].map(f32::to_bits)
        };
        let mut joined_somewhere = 0;
        for round in 0..3000 {
            // Crowded, touching, spread out.
            let spread = [20.0, 120.0, 600.0][round % 3];
            let count = 1 + round % 16;
            let mut bodies: Vec<Body> = Vec::new();
            for _ in 0..count {
                let kind = next();
                let half = if kind < 0.1 {
                    [0.0; 2]
                } else {
                    [next() * 60.0, next() * 40.0]
                };
                let most = half[0].min(half[1]);
                let mut body = Body {
                    centre: [next() * spread, next() * spread],
                    half,
                    radii: [(); 4].map(|()| next() * 1.2 * most),
                    reach: if next() < 0.2 { 0.0 } else { next() * 50.0 },
                };
                match bodies.last() {
                    // Side by side with the last one, inside of it, or the very same.
                    Some(last) if kind > 0.8 => {
                        body.centre = [last.centre[0] + last.half[0] + half[0], last.centre[1]];
                    }
                    Some(last) if kind > 0.7 => {
                        body.centre = last.centre;
                        body.half = last.half.map(|v| v * 0.5);
                    }
                    Some(last) if kind > 0.65 => body = *last,
                    _ => {}
                }
                bodies.push(body);
            }
            for _ in 0..40 {
                let p = [next(), next()].map(|v| v * (spread + 80.0) - 40.0);
                let quick = joined(p, &bodies, 1.0).unwrap();
                let plain = plain(p, &bodies).unwrap();
                assert_eq!(bits(quick), bits(plain), "{p:?} {bodies:?}");
                let alone = bodies.iter().map(|b| b.field(p).distance);
                joined_somewhere += u32::from(quick.0.distance < alone.fold(f32::MAX, f32::min));
            }
        }
        assert!(joined_somewhere > 20_000, "{joined_somewhere}");
    }
}
