//! The glass as an optical thing, measured in pixels: how bright it is over any page, how soft the
//! page is in it, and that its rim shows neither streaks nor a seam. The numbers are measured in
//! Apple's film of its own glass
//! (<https://developer.apple.com/videos/play/wwdc2025/219/>, from 15:16 on).

use rune::{Color, El};
use rusty_glass::{Env, Glass};

use crate::rig::{Picture, Rig, State, grey};

const SIZE: (f32, f32) = (400.0, 360.0);
const GREYS: usize = 17;

/// Colours of a page, and what they were behind dark glass in Apple's film (from 14:00 on).
const COLOURS: [[[u8; 3]; 2]; 6] = [
    [[67, 154, 43], [42, 116, 23]],
    [[194, 138, 24], [140, 92, 0]],
    [[183, 83, 17], [144, 58, 0]],
    [[160, 19, 36], [142, 18, 33]],
    [[99, 24, 104], [91, 24, 95]],
    [[6, 122, 165], [0, 98, 136]],
];

/// What is under the glass, by `State::round`: a grey, or lines two points wide that are black on
/// white under light glass and white on black under dark glass.
fn ground(state: &State) -> El {
    let whole = || rune::el().absolute(0.0, 0.0).w_full().h_full();
    if state.round < GREYS {
        #[expect(clippy::cast_precision_loss, reason = "a small number")]
        return whole().fill(grey(state.round as f32 / (GREYS - 1) as f32));
    }
    if let Some([page, _]) = COLOURS.get(state.round.wrapping_sub(GREYS + 2)) {
        let [r, g, b] = page.map(u32::from);
        return whole().fill(Color::srgb(r << 16 | g << 8 | b));
    }
    let upright = state.round == GREYS;
    let [ink, page] = if state.page == 0 {
        [Color::BLACK, Color::WHITE]
    } else {
        [Color::WHITE, Color::BLACK]
    };
    whole().fill(page).children((0..50_u8).map(|line| {
        let at = f32::from(line) * 8.0;
        let line = rune::el().fill(ink);
        if upright {
            line.absolute(at, 0.0).size(2.0, SIZE.1)
        } else {
            line.absolute(0.0, at).size(SIZE.0, 2.0)
        }
    }))
}

fn over(state: &State, [width, height, radius]: [f32; 3]) -> El {
    let mut group = state.glass.group("one");
    let piece = group.piece("one", state.quiet).size(width, height);
    let piece = piece.radius(radius).el();
    let glass = group.el(rune::row().child(piece));
    let at = [(SIZE.0 - width) * 0.5, (SIZE.1 - height) * 0.5];
    rune::el()
        .w_full()
        .h_full()
        .child(ground(state))
        .child(rune::row().absolute(at[0], at[1]).child(glass))
}

const BAR: [f32; 3] = [240.0, 48.0, 24.0];
const PANEL: [f32; 3] = [280.0, 280.0, 28.0];

fn rig(view: fn(&State) -> El) -> Option<Rig> {
    Rig::new(SIZE, 1.0, |state| state.view = view)
}

fn show(rig: &mut Rig, round: usize, glass: Glass, strength: f32) -> Picture {
    let dark = glass.ink().r > 0.5;
    rig.stepper.update(move |state, _| {
        state.page = usize::from(dark);
        state.round = round;
        state.quiet = glass;
        state.env = Some(Env {
            strength,
            ..Env::default()
        });
    });
    rig.arrive();
    rig.picture()
}

fn light() -> (Color, Color) {
    (grey(0.95), grey(0.11))
}

fn dark() -> (Color, Color) {
    (grey(0.12), grey(0.93))
}

