use rune::Color;
use rusty_glass::{BODY_CONTRAST, Glass, SYMBOL_CONTRAST};

use crate::rig::{Dice, contrast, grey};

#[test]
fn text_can_be_read_in_every_scheme() {
    let mut dice = Dice::new(3);
    let mut pairs = vec![
        (grey(0.97), grey(0.09)),
        (grey(0.15), grey(0.94)),
        (Color::WHITE, Color::BLACK),
        (Color::BLACK, Color::WHITE),
        // Ink that no density can save.
        (grey(0.5), grey(0.5)),
    ];
    pairs.extend((0..400).map(|_| (dice.colour(), dice.colour())));
    for (tone, ink) in pairs {
        for glass in [
            Glass::regular(tone, ink),
            Glass::regular(tone, ink).prominent(),
        ] {
            let worst = glass.worst_contrast();
            assert!(worst >= BODY_CONTRAST, "{worst} for {ink:?} on {tone:?}");
        }
    }
}

#[test]
fn a_symbol_can_be_seen_in_every_scheme() {
    let mut dice = Dice::new(5);
    let neutral = [
        (grey(0.97), grey(0.09)),
        (grey(0.15), grey(0.94)),
        (grey(0.5), grey(0.5)),
    ];
    let random = (0..400).map(|_| (dice.colour(), dice.colour()));
    for (tone, ink) in neutral.into_iter().chain(random) {
        for glass in [Glass::icon(tone, ink), Glass::icon(tone, ink).prominent()] {
            let worst = glass.worst_contrast();
            assert!(worst >= SYMBOL_CONTRAST, "{worst} for {ink:?} on {tone:?}");
        }
    }
    // It spends no more than it needs: text would not be safe on it.
    let dark = Glass::icon(grey(0.15), grey(0.94));
    assert!(dark.worst_contrast() < BODY_CONTRAST);
}

#[test]
fn an_ink_that_reads_well_is_kept() {
    let glass = Glass::regular(grey(0.97), grey(0.09));
    assert!(contrast(glass.ink(), grey(0.09)) < 1.01);
}

#[test]
fn a_quieter_ink_is_quieter_and_can_still_be_read() {
    let glass = Glass::regular(grey(0.97), grey(0.09));
    let quiet = glass.ink_at(0.6);
    assert!(contrast(quiet, Color::WHITE) < contrast(glass.ink(), Color::WHITE));
    for strength in [0.0, 0.3, 0.6, 1.0] {
        // White glass over a white page is as light as it gets, over a black one as dark.
        let ink = glass.ink_at(strength);
        assert!(contrast(ink, grey(0.955)) >= BODY_CONTRAST);
    }
}

#[test]
fn a_symbol_on_clear_glass_can_be_seen_over_white() {
    let worst = Glass::clear().worst_contrast();
    assert!(worst >= SYMBOL_CONTRAST, "{worst}");
    // It is still clear: far from solid.
    assert!(worst < 5.0, "{worst}");
}
