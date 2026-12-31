//! What the painter keeps between frames must not be seen: textures, uniforms and bind groups
//! under any number of groups, sizes and scales, and after the device lost it all.

use rune::{CacheTrim, Color, El};
use rusty_glass::{Env, Glass};

use crate::history::below;
use crate::rig::{Dice, Rig, State, grey};
use crate::soak::soak;

/// `page` groups of many sizes over stripes, so that more of them are there than textures are kept.
fn many(state: &State) -> El {
    let stripe = |index: u8| {
        let at = f32::from(index) * 12.0;
        let stripe = rune::el().absolute(at, 0.0).size(6.0, 2000.0);
        stripe.fill([Color::BLACK, Color::srgb(0x00c0_3020)][usize::from(index % 2)])
    };
    let mut page = rune::el().w_full().h_full().fill(Color::WHITE);
    page = page.children((0..60).map(stripe));
    let sizes = [40.0_f32, 200.0, 64.0, 120.0, 30.0, 260.0, 90.0];
    for index in 0..state.page {
        let (wide, high) = (sizes[index % 7], sizes[(index * 3 + 1) % 7]);
        let mut group = state.glass.group(&format!("group {index}"));
        let first = group.piece("first", state.quiet).size(wide, high);
        let first = first.radius(16.0).el();
        let second = group.piece("second", state.quiet).size(48.0, 48.0);
        let second = second.pill().behind("first").shown(state.out).el();
        let both = rune::row().gap(8.0).child(first).child(second);
        #[expect(clippy::cast_precision_loss, reason = "a handful of groups")]
        let at = index as f32 * 31.0;
        page = page.child(group.el(both).absolute(at, at * 0.7));
    }
    page
}

/// Bars that turn with a page of one grey. `out` says whether they have another glass to turn to,
/// `page` holds the grey in its last bit and the number of bars in the others.
fn turning(state: &State) -> El {
    let bright = state.page % 2 == 1;
    let page = grey(if bright { 1.0 } else { 0.0 });
    let mut page = rune::el().w_full().h_full().fill(page);
    for index in 0..state.page / 2 {
        let mut group = state.glass.group(&format!("bar {index}"));
        let dark = Glass::regular(grey(0.12), grey(0.95));
        let mut bar = group.piece("bar", dark).size(200.0, 40.0).pill();
        if state.out {
            bar = bar.adapts(Glass::regular(grey(0.97), grey(0.08)));
        }
        let bar = bar.el();
        #[expect(clippy::cast_precision_loss, reason = "a handful of groups")]
        let top = index as f32 * 48.0;
        page = page.child(group.el(bar).absolute(4.0, top));
    }
    page
}

/// Whether the ink of a bar is that of light glass.
fn light(rig: &Rig, index: usize) -> bool {
    let group = rig.stepper.state().glass.group(&format!("bar {index}"));
    group.ink("bar").unwrap().get().g < 0.18
}

/// Draws one frame and then, as a window does, only as long as one is asked for.
fn rest(rig: &mut Rig) {
    for _ in 0..240 {
        rig.frames(1);
        rig.collect();
        if !rig.moving() {
            return;
        }
    }
    panic!("it asks for frames for ever");
}

fn bars(page: usize) -> Option<Rig> {
    Rig::new((240.0, 200.0), 1.0, |state| {
        (state.view, state.out, state.page) = (turning, true, page);
        state.env = Some(Env::default());
    })
}

/// Upright stripes of five colours under one group that lies over the whole window.
fn striped(all: Vec<El>, group: rusty_glass::Group) -> El {
    let colours = [
        0x00ef_476f,
        0x00ff_d166,
        0x0006_d6a0,
        0x0011_8ab2,
        0x0007_3b4c,
    ];
    let stripe = |colour| rune::el().size(7.0, SIZE.1).fill(Color::srgb(colour));
    let row = rune::row().children(colours.into_iter().cycle().take(60).map(stripe));
    let glass = group.el(rune::el().w_full().h_full().children(all));
    rune::el()
        .w_full()
        .h_full()
        .child(row.absolute(0.0, 0.0))
        .child(glass.absolute(0.0, 0.0).w_full().h_full())
}