/// A brighter page never makes the glass darker. A picture would be seen as its own negative there.
#[test]
fn glass_follows_the_page_from_black_to_white() {
    let Some(mut rig) = rig(|state| over(state, BAR)) else {
        return;
    };
    for (tone, ink) in [light(), dark()] {
        for glass in [Glass::regular(tone, ink), Glass::icon(tone, ink)] {
            for glass in [glass, glass.prominent()] {
                for strength in [0.25, 0.5, 1.0] {
                    let levels: Vec<f32> = (0..GREYS)
                        .map(|page| show(&mut rig, page, glass, strength).level(200.5, 180.5))
                        .collect();
                    // The dither adds one level at most.
                    let rises = levels.windows(2).all(|pair| pair[1] >= pair[0] - 1.0);
                    assert!(rises, "at {strength}: {levels:?}");
                    assert!(levels[GREYS - 1] > levels[0] + 10.0, "{levels:?}");
                }
            }
        }
    }
}

/// Light glass over black is 144 of 255 and over white 254, in one line between them.
#[test]
fn light_glass_is_as_bright_as_it_was_measured() {
    let Some(mut rig) = rig(|state| over(state, BAR)) else {
        return;
    };
    let (tone, ink) = light();
    for (page, expected) in [(0, 144.0), (12, 226.0), (16, 254.0)] {
        let level = show(&mut rig, page, Glass::regular(tone, ink), 0.5).level(200.5, 180.5);
        assert!(
            (level - expected).abs() < 14.0,
            "{level} on page {page}, and not {expected}"
        );
    }
}

/// The largest difference between two points beside each other along a line of `count` points.
fn contrast(picture: &Picture, from: [f32; 2], step: [f32; 2], count: u8) -> f32 {
    let line = (0..count).map(|i| {
        let along = f32::from(i);
        picture.level(from[0] + step[0] * along, from[1] + step[1] * along)
    });
    let ends = line.fold([f32::MAX, f32::MIN], |[low, high], v| {
        [low.min(v), high.max(v)]
    });
    ends[1] - ends[0]
}

/// The page is as soft in the rim as in the middle. A sharp rim around a soft middle was a comb of
/// streaks that ended in a seam.
#[test]
fn a_panel_has_neither_streaks_nor_a_seam() {
    let Some(mut rig) = rig(|state| over(state, PANEL)) else {
        return;
    };
    let [left, top] = [(SIZE.0 - PANEL[0]) * 0.5, (SIZE.1 - PANEL[1]) * 0.5];
    for (tone, ink) in [light(), dark()] {
        let glass = Glass::regular(tone, ink);
        for (round, across) in [(GREYS, false), (GREYS + 1, true)] {
            let picture = show(&mut rig, round, glass, 0.5);
            // Along the edge, over lines that meet it upright, this deep inside.
            let at = |deep: f32| {
                if across {
                    contrast(&picture, [left + deep, 140.5], [0.0, 1.0], 64)
                } else {
                    contrast(&picture, [160.5, top + deep], [1.0, 0.0], 64)
                }
            };
            let middle = at(140.5);
            for deep in 5..40_u8 {
                let here = at(f32::from(deep) + 0.5);
                assert!(
                    here < 1.6 * middle + 4.0,
                    "{here} at {deep} points, and {middle} in the middle"
                );
            }
        }
    }
}

/// Lines of the size of text lose most of their contrast under a bar as well, and are still seen.
#[test]
fn the_page_is_calm_under_words_and_not_gone() {
    let Some(mut rig) = rig(|state| over(state, BAR)) else {
        return;
    };
    for (tone, ink) in [light(), dark()] {
        let glass = Glass::regular(tone, ink);
        let picture = show(&mut rig, GREYS, glass, 0.5);
        let bar = contrast(&picture, [160.5, 180.5], [1.0, 0.0], 64);
        // How much of black and white the glass lets through at all.
        let [black, white] = [0, GREYS - 1].map(|page| {
            let picture = show(&mut rig, page, glass, 0.5);
            picture.level(200.5, 180.5)
        });
        let share = bar / (white - black);
        assert!((0.12..0.6).contains(&share), "{share}");
    }
}

