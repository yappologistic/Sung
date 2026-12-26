//! Material's abstract shapes (S `MaterialShapes.kt`), for the cover while the sound is shown.
//!
//! Material keeps them for pictures and decorative moments, and lets one become the next to show
//! that something changes, sound among them (M `/styles/shape/shape-morph`). Each is a polygon
//! with rounded corners that is the same after a turn by one lobe and in a mirror, so half a lobe
//! says all of it: one distance from the middle per angle. Two shapes can then be mixed distance
//! by distance, at any point of the way.

use std::f32::consts::{PI, TAU};
use std::sync::LazyLock;

/// How many steps half a lobe is told in. At the largest cover and four lobes a step is 5 points
/// long and 0.1 away from the curve.
pub const STEPS: usize = 24;

/// One shape. Its middle is at the origin and it fills a square from -1 to 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Form {
    /// How many times it repeats in a turn.
    pub lobes: f32,
    /// How far it reaches from the middle, from the line through the middle of a lobe (the first
    /// is at the top) to the line between two.
    pub reach: [f32; STEPS + 1],
}

impl Form {
    /// How far it reaches at `turn`, in radians clockwise from the top.
    pub fn at(&self, turn: f32) -> f32 {
        let half = PI / self.lobes;
        let off = (turn - (turn / (2.0 * half)).round() * 2.0 * half).abs();
        #[expect(clippy::cast_precision_loss, reason = "a small constant")]
        let place = (off / half * STEPS as f32).clamp(0.0, STEPS as f32);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "it is between 0 and STEPS"
        )]
        let step = (place as usize).min(STEPS - 1);
        let [Some(near), Some(far)] = [self.reach.get(step), self.reach.get(step + 1)] else {
            return 1.0;
        };
        #[expect(clippy::cast_precision_loss, reason = "a small number")]
        let on = place - step as f32;
        near + (far - near) * on
    }
}

/// A corner: how far right of the middle and how far down, and the radius it is rounded with.
type Corner = (f32, f32, f32);

/// The corners of a star: points at a distance of 1 and dips at `inner`, all rounded alike.
fn star(lobes: u8, inner: f32, round: f32) -> (u8, Vec<Corner>) {
    let (sin, cos) = (PI / f32::from(lobes)).sin_cos();
    (
        lobes,
        vec![(0.0, -1.0, round), (inner * sin, -inner * cos, round)],
    )
}

/// The shapes in the order they follow each other. The corners are Material's, told from the
/// middle of its unit square.
pub static FORMS: LazyLock<Vec<Form>> = LazyLock::new(|| {
    [
        // Cookie12Sided, Cookie4Sided, Flower, Cookie7Sided.
        star(12, 0.8, 0.5),
        (4, vec![(0.737, 0.736, 0.258), (0.0, 0.418, 0.233)]),
        (
            8,
            vec![
                (-0.130, -0.313, 0.0),
                (-0.084, -0.451, 0.381),
                (-0.021, -0.499, 0.095),
            ],
        ),
        star(7, 0.75, 0.5),
        // Sunny, Clover4Leaf, SoftBurst, Cookie6Sided.
        star(8, 0.8, 0.15),
        (4, vec![(0.0, -0.426, 0.0), (0.225, -0.599, 0.476)]),
        (10, vec![(-0.307, -0.223, 0.053), (-0.324, -0.445, 0.053)]),
        (6, vec![(0.223, 0.384, 0.394), (0.0, 0.599, 0.398)]),
        // VerySunny, Cookie9Sided, Clover8Leaf, PuffyDiamond.
        (8, vec![(0.0, 0.580, 0.085), (-0.142, 0.343, 0.085)]),
        star(9, 0.8, 0.5),
        (8, vec![(0.0, -0.464, 0.0), (0.258, -0.601, 0.209)]),
        (
            4,
            vec![
                (0.370, -0.370, 0.146),
                (0.818 - 0.5, -0.143, 0.0),
                (0.500, -0.168, 0.853),
            ],
        ),
    ]
    .into_iter()
    .map(|(lobes, corners)| form(lobes, &corners))
    .collect()
});

/// The whole square, for a cover on its way to such a shape or back.
pub static SQUARE: LazyLock<Form> = LazyLock::new(|| form(4, &[(1.0, 1.0, 0.0)]));

type Point = [f32; 2];

fn less([ax, ay]: Point, [bx, by]: Point) -> Point {
    [ax - bx, ay - by]
}

/// The first, and `share` of the second further.
fn along([ax, ay]: Point, [bx, by]: Point, share: f32) -> Point {
    [ax + bx * share, ay + by * share]
}

fn dot([ax, ay]: Point, [bx, by]: Point) -> f32 {
    ax * bx + ay * by
}

fn cross([ax, ay]: Point, [bx, by]: Point) -> f32 {
    ax * by - ay * bx
}

