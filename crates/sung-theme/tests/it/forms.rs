//! Material's abstract shapes.

use std::f32::consts::{PI, TAU};

use sung_theme::{FORMS, SQUARE};

/// Each fills its square and never leaves it, and is one closed line without a jump.
#[test]
fn each_fills_its_square() {
    for form in FORMS.iter() {
        let around = (0_u16..720).map(|i| f32::from(i) / 720.0 * TAU);
        let mut most = 0.0_f32;
        for turn in around {
            let far = form.at(turn);
            most = most
                .max((far * turn.sin()).abs())
                .max((far * turn.cos()).abs());
            let step = (form.at(turn + TAU / 720.0) - far).abs();
            assert!(far > 0.55 && step < 0.05, "{} at {turn}: {far}", form.lobes);
        }
        assert!((most - 1.0).abs() < 0.02, "{}: {most}", form.lobes);
    }
}

/// The square reaches into its corners and is as wide as the others.
#[test]
fn the_square_is_whole() {
    assert!((SQUARE.at(PI / 4.0) - 2.0_f32.sqrt()).abs() < 0.001);
    assert!((SQUARE.at(PI / 2.0) - 1.0).abs() < 0.001);
}

/// Every lobe is like the first, and like itself in a mirror.
#[test]
fn every_lobe_is_the_same() {
    for form in FORMS.iter() {
        for step in 0_u8..20 {
            let turn = f32::from(step) / 20.0 * PI / form.lobes;
            let far = form.at(turn);
            for other in [-turn, turn + TAU / form.lobes, TAU - turn] {
                assert!(
                    (form.at(other) - far).abs() < 0.005,
                    "{} {turn}",
                    form.lobes
                );
            }
        }
    }
}

/// The nine-sided cookie is the one play turns into, which was worked out by hand.
#[test]
fn the_cookie_is_the_one_of_play() {
    let cookie = FORMS
        .iter()
        .find(|form| form.lobes.to_bits() == 9.0_f32.to_bits());
    let cookie = cookie.unwrap();
    let dip = cookie.at(PI / 9.0) / cookie.at(0.0);
    assert!((dip - (1.2239 - 0.3115)).abs() < 0.004, "{dip}");
}
