use rusty_glass::shape::{Body, union};

use crate::rig::Dice;

fn body(dice: &mut Dice, reach: f32) -> Body {
    let half = [10.0 + dice.next() * 60.0, 10.0 + dice.next() * 40.0];
    let most = half[0].min(half[1]);
    Body {
        centre: [dice.next() * 160.0, dice.next() * 120.0],
        half,
        radii: [(); 4].map(|()| dice.next() * most),
        reach,
    }
}

fn point(dice: &mut Dice) -> [f32; 2] {
    [dice.next() * 300.0 - 70.0, dice.next() * 260.0 - 70.0]
}

fn distance(p: [f32; 2], bodies: &[Body]) -> f32 {
    union(p, bodies).unwrap().distance
}

#[test]
fn nothing_has_no_outline() {
    assert!(union([0.0; 2], &[]).is_none());
}

#[test]
fn without_reach_the_shapes_stay_as_they_are() {
    let mut dice = Dice::new(1);
    for _ in 0..2000 {
        let bodies = [body(&mut dice, 0.0), body(&mut dice, 0.0)];
        let p = point(&mut dice);
        let least = bodies
            .iter()
            .map(|b| b.field(p).distance)
            .fold(f32::MAX, f32::min);
        assert_eq!(distance(p, &bodies).to_bits(), least.to_bits());
    }
}

#[test]
fn the_order_does_not_matter() {
    let mut dice = Dice::new(2);
    for _ in 0..2000 {
        let mut bodies = [(); 4].map(|()| body(&mut dice, 40.0));
        let p = point(&mut dice);
        let before = distance(p, &bodies);
        bodies.reverse();
        assert!((distance(p, &bodies) - before).abs() < 1e-3);
    }
}

/// Two shapes never fill a point outside the convex hull of both: joined pieces do not swell.
#[test]
fn a_pair_stays_inside_its_hull() {
    let mut dice = Dice::new(4);
    let (mut filled, mut inside) = (0, 0);
    for _ in 0..20_000 {
        let bodies = [body(&mut dice, 60.0), body(&mut dice, 60.0)];
        let p = point(&mut dice);
        let joined = distance(p, &bodies);
        let alone = bodies
            .iter()
            .map(|b| b.field(p).distance)
            .fold(f32::MAX, f32::min);
        assert!(joined <= alone + 1e-3, "joining took something away");
        if joined >= 0.0 {
            continue;
        }
        inside += 1;
        filled += i32::from(alone > 0.0);
        for step in 0..720_u16 {
            let (sin, cos) = (f32::from(step) * std::f32::consts::TAU / 720.0).sin_cos();
            let v = [cos, sin];
            let most = bodies
                .iter()
                .map(|b| b.reach_along(v))
                .fold(f32::MIN, f32::max);
            let at = p[0] * cos + p[1] * sin;
            assert!(at <= most + 0.02, "{p:?} is {} outside", at - most);
        }
    }
    assert!(filled > 100, "only {filled} of {inside} points were filled");
}

/// A distance that changes faster than the way moved makes an edge that is too hard, a jump in it
/// makes a tear.
#[test]
fn the_outline_never_tears() {
    let mut dice = Dice::new(5);
    for _ in 0..4000 {
        let count = 2 + usize::from(dice.next() > 0.5);
        let mut bodies = vec![body(&mut dice, 50.0)];
        bodies.resize_with(count, || body(&mut dice, 50.0));
        let p = point(&mut dice);
        let angle = dice.next() * std::f32::consts::TAU;
        let step = 0.25;
        let q = [p[0] + angle.cos() * step, p[1] + angle.sin() * step];
        let slope = (distance(q, &bodies) - distance(p, &bodies)).abs() / step;
        // Where three meet, fills add up a little.
        let most = if count == 2 { 1.02 } else { 1.6 };
        assert!(slope <= most, "slope {slope} at {p:?} of {bodies:?}");
    }
}