/// A colour of the page is that colour in the glass, and about as strong.
#[test]
fn colours_come_through_as_they_were_measured() {
    let Some(mut rig) = rig(|state| over(state, BAR)) else {
        return;
    };
    let spread = |colour: [u8; 3]| {
        let least = colour.into_iter().min().unwrap_or(0);
        colour.map(|v| f32::from(v - least))
    };
    let widest = |colour: [f32; 3]| colour.into_iter().fold(0.0, f32::max);
    for (index, [_, film]) in COLOURS.into_iter().enumerate() {
        let (tone, ink) = dark();
        let picture = show(&mut rig, GREYS + 2 + index, Glass::regular(tone, ink), 0.5);
        let seen = picture.at(200.5, 180.5);
        let (ours, apples) = (spread(seen), spread(film));
        let strong = widest(ours) / widest(apples);
        assert!((0.65..1.2).contains(&strong), "{seen:?} and not {film:?}");
    }
}

/// Two pieces, each in a group of its own: left, top, width, height.
const LYING: [[f32; 4]; 2] = [[50.0, 60.0, 300.0, 64.0], [176.0, 230.0, 48.0, 48.0]];

/// The font of the words under the glass. How deep the shadow is depends on how heavy they are, and
/// each system has another font of its own.
static FONT: &[u8] = include_bytes!("../../../sung-assets/fonts/GoogleSansFlex.ttf");

/// A light page with a bar and a button on it, and words all over where `State::page` is not 0. Then
/// it is the scale in percent, and `State::round` how far they were scrolled, in pixels. Pale words
/// (`State::out`) are neither plain nor busy, and there the shadow is the most sensitive.
fn over_words(state: &State) -> El {
    let line = |index: u8| {
        let words = "Words that go on under the glass, and more of them that nobody reads";
        // Every ninth line is empty.
        let words = if index % 9 == 7 { "" } else { words };
        rune::text(words)
            .font(rune::TextStyle::new(14.0, 400.0).lh(24.0))
            .span_family(0..words.len(), "Google Sans Flex")
            .color(grey(if state.out { 0.6 } else { 0.1 }))
            .absolute(0.0, f32::from(index) * 24.0)
    };
    let page = rune::el().w_full().h_full().fill(grey(0.925));
    let page = if state.page == 0 {
        page
    } else {
        #[expect(clippy::cast_precision_loss, reason = "small numbers")]
        let scrolled = 90.0 + state.round as f32 * 100.0 / state.page as f32;
        let text = rune::el().absolute(4.0, -scrolled);
        page.child(text.children((0..32).map(line)))
    };
    LYING.iter().fold(page, |page, [left, top, width, height]| {
        let mut group = state.glass.group(&format!("at {top}"));
        let piece = group.piece("one", state.quiet).size(*width, *height);
        let piece = piece.pill().el();
        let glass = group.el(rune::row().child(piece));
        // A strip without words, on which the shadow can be measured.
        let strip = rune::el().absolute(0.0, top + height);
        page.child(strip.size(SIZE.0, 6.0).fill(grey(0.925)))
            .child(rune::row().absolute(*left, *top).child(glass))
    })
}

/// Levels that the page loses just under each piece: the mean of a row, or the dither would count.
fn shadows(picture: &Picture) -> [f32; 2] {
    LYING.map(|[left, top, width, height]| {
        let row = (0..64_u8).map(|i| {
            let x = left + width * 0.5 - 8.0 + f32::from(i) * 0.25;
            picture.level(2.25, top + height + 2.25) - picture.level(x, top + height + 2.25)
        });
        row.sum::<f32>() / 64.0
    })
}

