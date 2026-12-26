//! The outline of play.

use rune::{Area, FillRule};
use sung_theme::shape::play;

/// How far the outline is from the centre at each of `n` angles.
fn radii(cookie: f32, square: f32, n: u16) -> Vec<f32> {
    let area = Area::new(&play(100.0, cookie, square), FillRule::NonZero);
    (0..n)
        .map(|i| {
            let (sin, cos) = (f32::from(i) / f32::from(n) * std::f32::consts::TAU).sin_cos();
            (0_u16..800)
                .map(|step| f32::from(step) * 0.1)
                .take_while(|r| area.contains([50.0 + r * cos, 50.0 + r * sin]))
                .last()
                .unwrap_or(0.0)
        })
        .collect()
}

#[test]
fn no_depth_is_a_circle() {
    for r in radii(0.0, 0.0, 72) {
        assert!((r - 50.0).abs() < 0.3, "{r}");
    }
}

/// Material's nine-sided cookie as its own library makes it: a star, whose corners are rounded
/// by circles. Returns how far the outline is from the centre at `angle` from the first point.
fn star(angle: f32) -> f32 {
    let at = |i: u16| {
        let (sin, cos) = (f32::from(i) * std::f32::consts::PI / 9.0).sin_cos();
        let r = if i.is_multiple_of(2) { 1.0 } else { 0.8 };
        [r * cos, r * sin]
    };
    let ([ax, ay], [bx, by]) = (at(0), at(1));
    let side = (bx - ax).hypot(by - ay);
    // Half of the angle at a point and at a dip, and how much of the side each rounding takes.
    let point = ((by - ay) / (ax - bx)).atan();
    let dip = point + std::f32::consts::PI / 9.0;
    let (first, second) = (0.5 / point.tan(), 0.5 / dip.tan());
    let radius = 0.5 * (side / (first + second)).min(1.0);
    let (inside, outside) = (1.0 - radius / point.sin(), 0.8 + radius / dip.sin());
    let turn = std::f32::consts::TAU / 9.0;
    let off = (angle - (angle / turn).round() * turn).abs();
    // Out along the ray, and the last place that is in a lobe or not beyond the dip's circle.
    let most = inside + radius;
    let meet = (radius * point.cos()).atan2(inside + radius * point.sin());
    let reach = if off < meet {
        inside * off.cos() + (radius * radius - (inside * off.sin()).powi(2)).sqrt()
    } else {
        let off = turn * 0.5 - off;
        outside * off.cos() - (radius * radius - (outside * off.sin()).powi(2)).sqrt()
    };
    reach / most
}

#[test]
fn full_depth_is_the_cookie_with_a_lobe_at_the_top() {
    // A ray of `radii` starts to the right, a quarter after the top.
    for (i, r) in (0_u16..).zip(radii(1.0, 0.0, 360)) {
        let from_top = (f32::from(i) + 90.0).to_radians();
        let there = 50.0 * star(from_top);
        assert!((r - there).abs() < 0.45, "{i}: {r} against {there}");
    }
    let radii = radii(1.0, 0.0, 9);
    assert!(radii.iter().all(|r| *r < 50.1), "it leaves its box");
}

#[test]
fn a_spring_beyond_the_square_does_not_dent_it() {
    let (there, beyond) = (radii(1.0, 1.0, 72), radii(1.0, 1.1, 72));
    assert_eq!(there, beyond);
}

#[test]
fn pressed_is_a_square_with_twelve_corners() {
    let radii = radii(0.0, 1.0, 360);
    assert!(
        (radii[0] - 50.0).abs() < 0.3,
        "the side is flat: {}",
        radii[0]
    );
    // From the middle to the corner's centre and out by its radius.
    let corner = 38.0 * 2.0_f32.sqrt() + 12.0;
    assert!(
        (radii[45] - corner).abs() < 0.3,
        "{} against {corner}",
        radii[45]
    );
    let edge = radii[30] * 30.0_f32.to_radians().cos();
    assert!((edge - 50.0).abs() < 0.3, "straight between: {edge}");
}