/// Two bars of one height, apart, touching and overlapping, are never higher than either.
#[test]
fn a_row_keeps_its_height() {
    for gap in -40..60_i8 {
        let bar = |x: f32| Body {
            centre: [x, 48.0],
            half: [32.0, 48.0],
            radii: [32.0; 4],
            reach: 70.0,
        };
        let bodies = [bar(0.0), bar(64.0 + f32::from(gap))];
        for x in -32..200_i16 {
            assert!(distance([f32::from(x), -0.05], &bodies) > 0.0);
        }
    }
}

/// A normal has the length 1, however many shapes join there.
#[test]
fn a_normal_is_a_direction() {
    let mut dice = Dice::new(6);
    let mut joined = 0;
    for _ in 0..4000 {
        let bodies = [(); 4].map(|()| body(&mut dice, 60.0));
        let p = point(&mut dice);
        let field = union(p, &bodies).unwrap();
        let [x, y] = field.normal;
        assert!((x.hypot(y) - 1.0).abs() < 1e-4, "{field:?} at {p:?}");
        let alone = bodies.iter().map(|b| b.field(p).distance);
        joined += i32::from(alone.fold(f32::MAX, f32::min) > field.distance + 1.0);
    }
    assert!(joined > 400, "only {joined} points where they join");
    // And in the very middle between two, where there is none.
    let drop = |x: f32| Body {
        centre: [x, 0.0],
        half: [20.0; 2],
        radii: [20.0; 4],
        reach: 24.0,
    };
    let [x, y] = union([22.0, 0.0], &[drop(0.0), drop(44.0)]).unwrap().normal;
    assert!((x.hypot(y) - 1.0).abs() < 1e-4, "{x} {y}");
}

/// How much the outline turns at once near `from`: of all directions a tenth of a point away, the
/// one in which the distance bends most.
fn bend(from: [f32; 2], bodies: &[Body]) -> f32 {
    const STEP: f32 = 0.1;
    let middle = distance(from, bodies);
    (0..8_u8)
        .map(|turn| {
            let (sin, cos) = (f32::from(turn) * std::f32::consts::PI / 8.0).sin_cos();
            let at = |by: f32| distance([from[0] + cos * by, from[1] + sin * by], bodies);
            (at(STEP) + at(-STEP) - 2.0 * middle).abs() / STEP
        })
        .fold(0.0, f32::max)
}

/// Rows that come out of a button, as they stand at three moments of a menu. Wherever three of them
/// are near, the outline is as smooth as where two are.
#[test]
fn three_that_meet_leave_no_crease() {
    let row = |x: f32, y: f32, wide: f32, reach: f32| Body {
        centre: [x, y],
        half: [wide, 27.7],
        radii: [27.7; 4],
        reach,
    };
    let button = Body {
        centre: [140.0, 316.0],
        half: [30.6; 2],
        radii: [17.0; 4],
        reach: 0.0,
    };
    let moments = [
        [
            row(140.0, 280.6, 30.0, 21.5),
            row(140.0, 251.2, 28.6, 22.3),
            row(129.8, 266.7, 38.5, 22.0),
            button,
        ],
        [
            row(140.0, 255.0, 29.5, 22.2),
            row(139.8, 236.0, 28.5, 22.3),
            row(121.1, 262.0, 47.0, 21.4),
            button,
        ],
        [
            row(134.0, 236.0, 34.0, 22.0),
            row(140.0, 210.0, 28.6, 22.3),
            row(112.0, 257.0, 56.0, 20.0),
            button,
        ],
    ];
    let mut checked = 0;
    for bodies in moments {
        for y in 0..1200_u16 {
            // The right side, where all of them are nearly in one line.
            for x in 0..60_u16 {
                let p = [155.0 + f32::from(x) * 0.3, 180.0 + f32::from(y) * 0.12];
                if distance(p, &bodies).abs() < 0.3 {
                    checked += 1;
                    let bend = bend(p, &bodies);
                    assert!(bend < 0.1, "a crease of {bend} at {p:?}");
                }
            }
        }
    }
    assert!(checked > 1000, "{checked}");
}
