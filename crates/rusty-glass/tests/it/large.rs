//! A piece as large as a menu, read back as pixels.

use rune::{Color, El};
use rusty_glass::Glass;

use crate::rig::{Rig, State, grey};

type View = fn(&State) -> El;

const LEFT: f32 = 40.0;
const TOP: f32 = 40.0;
const WIDE: f32 = 248.0;

/// One piece over a grey page, over upright stripes on page 1, or over one colour.
fn one(state: &State, high: f32) -> El {
    let stripes = (0..82_u8).map(|i| {
        let fill = match (state.page, i % 2) {
            (0, _) => grey(0.5),
            (2, _) => Color::srgb(0x00e8_c050),
            (3, _) => Color::srgb(0x0040_70d0),
            (_, 0) => Color::BLACK,
            _ => Color::WHITE,
        };
        rune::el().size(4.0, 380.0).fill(fill)
    });
    let mut group = state.glass.group("large");
    let piece = group.piece("one", state.quiet).size(WIDE, high);
    let piece = piece.radius(16.0).el();
    rune::el()
        .w_full()
        .h_full()
        .child(rune::row().children(stripes))
        .child(rune::row().absolute(LEFT, TOP).child(group.el(piece)))
}

fn low(state: &State) -> El {
    one(state, 64.0)
}

fn high(state: &State) -> El {
    one(state, 300.0)
}

fn rig(view: View, page: usize, glass: Glass) -> Option<Rig> {
    let mut rig = Rig::new((328.0, 380.0), 1.0, |s| {
        s.view = view;
        s.page = page;
        s.quiet = glass;
    })?;
    rig.arrive();
    Some(rig)
}

fn both() -> [Glass; 2] {
    [
        Glass::regular(grey(0.13), grey(0.93)),
        Glass::regular(grey(0.97), grey(0.09)),
    ]
}

/// Words under the words of a menu must not be read beside them, while a bar still shows a little
/// of them.
#[test]
fn a_large_piece_scatters_what_is_under_its_middle() {
    // The largest difference between two points of a line through the middle, at `y` in the piece.
    let spread = |glass, view: View, y: f32| {
        let picture = rig(view, 1, glass)?.picture();
        let line = (0..64_u8).map(|i| picture.level(LEFT + 92.0 + f32::from(i), TOP + y));
        let ends = line.fold([f32::MAX, f32::MIN], |[l, h], v| [l.min(v), h.max(v)]);
        Some(ends[1] - ends[0])
    };
    for glass in both() {
        let (Some(bar), Some(menu)) = (spread(glass, low, 32.0), spread(glass, high, 150.0)) else {
            return;
        };
        assert!(bar > 5.0, "a bar is as clear as {bar}");
        assert!(menu < 0.4 * bar, "{menu} against {bar}");
    }
    // Under a symbol there is nothing to mix up, so a large button is as clear as a small one.
    let button = Glass::icon(grey(0.13), grey(0.93));
    let [low, high] = [(low as View, 32.0), (high, 150.0)].map(|(view, y)| spread(button, view, y));
    let (Some(low), Some(high)) = (low, high) else {
        return;
    };
    assert!(high > 0.8 * low && low > 5.0, "{high} against {low}");
}

/// The light on the shoulder ends before the corners do. Were it deeper, the light of two sides
/// would meet in a line from each corner to the middle.
#[test]
fn the_light_of_two_sides_does_not_meet() {
    for glass in both() {
        let Some(mut rig) = rig(high, 0, glass) else {
            return;
        };
        let picture = rig.picture();
        let deep = 26.0;
        let sides = [
            (LEFT + 124.0, TOP + deep),
            (LEFT + deep, TOP + 150.0),
            (LEFT + 124.0, TOP + 300.0 - deep),
            (LEFT + WIDE - deep, TOP + 150.0),
        ]
        .map(|(x, y)| picture.level(x, y));
        let most = sides.into_iter().fold(f32::MIN, f32::max);
        let least = sides.into_iter().fold(f32::MAX, f32::min);
        assert!(most - least < 2.0, "{sides:?}");
    }
}

/// A menu lies higher than a bar, and its shadow says so.
#[test]
fn the_shadow_of_a_large_piece_falls_farther() {
    let glass = Glass::regular(grey(0.97), grey(0.09));
    let shade = |view: View, high: f32| {
        let picture = rig(view, 0, glass)?.picture();
        let page = picture.level(8.0, 370.0);
        Some([4.0, 14.0].map(|below| page - picture.level(LEFT + 124.0, TOP + high + below)))
    };
    let (Some(bar), Some(menu)) = (shade(low, 64.0), shade(high, 300.0)) else {
        return;
    };
    assert!(menu[0] > 1.15 * bar[0], "{menu:?} against {bar:?}");
    assert!(menu[1] > 1.6 * bar[1], "{menu:?} against {bar:?}");
}

/// A yellow that only gets darker is an olive, which looks like dirt on the glass.
#[test]
fn dark_glass_turns_yellow_into_amber_and_leaves_the_rest() {
    // The colour under the middle of a bar, and beside it.
    let at = |glass, page: usize| {
        let picture = rig(low, page, glass)?.picture();
        let points = [(LEFT + 124.0, TOP + 32.0), (8.0, 370.0)];
        Some(points.map(|(x, y)| picture.at(x, y).map(f32::from)))
    };
    // How green a yellow is: 0 is a red and 1 as much green as red.
    let green = |[r, g, b]: [f32; 3]| (g - b) / (r - b);
    let [dark, light] = both();
    let (Some([under, page]), Some([pale, _])) = (at(dark, 2), at(light, 2)) else {
        return;
    };
    assert!(green(under) < green(page) - 0.06, "{under:?} on {page:?}");
    assert!(under[1] > under[2] + 8.0, "no red either: {under:?}");
    assert!(green(pale) > green(page) - 0.05, "{pale:?} on {page:?}");
    let (Some([plain, _]), Some([blue, _])) = (at(dark, 0), at(dark, 3)) else {
        return;
    };
    let [r, g, b] = plain;
    assert!((r - g).abs() < 1.5 && (g - b).abs() < 1.5, "{plain:?}");
    let [r, g, b] = blue;
    assert!(b > g && g > r, "{blue:?}");
}
