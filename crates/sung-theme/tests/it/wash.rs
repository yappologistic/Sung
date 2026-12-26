//! The background of the now playing page keeps text readable whatever the cover.

use rune::Color;
use sung_theme::Theme;
use sung_theme::contrast::{TEXT, ratio};
use sung_theme::hct::measure;
use sung_theme::wash::{SIDE, seed, wash};

/// A cover of four squares in two colours.
fn checker(a: [u8; 3], b: [u8; 3]) -> Vec<u8> {
    (0..160 * 160)
        .flat_map(|i| {
            let left = i % 160 < 80;
            let [r, g, b] = if left == (i / 160 < 80) { a } else { b };
            [r, g, b, 255]
        })
        .collect()
}

#[test]
fn text_reads_on_any_cover() {
    let covers = [
        ([0, 0, 0], [255, 255, 255]),
        ([255, 0, 0], [0, 0, 255]),
        ([255, 255, 0], [0, 255, 0]),
        ([255, 255, 255], [255, 255, 255]),
        ([0, 0, 0], [0, 0, 0]),
        ([255, 0, 255], [0, 255, 255]),
    ];
    for dark in [false, true] {
        let theme = Theme::neutral(dark, false);
        for (a, b) in covers {
            let out = wash(&checker(a, b), 160, 160, dark).unwrap();
            assert_eq!(out.len(), SIDE * SIDE * 4);
            for pixel in out.as_chunks::<4>().0 {
                let under = Color::srgb_u8(pixel[0], pixel[1], pixel[2]);
                for ink in [theme.on_surface, theme.on_surface_variant] {
                    let ratio = ratio(ink, under);
                    assert!(
                        ratio >= TEXT,
                        "dark={dark} {a:?} {b:?} {pixel:?}: {ratio:.2}"
                    );
                }
            }
        }
    }
}

#[test]
fn the_covers_hue_survives() {
    for dark in [false, true] {
        let out = wash(&checker([200, 30, 30], [200, 30, 30]), 160, 160, dark).unwrap();
        assert!(
            out[0] > out[1] + 10 && out[0] > out[2] + 10,
            "red stays red: {:?}",
            &out[..3]
        );
    }
}

#[test]
fn a_picture_that_is_not_one_is_refused() {
    assert!(wash(&[0; 16], 4, 4, true).is_none());
    assert!(wash(&[], 0, 0, true).is_none());
}

#[test]
fn a_small_red_boat_on_a_grey_sea_is_remembered_as_red() {
    let sea = |i: usize| {
        if i.is_multiple_of(20) {
            [200, 30, 40, 255]
        } else {
            [120, 122, 124, 255]
        }
    };
    let cover: Vec<u8> = (0..=(64 * 64)).flat_map(sea).collect();
    let hue = measure(seed(&cover).unwrap()).hue;
    assert!(!(40.0..340.0).contains(&hue), "{hue}");
}

#[test]
fn a_grey_cover_has_no_colour() {
    assert!(seed(&checker([20, 20, 20], [230, 230, 230])).is_none());
    assert!(seed(&[]).is_none());
}
