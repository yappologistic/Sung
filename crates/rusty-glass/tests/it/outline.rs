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
