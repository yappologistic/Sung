//! The springs are Material's, by how far they overshoot and how soon they arrive.

use rune::Spring;
use sung_theme::motion::{
    DEFAULT_EFFECTS, DEFAULT_SPATIAL, FAST_EFFECTS, FAST_SPATIAL, SLOW_EFFECTS,
};

/// The furthest past its target the spring goes on its way from 0 to 1.
fn overshoot(spring: Spring) -> f32 {
    (0_u16..2000)
        .map(|i| spring.sample(0.0, 0.0, 1.0, f32::from(i) / 1000.0).0 - 1.0)
        .fold(0.0, f32::max)
}

#[test]
fn spatial_springs_overshoot_as_their_damping_says() {
    // exp(-pi z / sqrt(1 - z^2)): 9.5 % at 0.6, 1.5 % at 0.8.
    for (spring, share) in [(FAST_SPATIAL, 0.0948), (DEFAULT_SPATIAL, 0.0152)] {
        let seen = overshoot(spring);
        assert!((seen - share).abs() < 0.001, "{seen} against {share}");
    }
}

#[test]
fn effects_springs_never_pass_their_target() {
    for spring in [FAST_EFFECTS, DEFAULT_EFFECTS, SLOW_EFFECTS] {
        assert!(overshoot(spring) < 1e-4);
    }
}

#[test]
fn stiffness_is_the_published_one() {
    let published = [
        (FAST_SPATIAL, 800.0),
        (DEFAULT_SPATIAL, 380.0),
        (FAST_EFFECTS, 3800.0),
        (DEFAULT_EFFECTS, 1600.0),
        (SLOW_EFFECTS, 800.0),
    ];
    for (spring, stiffness) in published {
        let seen = spring.stiffness();
        assert!(
            (seen - stiffness).abs() < stiffness * 0.001,
            "{seen} against {stiffness}"
        );
    }
}