/// Apple's glass "increases the opacity of its shadow when it is over text" and lowers it over a
/// solid light page (from 11:32 on). Over a plain page of 243 its bar takes 5 percent of the light
/// in its version 26 and 2 percent in 27. While words scroll it stays calm, from pixel to pixel.
#[test]
fn the_shadow_is_faint_on_a_plain_page_and_deep_over_words() {
    let looks = [
        (100, 1.0, false),
        (100, 1.0, true),
        (125, 1.25, true),
        (200, 2.0, false),
        (200, 2.0, true),
    ];
    rune::text::add_static_font(FONT);
    for (percent, scale, pale) in looks {
        let Some(mut rig) = Rig::new(SIZE, scale, |state| {
            (state.view, state.out) = (over_words, pale);
        }) else {
            return;
        };
        let (tone, ink) = light();
        let glass = Glass::regular(tone, ink);
        let mut seen = |page: usize, round: usize| {
            rig.stepper.update(move |state, _| {
                (state.page, state.round, state.quiet) = (page, round, glass);
            });
            rig.arrive();
            shadows(&rig.picture())
        };
        let plain = seen(0, 0);
        for faint in plain {
            // Both ends are pixels of whole levels, which each system rounds in its own way.
            assert!((3.5..15.0).contains(&faint), "{plain:?} at {scale}");
        }
        let film: Vec<_> = (0..110).map(|round| seen(percent, round)).collect();
        for piece in 0..2 {
            let depth: Vec<f32> = film.iter().map(|now| now[piece]).collect();
            let most = |apart: usize| {
                let pairs = depth.iter().zip(depth.iter().skip(apart));
                pairs.map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
            };
            let (jolt, change) = (most(1), most(10));
            let least = depth.iter().copied().fold(f32::MAX, f32::min);
            // Nobody sees two of 255.
            assert!(jolt <= 1.5, "{jolt} from a pixel to the next, at {scale}");
            assert!(change <= 5.0, "{change} over ten pixels, at {scale}");
            assert!(
                least > if pale { 1.2 } else { 3.0 } * plain[piece],
                "{least}, {plain:?} at {scale}"
            );
        }
    }
}

/// Every pixel that a piece of this size covers in the middle of the window, with how far inside of
/// its box it lies, in points.
fn covered(picture: &Picture, [width, height, _]: [f32; 3]) -> Vec<(f32, [u8; 3])> {
    let [left, top] = [(SIZE.0 - width) * 0.5, (SIZE.1 - height) * 0.5];
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a small piece"
    )]
    let [across, down] = [width, height].map(|v| v as u16);
    let places = (0..down).flat_map(|y| (0..across).map(move |x| [x, y]));
    places
        .map(|place| {
            let [x, y] = place.map(|v| f32::from(v) + 0.5);
            let inside = x.min(y).min(width - x).min(height - y);
            (inside, picture.at(left + x, top + y))
        })
        .collect()
}

/// How far apart the channels of a colour are.
fn colourful([r, g, b]: [u8; 3]) -> u8 {
    r.max(g).max(b) - r.min(g).min(b)
}

/// Apple's regular glass parts no colours, however hard the rim squeezes the page, and its clear
/// glass does so faintly (from 4:26 on).
#[test]
fn only_clear_glass_parts_the_colours_and_faintly() {
    let Some(mut rig) = rig(|state| over(state, BAR)) else {
        return;
    };
    for round in [GREYS, GREYS + 1] {
        for (tone, ink) in [light(), dark()] {
            let picture = show(&mut rig, round, Glass::regular(tone, ink), 1.0);
            let most = covered(&picture, BAR).into_iter();
            let most = most.map(|(_, colour)| colourful(colour)).max();
            assert!(most <= Some(3), "{most:?} on a page without colour");
        }
        let picture = show(&mut rig, round, Glass::clear(), 0.5);
        let most = covered(&picture, BAR).into_iter();
        let most = most.map(|(_, colour)| colourful(colour)).max();
        assert!(most > Some(10) && most < Some(90), "{most:?}");
    }
}

