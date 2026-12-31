//! Numbers no app should give, handed to every function that takes some.

use rune::{Color, Cx};
use rusty_glass::shape::{Body, union};
use rusty_glass::{Edge, Env, Glass, Stage, scroll_edge};

use crate::history::Bare;

const ODD: [f32; 9] = [
    0.0,
    -1.0,
    0.4,
    1e-30,
    1e7,
    f32::MAX,
    f32::INFINITY,
    f32::NEG_INFINITY,
    f32::NAN,
];

#[test]
fn colours_and_contrasts_are_numbers_whatever_they_are_made_of() {
    let colour = |r, g, b| Color { r, g, b, a: r };
    let sound = |c: Color| [c.r, c.g, c.b, c.a].iter().all(|v| (0.0..=1.0).contains(v));
    for a in ODD {
        for b in ODD {
            for make in [Glass::regular, Glass::icon] {
                let glass = make(colour(a, b, 0.5), colour(b, 0.2, a));
                assert_eq!(glass, { glass }, "not itself: {a}, {b}");
                for glass in [glass, glass.prominent()] {
                    let worst = glass.worst_contrast();
                    assert!(worst >= 2.99, "{worst} of {a}, {b}");
                    let env = Env {
                        strength: a,
                        ..Env::default()
                    };
                    let (fill, ink) = env.chosen(&glass, b);
                    for made in [
                        fill,
                        ink,
                        glass.fill(b),
                        glass.ink_at(b),
                        env.fill(&glass, b),
                        env.ink_at(&glass, b),
                        env.ink_on(&glass, b, a),
                    ] {
                        assert!(sound(made), "{made:?} of {a}, {b}");
                    }
                }
            }
        }
    }
}

#[test]
fn an_outline_of_real_shapes_is_real() {
    let lengths = [0.0, 1e-30, 0.3, 24.0, 4000.0];
    for half in lengths {
        for reach in [-1.0, 0.0, 24.0, f32::INFINITY] {
            for radius in [-8.0, 0.0, 12.0, f32::INFINITY] {
                let body = |x: f32| Body {
                    centre: [x, 0.0],
                    half: [half, 24.0],
                    radii: [radius; 4],
                    reach,
                };
                let bodies = [body(0.0), body(40.0), body(40.0), body(0.1)];
                for x in [0.0, 20.0, 40.0, -3000.0] {
                    for y in [0.0, 24.0, 25.0] {
                        let field = union([x, y], &bodies).unwrap();
                        let [nx, ny] = field.normal;
                        assert!(
                            field.distance.is_finite() && nx.is_finite() && ny.is_finite(),
                            "{field:?} at {x}, {y}: {half}, {reach}, {radius}"
                        );
                        assert!(field.distance >= -4100.0, "{field:?}: {half}, {radius}");
                    }
                }
            }
        }
    }
}

/// The page is drawn, and where the fade is not it is as it was.
#[test]
fn a_soft_end_of_any_height_leaves_the_page_alone() {
    #[derive(Default)]
    struct One(Stage, [f32; 2]);
    for height in ODD {
        for beyond in ODD {
            let view = |state: &One, _: &mut Cx<One>| {
                let [height, beyond] = state.1;
                let page = rune::el().w_full().h_full().fill(Color::WHITE);
                page.child(scroll_edge(Edge::Top, Color::WHITE, height, beyond))
            };
            let state = One(Stage::new(), [height, beyond]);
            let mut rig = Bare::new(state, view, |state| &state.0);
            rig.frame(1.0 / 60.0);
            let pixels = rig.paint(0.0, true);
            let least = pixels.iter().min().unwrap();
            assert!(*least >= 254, "{least} with {height}, {beyond}");
        }
    }
}

/// The page is black here, so that a fade that has gone wrong can be seen.
#[test]
fn a_room_beyond_the_bar_that_is_no_number_is_none() {
    #[derive(Default)]
    struct One(Stage, f32);
    let faded = |beyond: f32| {
        let view = |state: &One, _: &mut Cx<One>| {
            let page = rune::el().w_full().h_full().fill(Color::BLACK);
            page.child(scroll_edge(Edge::Top, Color::WHITE, 80.0, state.1))
        };
        let mut rig = Bare::new(One(Stage::new(), beyond), view, |state| &state.0);
        rig.frame(1.0 / 60.0);
        rig.paint(0.0, true)
    };
    let none = faded(0.0);
    assert_ne!(none, faded(16.0));
    for beyond in [f32::NAN, f32::NEG_INFINITY, -7.0] {
        assert!(none == faded(beyond), "{beyond}");
    }
}