/// A small button in a wide group, and on page 1 with another one far away in it.
fn company(state: &State) -> El {
    let mut group = state.glass.group("company");
    let mut place = |key: &str, x: f32| {
        let piece = group.piece(key, state.quiet).size(48.0, 48.0).pill();
        let piece = piece.label(key).on_press(|_: &mut State| {});
        piece.el().absolute(x, 100.0)
    };
    let mut all = vec![place("near", 90.0)];
    if state.page == 1 {
        all.push(place("far", 340.0));
    }
    striped(all, group)
}

/// A panel over the stripes, `round` pixels farther to the right.
fn shifted(state: &State) -> El {
    let mut group = state.glass.group("shifted");
    let piece = group.piece("panel", state.quiet).size(200.0, 160.0);
    let right = 80.0 + f32::from(u8::try_from(state.round).unwrap());
    let piece = piece.radius(24.0).el().absolute(right, 60.0);
    striped(vec![piece], group)
}

/// A large panel over a page that is black on the left and white on the right.
fn halves(state: &State) -> El {
    let mut group = state.glass.group("halves");
    let panel = group.piece("panel", state.quiet).size(380.0, 260.0);
    let panel = panel.radius(24.0).el();
    let page = rune::el().w_full().h_full().fill(Color::WHITE);
    let dark = rune::el().size(210.0, SIZE.1).fill(Color::BLACK);
    page.child(dark.absolute(0.0, 0.0))
        .child(group.el(panel).absolute(20.0, 20.0))
}

const SIZE: (f32, f32) = (420.0, 300.0);

mod screens {
    use super::*;

