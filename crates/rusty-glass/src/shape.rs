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
//! Pairs are joined one at a time. The outline of three is unbroken, but where they meet in one
//! place a fine crease can stay in it.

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
/// that gives it.
#[expect(clippy::many_single_char_names, reason = "the names of the formula")]
fn hull(p: [f32; 2], a: &Body, b: &Body, normals: [[f32; 2]; 3]) -> Field {
    let axes = [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]];
    // On a flat side the normal does not say which corners the common tangent touches, so the
    // corners mirrored on either axis are tried as well. Any line that has both shapes on one side
    // is a valid bound, so trying more of them cannot be wrong.
    let [x, y] = normals[2];
    let touching = [[x, y], [-x, y], [x, -y]].map(|v| tangent(a, b, v));
    normals
        .into_iter()
        .chain(touching)
        .chain(axes)
        .map(|v| Field {
            distance: dot(p, v) - a.reach_along(v).max(b.reach_along(v)),
            normal: v,
        })
        .fold(
            Field {
                distance: f32::MIN,
                normal: normals[0],
            },
            |best, next| {
                if next.distance > best.distance {
                    next
                } else {
                    best
                }
            },
        )
}

/// The outline of all `bodies` together. `None` when there are none.
///
/// Every pair is joined on its own. What the pairs fill is added with the power 4, which is close
/// to taking the deepest, without the ridge where one fill ends on a shape and the next begins.
/// Two shapes join when either of them reaches. The order of `bodies` does not matter.
pub fn union(p: [f32; 2], bodies: &[Body]) -> Option<Field> {
    let fields: Vec<(&Body, Field)> = bodies.iter().map(|b| (b, b.field(p))).collect();
    let least = |a: Field, b: Field| if b.distance < a.distance { b } else { a };
    let alone = fields.iter().map(|(_, field)| *field).reduce(least)?;
    let mut sum = 0.0;
    let mut turn = [0.0; 2];
    for (index, first) in fields.iter().enumerate() {
        for second in fields.iter().skip(index + 1) {
            let (near, far) = if first.1.distance <= second.1.distance {
                (first, second)
            } else {
                (second, first)
            };
            let Some(pair) = join(p, near, far) else {
                continue;
            };
            let fill = (alone.distance - pair.distance).max(0.0);
            sum += fill.powi(4);
            turn[0] += fill.powi(3) * (pair.normal[0] - alone.normal[0]);
            turn[1] += fill.powi(3) * (pair.normal[1] - alone.normal[1]);
        }
    }
    if sum <= 0.0 {
        return Some(alone);
    }
    let fill = sum.sqrt().sqrt();
    Some(Field {
        distance: alone.distance - fill,
        normal: [
            alone.normal[0] + turn[0] / fill.powi(3),
            alone.normal[1] + turn[1] / fill.powi(3),
        ],
    })
}

/// The field of two shapes that reach each other.
fn join(p: [f32; 2], (a, first): &(&Body, Field), (b, second): &(&Body, Field)) -> Option<Field> {
    let reach = a.reach.max(b.reach);
    let gap = second.distance - first.distance;
    if reach < 0.5 || gap >= reach {
        return None;
    }
    let near = 1.0 - gap / reach;
    // The gradient of the filled field, exactly.
    let share = 0.5 * near.sqrt();
    let across = unit([
        first.normal[0] * (1.0 - share) + second.normal[0] * share,
        first.normal[1] * (1.0 - share) + second.normal[1] * share,
    ]);
    let filled = first.distance - near * near.sqrt() * reach * FILL;
    let hull = hull(p, a, b, [first.normal, second.normal, across]);
    Some(Field {
        distance: filled.max(hull.distance).min(first.distance),
        normal: if hull.distance > filled {
            hull.normal
        } else {
            across
        },
    })
}

/// Deepest fill of a notch, as a share of the reach, for a fill that goes with the power 1.5 of
/// nearness. A third is the one value for which the two sides meet without a corner, since the
/// slope at equal distance has to be a half. The usual power of 2 with a quarter is as smooth, and
/// leaves a tighter neck.
const FILL: f32 = 1.0 / 3.0;