/// The light in the rim goes through the glass and has its colour. White light on a page of black
/// was a grey line around a coloured button.
#[test]
fn the_rim_of_coloured_glass_is_not_grey() {
    let Some(mut rig) = rig(|state| over(state, BAR)) else {
        return;
    };
    let lilac = Glass::regular(Color::srgb(0x00d0_bcff), Color::srgb(0x0038_1e72));
    let violet = Glass::regular(Color::srgb(0x0067_50a4), Color::WHITE);
    for glass in [lilac.prominent(), violet.prominent()] {
        for page in [0, 2, 8] {
            let picture = show(&mut rig, page, glass, 0.5);
            let middle = colourful(picture.at(200.5, 180.5));
            for y in [0.5, 1.5, 3.5, 44.5, 46.5, 47.5] {
                let colour = picture.at(200.5, 156.0 + y);
                assert!(
                    f32::from(colourful(colour)) > 0.45 * f32::from(middle),
                    "{colour:?} at {y} on page {page}, and {middle} in the middle"
                );
            }
        }
    }
}

const DISC: [f32; 3] = [32.0, 32.0, 16.0];

/// White light in the rim of dark glass on a white page would only blur its edge, and a dark line at
/// its sides would make a disc wider than it is high.
#[test]
fn a_dark_disc_on_a_bright_page_is_round_and_has_an_edge() {
    let Some(mut rig) = rig(|state| over(state, DISC)) else {
        return;
    };
    let (tone, ink) = dark();
    for glass in [
        Glass::regular(tone, ink),
        Glass::icon(tone, ink),
        Glass::clear(),
    ] {
        for page in [14, GREYS - 1] {
            let picture = show(&mut rig, page, glass, 0.5);
            let around = picture.level(4.5, 4.5);
            let middle = picture.level(200.5, 180.5);
            // How much of the way from the page to the glass is done.
            let share = |x: f32, y: f32| (around - picture.level(x, y)) / (around - middle);
            let length = |line: &dyn Fn(f32) -> f32| {
                let line = (0..48_u8).map(|i| line(f32::from(i) - 23.5));
                line.map(|v| v.clamp(0.0, 1.0)).sum::<f32>()
            };
            let wide = length(&|v| share(200.0 + v, 180.5));
            let high = length(&|v| share(200.5, 180.0 + v));
            assert!((wide - high).abs() < 1.6, "{wide} wide and {high} high");
            for side in [-14.5, 14.5] {
                let edge = share(200.5, 180.0 + side);
                assert!(edge > 0.7, "{edge} of the glass 1.5 points inside");
            }
        }
    }
}

/// A shadow so faint over a way so long would show as rings, each one level darker than the next.
#[test]
fn a_shadow_fades_without_rings() {
    let Some(mut rig) = Rig::new(SIZE, 2.0, |state| {
        state.view = |state| over(state, PANEL);
    }) else {
        return;
    };
    let (tone, ink) = light();
    let picture = show(&mut rig, 14, Glass::regular(tone, ink), 0.5);
    let bottom = f32::midpoint(SIZE.1, PANEL[1]);
    let mixed = (8..40_u8).filter(|row| {
        let y = bottom + f32::from(*row) * 0.5 + 0.25;
        contrast(&picture, [160.25, y], [0.5, 0.0], 64) > 0.0
    });
    assert!(mixed.count() > 24);
}

/// Glass with corners that are nearly square is no picture frame. A shade that reached farther in than
/// the corner is round would have a crease from there to the middle.
#[test]
fn the_shade_inside_of_the_rim_is_no_wider_than_the_corner_is_round() {
    let shade = |view: fn(&State) -> El| {
        let mut rig = Rig::new(SIZE, 2.0, |state| state.view = view)?;
        let (tone, ink) = light();
        let picture = show(&mut rig, 14, Glass::regular(tone, ink), 0.5);
        let top = (SIZE.1 - 120.0) * 0.5;
        // Mean of a row in the middle third, where neither side is near.
        let row = |down: f32| {
            let row = (0..120_u8).map(|i| picture.level(170.25 + f32::from(i) * 0.5, top + down));
            row.sum::<f32>() / 120.0
        };
        Some(row(40.25) - row(8.25))
    };
    let square = shade(|state| over(state, [200.0, 120.0, 4.0]));
    let round = shade(|state| over(state, [200.0, 120.0, 28.0]));
    if let (Some(square), Some(round)) = (square, round) {
        assert!(square < 0.25 * round, "{square} against {round}");
    }
}