    /// Under a press the lens looks farther than at rest. There has to be the picture that is
    /// there, and not the last row of what happened to be copied, which other pieces decide. They
    /// do decide a little how deep the shadow around it is, which a group has in common.
    #[test]
    fn what_a_held_lens_shows_does_not_depend_on_other_pieces() {
        let shot = |page| {
            let mut rig = Rig::new(SIZE, 2.0, |s| (s.view, s.page) = (company, page))?;
            let still = rig.picture();
            rig.press("near");
            rig.settle();
            let held = rig.picture();
            assert!(still != held, "it is not held");
            Some(held)
        };
        let (Some(alone), Some(with)) = (shot(0), shot(1)) else {
            return;
        };
        for y in 0..400 {
            for x in 0..480 {
                let (a, b) = (alone.pixel(x, y), with.pixel(x, y));
                // The button has its middle at 114, 124 and a radius of 27 points while it is held,
                // two pixels each.
                let away = x.abs_diff(228).pow(2) + y.abs_diff(248).pow(2);
                let most = if away < 53 * 53 { 1 } else { 4 };
                let same = a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= most);
                assert!(same, "{a:?} and {b:?} at {x}, {y}");
            }
        }
    }

    /// The blur is made of coarse texels. If they moved with the glass, what is seen through it
    /// would crawl.
    #[test]
    fn frost_stands_still_while_the_glass_over_it_moves() {
        let Some(mut rig) = Rig::new(SIZE, 1.0, |s| {
            s.view = shifted;
            s.env = Some(Env {
                strength: 0.25,
                ..Env::default()
            });
        }) else {
            return;
        };
        let mut shot = |round: usize| {
            rig.stepper.update(|state, _| state.round = round);
            rig.arrive();
            rig.picture()
        };
        let first = shot(0);
        for round in 1..12 {
            let next = shot(round);
            for x in 160..230 {
                // Not one step: over these stripes the crawl is one step, and an eye finds it.
                let (a, b) = (first.pixel(x, 140), next.pixel(x, 140));
                assert_eq!(a, b, "at {x} after {round}");
            }
        }
    }

    /// The number of steps follows the scale, and a wide blur leaves out some of them. None of that
    /// may show: an edge behind the glass is as soft in points on every screen.
    #[test]
    fn frost_is_as_wide_at_every_scale() {
        let slope = |scale: u8| {
            let mut rig = Rig::new(SIZE, f32::from(scale), |s| {
                s.view = halves;
                s.env = Some(Env {
                    strength: 0.25,
                    ..Env::default()
                });
            })?;
            rig.arrive();
            let picture = rig.picture();
            let pixels = usize::from(scale);
            // The mean of the pixels that make up a point.
            let at = |point: usize| {
                let all = (point * pixels..).take(pixels);
                let sum: u16 = all
                    .map(|x| u16::from(picture.pixel(x, 150 * pixels)[1]))
                    .sum();
                f32::from(sum) / f32::from(scale)
            };
            Some((60..360).map(at).collect::<Vec<_>>())
        };
        let Some(first) = slope(1) else { return };
        for scale in [2, 3] {
            let next = slope(scale).unwrap();
            let apart = first.iter().zip(&next).map(|(a, b)| (a - b).abs());
            let most = apart.fold(0.0, f32::max);
            println!("{scale}: {most}");
            assert!(most <= 5.0, "{most} levels at {scale}");
        }
    }

    #[test]
    fn a_page_that_changes_as_the_card_goes_is_read() {
        let Some(mut rig) = bars(2) else { return };
        rest(&mut rig);
        for bright in [true, false, true] {
            rig.stepper
                .update(|state, _| state.page = 2 + usize::from(bright));
            rig.pass.borrow_mut().release_gpu();
            rest(&mut rig);
            assert_eq!(light(&rig, 0), bright, "it did not see the page change");
        }
    }

    /// The memory for a reading was made for a smaller one, on a screen of another density.
    #[test]
    fn a_page_is_read_as_well_on_a_denser_screen() {
        let Some(mut rig) = bars(4) else { return };
        rest(&mut rig);
        for (scale, bright) in [(3.0, true), (1.0, false)] {
            rig.stepper.resize((240.0, 200.0), scale).unwrap();
            rig.stepper
                .update(|state, _| state.page = 4 + usize::from(bright));
            rest(&mut rig);
            let found = [light(&rig, 0), light(&rig, 1)];
            assert_eq!(found, [bright; 2], "at {scale}");
        }
    }

    /// With increased contrast nothing is seen through the glass, and the blur is left out. The
    /// steps down that the light behind it is read from are not.
    #[test]
    fn glass_that_nobody_sees_through_still_turns_with_the_page() {
        let Some(mut rig) = bars(2) else { return };
        rig.stepper.update(|state, _| {
            state.env = Some(Env {
                increased_contrast: true,
                ..Env::default()
            });
        });
        for bright in [true, false, true] {
            rig.stepper
                .update(|state, _| state.page = 2 + usize::from(bright));
            rest(&mut rig);
            assert_eq!(light(&rig, 0), bright);
        }
    }

    #[test]
    fn a_piece_that_may_turn_again_starts_in_its_own_glass() {
        let Some(mut rig) = bars(3) else { return };
        rest(&mut rig);
        assert!(light(&rig, 0));
        // A reading is on its way as the other glass is taken from it.
        rig.stepper.update(|state, _| state.round += 1);
        rig.frames(1);
        rig.stepper.update(|state, _| state.out = false);
        rest(&mut rig);
        assert!(!light(&rig, 0), "it kept what is no longer its own");
        rig.stepper
            .update(|state, _| (state.page, state.out) = (2, true));
        for frame in 0..30 {
            let group = rig.stepper.state().glass.group("bar 0");
            let ink = group.ink("bar").unwrap().get();
            assert_eq!(
                ink,
                grey(0.95),
                "it turns over a dark page in frame {frame}"
            );
            rig.frames(1);
            rig.collect();
        }
    }

    #[test]
    fn bars_that_turn_forget_their_past() {
        let Some(mut rig) = bars(2) else { return };
        let mut dice = Dice::new(29);
        for round in 0..TURNS {
            for _ in 0..5 {
                let (page, out) = (below(&mut dice, 10), dice.next() < 0.7);
                match below(&mut dice, 7) {
                    0..=2 => rig.stepper.update(|state, _| state.page = page),
                    3 => rig.stepper.update(|state, _| state.out = out),
                    4 => {
                        let size = [(240.0, 200.0), (30.0, 20.0), (2.0, 2.0)][below(&mut dice, 3)];
                        let scale = [1.0, 1.5][below(&mut dice, 2)];
                        rig.stepper.resize(size, scale).unwrap();
                    }
                    5 => {
                        let trim = CacheTrim::Rest { all: out };
                        rig.pass.borrow_mut().trim_caches(trim);
                    }
                    _ => rig.pass.borrow_mut().release_gpu(),
                }
                for _ in 0..below(&mut dice, 4) {
                    rig.frames(1);
                    if below(&mut dice, 2) == 0 {
                        rig.collect();
                    }
                }
            }
            let page = 2 + below(&mut dice, 8);
            rig.stepper.resize((240.0, 200.0), 1.0).unwrap();
            rig.stepper
                .update(|state, _| (state.page, state.out) = (page, true));
            rest(&mut rig);
            for index in 0..page / 2 {
                assert_eq!(light(&rig, index), page % 2 == 1, "bar {index} in {round}");
            }
        }
    }

    #[test]
    fn soak_glass_that_turns_leaves_nothing() {
        let Some(mut rig) = bars(2) else { return };
        soak(150, |round| {
            rig.stepper.update(|state, _| {
                state.page = (round * 7) % 10;
                state.out = round % 5 != 0;
            });
            rig.frames(1 + round % 4);
            if round % 11 == 0 {
                rig.pass.borrow_mut().release_gpu();
            }
            rig.collect();
        });
    }

    #[test]
    fn the_past_of_the_painter_does_not_show() {
        let Some(mut rig) = Rig::new(SIZE, 1.0, |state| state.view = many) else {
            return;
        };
        let mut dice = Dice::new(11);
        for round in 0..ROUNDS {
            for _ in 0..6 {
                let (count, out) = (below(&mut dice, 9), dice.next() < 0.5);
                match below(&mut dice, 6) {
                    0 | 1 => rig.stepper.update(|state, _| state.page = count),
                    2 => rig.stepper.update(|state, _| state.out = out),
                    3 => {
                        let size = [SIZE, (90.0, 700.0), (900.0, 60.0), (2.0, 2.0)];
                        let scale = [1.0, 1.25, 2.0][below(&mut dice, 3)];
                        let size = size[below(&mut dice, 4)];
                        rig.stepper.resize(size, scale).unwrap();
                    }
                    4 => {
                        let trim = CacheTrim::Rest { all: out };
                        rig.pass.borrow_mut().trim_caches(trim);
                    }
                    _ => rig.pass.borrow_mut().release_gpu(),
                }
                rig.frames(below(&mut dice, 4));
            }
            let scale = [1.0, 1.5][round % 2];
            rig.stepper.resize(SIZE, scale).unwrap();
            rig.settle();
            rig.frames(2);
            let (page, out) = (rig.stepper.state().page, rig.stepper.state().out);
            let mut fresh = Rig::new(SIZE, scale, |state| {
                (state.view, state.page, state.out) = (many, page, out);
            })
            .unwrap();
            fresh.settle();
            fresh.frames(2);
            let old = rig.stepper.read_rgba_buffer().unwrap();
            let new = fresh.stepper.read_rgba_buffer().unwrap();
            assert_eq!((old.width, old.height), (new.width, new.height));
            let off = old.bytes.iter().zip(&new.bytes);
            let off = off.map(|(a, b)| a.abs_diff(*b)).max();
            assert!(off < Some(3), "{off:?} in round {round} with {page} groups");
        }
    }
}

const ROUNDS: usize = 12;
const TURNS: usize = 30;