/// A direction, and how long it was.
fn unit(way: Point) -> (Point, f32) {
    let long = way[0].hypot(way[1]).max(f32::MIN_POSITIVE);
    ([way[0] / long, way[1] / long], long)
}

/// The point at `turn` from the top and `far` from the middle.
fn polar(turn: f32, far: f32) -> Point {
    let (sin, cos) = turn.sin_cos();
    [far * sin, -far * cos]
}

/// All corners of the polygon in order, from those of one lobe wherever they were given.
fn polygon(lobes: u8, corners: &[Corner]) -> Vec<(Point, f32)> {
    /// Material's numbers have three places, so a corner on a mirror line can be this far off it.
    const NEAR: f32 = 0.02;
    let turn = TAU / f32::from(lobes);
    let mut half: Vec<(f32, f32, f32)> = corners
        .iter()
        .map(|(x, y, round)| {
            let angle = x.atan2(-y);
            let off = (angle - (angle / turn).round() * turn).abs();
            let off = if off < NEAR {
                0.0
            } else if turn * 0.5 - off < NEAR {
                turn * 0.5
            } else {
                off
            };
            (off, x.hypot(*y), *round)
        })
        .collect();
    half.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut all = Vec::new();
    for lobe in 0..lobes {
        let middle = f32::from(lobe) * turn;
        for (off, far, round) in &half {
            all.push((polar(middle + off, *far), *round));
        }
        for (off, far, round) in half.iter().rev() {
            // One on a mirror line is its own mirror image.
            if *off > 0.0 && *off < turn * 0.5 {
                all.push((polar(middle + turn - off, *far), *round));
            }
        }
    }
    all
}

/// The outline as points, with each corner an arc (S `RoundedPolygon.kt`). An arc cuts both sides
/// of its corner back; where a side has no room for the cuts at both its ends, they share it in
/// proportion and the arcs get smaller.
fn outline(corners: &[(Point, f32)]) -> Vec<Point> {
    const STEPS: u16 = 32;
    let count = corners.len();
    let corner = |i: usize| corners.get(i % count).copied().unwrap_or_default();
    let cut = |i: usize| {
        let ((before, _), (here, round), (after, _)) =
            (corner(i + count - 1), corner(i), corner(i + 1));
        let ((back, _), (on, _)) = (unit(less(before, here)), unit(less(after, here)));
        let (cos, sin) = (dot(back, on), cross(back, on).abs());
        let cut = if sin > 1e-3 {
            round * (cos + 1.0) / sin
        } else {
            0.0
        };
        (back, on, cut)
    };
    // The share of what they ask for that the cuts on the side after corner `i` get.
    let share = |i: usize| {
        let (_, long) = unit(less(corner(i + 1).0, corner(i).0));
        let wanted = cut(i).2 + cut(i + 1).2;
        if wanted > long { long / wanted } else { 1.0 }
    };
    let mut points = Vec::new();
    for i in 0..count {
        let (here, round) = corner(i);
        let (back, on, wanted) = cut(i);
        let given = wanted * share(i).min(share(i + count - 1));
        if given < 1e-4 {
            points.push(here);
            continue;
        }
        let radius = round * given / wanted;
        let (to_centre, _) = unit([back[0] + on[0], back[1] + on[1]]);
        let centre = along(here, to_centre, radius.hypot(given));
        let (from, to) = (
            less(along(here, back, given), centre),
            less(along(here, on, given), centre),
        );
        let bend = cross(from, to).atan2(dot(from, to));
        for step in 0..=STEPS {
            let (sin, cos) = (bend * f32::from(step) / f32::from(STEPS)).sin_cos();
            points.push([
                centre[0] + from[0] * cos - from[1] * sin,
                centre[1] + from[0] * sin + from[1] * cos,
            ]);
        }
    }
    points
}

fn form(lobes: u8, corners: &[Corner]) -> Form {
    let points = outline(&polygon(lobes, corners));
    let widest = points.iter().flatten();
    let widest = widest.fold(f32::MIN_POSITIVE, |most, at| most.max(at.abs()));
    let next = points.iter().skip(1).chain(points.first());
    let sides: Vec<(Point, Point)> = points.iter().copied().zip(next.copied()).collect();
    let far = |turn: f32| {
        let ray = polar(turn, 1.0);
        let met = sides.iter().filter_map(|(from, to)| {
            let side = less(*to, *from);
            let slant = cross(ray, side);
            // Where on the side the ray meets it, from 0 to 1.
            let on = cross(*from, ray) / slant;
            let far = cross(*from, side) / slant;
            let hits = slant.abs() > 1e-9 && (-1e-3..=1.001).contains(&on);
            (hits && far > 0.0).then_some(far)
        });
        met.fold(0.0, f32::max) / widest
    };
    #[expect(clippy::cast_precision_loss, reason = "small numbers")]
    let reach = std::array::from_fn(|step| far(PI / f32::from(lobes) * step as f32 / STEPS as f32));
    Form {
        lobes: f32::from(lobes),
        reach,
    }
}
