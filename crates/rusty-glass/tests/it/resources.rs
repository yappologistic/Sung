//! What the glass holds on the graphics device, and what it may read there.

use rune::compose::CacheTrim;
use rune::{Color, El};

use crate::rig::{Rig, State};

const SIZE: (f32, f32) = (420.0, 300.0);

/// Upright stripes, so that a lens that looks somewhere else shows something else.
fn stripes() -> El {
    let colours = [
        0x00ef_476f,
        0x00ff_d166,
        0x0006_d6a0,
        0x0011_8ab2,
        0x0007_3b4c,
    ];
    let stripe = |colour| rune::el().size(7.0, SIZE.1).fill(Color::srgb(colour));
    let row = rune::row().children(colours.into_iter().cycle().take(60).map(stripe));
    row.absolute(0.0, 0.0)
}

fn window(children: impl IntoIterator<Item = El>) -> El {
    rune::el()
        .w_full()
        .h_full()
        .child(stripes())
        .children(children)
}

/// A button by itself in a wide group, and on page 1 with another one far away in it.
fn company(state: &State) -> El {
    let mut group = state.glass.group("company");
    let mut place = |key: &str, x: f32| {
        let piece = group.piece(key, state.quiet).size(48.0, 48.0).pill();
        piece.el().absolute(x, 100.0)
    };
    let mut all = vec![place("near", 90.0)];
    if state.page == 1 {
        all.push(place("far", 340.0));
    }
    let whole = rune::el().w_full().h_full().children(all);
    let glass = group.el(whole).absolute(0.0, 0.0).w_full().h_full();
    window([glass])
}

/// Four groups: of all shapes on page 0, of one size on page 1, and none on page 2.
fn several(state: &State) -> El {
    let sizes = match state.page {
        0 => [(360.0, 40.0), (40.0, 220.0), (48.0, 48.0), (200.0, 90.0)],
        1 => [(80.0, 40.0); 4],
        _ => return window([]),
    };
    let groups = sizes.into_iter().zip(0_u8..).map(|((w, h), index)| {
        let mut group = state.glass.group(&format!("group {index}"));
        let piece = group.piece("one", state.quiet).size(w, h).radius(20.0);
        let piece = piece.el();
        let glass = group.el(piece);
        let at = f32::from(index) * 20.0;
        rune::row().absolute(30.0 + at, 30.0 + at).child(glass)
    });
    window(groups)
}

/// A menu that comes out of a button.
fn menu(state: &State) -> El {
    let mut group = state.glass.group("menu");
    let button = group.piece("button", state.quiet).size(48.0, 48.0).pill();
    let button = button.el();
    let list = group.piece("list", state.quiet).size(200.0, 180.0);
    let list = list.radius(16.0).behind("button").opens().shown(state.out);
    let column = rune::col().gap(8.0).child(button).child(list.el());
    window([rune::row().absolute(30.0, 30.0).child(group.el(column))])
}

/// A group in which nothing is shown but what comes out of an ordinary button.
fn alone(state: &State) -> El {
    let mut group = state.glass.group("alone");
    let button = group.piece("button", state.quiet).size(48.0, 48.0).pill();
    let button = button.shown(false).el();
    let list = group.piece("list", state.quiet).size(200.0, 180.0);
    let list = list.radius(16.0).behind("button").opens().shown(state.out);
    let column = rune::col().gap(8.0).child(button).child(list.el());
    window([rune::row().absolute(30.0, 30.0).child(group.el(column))])
}

/// One piece over everything and far beyond it.
fn vast(state: &State) -> El {
    let mut group = state.glass.group("vast");
    let piece = group.piece("one", state.quiet).size(20_000.0, 9_000.0);
    let piece = piece.radius(300.0).el();
    window([rune::row().absolute(-500.0, -40.0).child(group.el(piece))])
}

fn bytes(rig: &Rig) -> u64 {
    rig.pass.borrow().texture_bytes()
}

/// Two chains in half floats that cover `w` by `h` pixels at half the size.
fn chains(w: u64, h: u64) -> u64 {
    let half = |v: u64| (v / 2).next_multiple_of(32);
    half(w) * half(h) * 8 * 2 * 4 / 3
}

mod screens {
    use super::*;

    /// Every copy of the window ends a pass and begins another one. What shows no glass needs none,
    /// and the view does not run again to say so when the last of it has gone.
    #[test]
    fn a_group_without_glass_does_not_copy_the_window() {
        let Some(mut rig) = Rig::new(SIZE, 1.0, |s| s.view = alone) else {
            return;
        };
        let copies = |rig: &mut Rig, frames| {
            let before = rig.copies.get();
            rig.frames(frames);
            rig.copies.get() - before
        };
        assert_eq!(copies(&mut rig, 5), 0, "it is closed from the start");
        let closed = rig.picture();
        for _ in 0..2 {
            rig.stepper.update(|state, _| state.out = true);
            rig.frames(1);
            // It is there from the first frame in which there is anything of it.
            assert_eq!(copies(&mut rig, 5), 5);
            rig.settle();
            assert_eq!(copies(&mut rig, 5), 5, "it is open");
            assert!(rig.picture() != closed);
            rig.stepper.update(|state, _| state.out = false);
            assert_eq!(copies(&mut rig, 3), 3, "it is on its way back");
            let views = rig.stepper.state().views.get();
            rig.settle();
            assert_eq!(copies(&mut rig, 5), 0, "it has gone");
            assert_eq!(rig.stepper.state().views.get(), views);
            assert!(rig.picture() == closed);
        }
    }

    /// The rim of a small piece shows what lies on its other side and beyond. That has to be the
    /// picture there, wherever the other pieces of the group are. What they do decide a little is how
    /// deep the shadow around it is, which a group has in common.
    #[test]
    fn what_a_lens_shows_does_not_depend_on_other_pieces() {
        for scale in [1.0, 2.0] {
            let shot = |page| {
                let mut rig = Rig::new(SIZE, scale, |s| {
                    s.view = company;
                    s.page = page;
                })?;
                rig.arrive();
                Some(rig.picture())
            };
            let (Some(alone), Some(with)) = (shot(0), shot(1)) else {
                return;
            };
            for y in 0..200_u16 {
                for x in 0..240_u16 {
                    let (x, y) = (f32::from(x), f32::from(y));
                    let (a, b) = (alone.at(x, y), with.at(x, y));
                    let inside = (x + 0.5 - 114.0).hypot(y + 0.5 - 124.0) < 23.0;
                    let most = if inside { 1 } else { 4 };
                    let same = a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= most);
                    assert!(same, "{a:?} and {b:?} at {x}, {y} and scale {scale}");
                }
            }
        }
    }

    #[test]
    fn groups_of_one_size_share_their_textures() {
        let Some(mut rig) = Rig::new(SIZE, 1.0, |s| {
            s.view = several;
            s.page = 1;
        }) else {
            return;
        };
        rig.frames(250);
        let held = bytes(&rig);
        // The piece, what its lens reads around it, and the grid on both sides.
        assert!(held <= chains(80 + 2 * 64, 40 + 2 * 64), "{held}");
    }

    /// The last step up is the dearest, and behind a large piece on a dense screen nobody sees it.
    #[test]
    fn a_wide_blur_does_without_its_largest_texture() {
        let Some(mut rig) = Rig::new(SIZE, 2.0, |s| (s.view, s.out) = (menu, true)) else {
            return;
        };
        rig.arrive();
        // With it the second chain would be as large as the first.
        let both = chains(2 * 200 + 2 * 64, 2 * 236 + 2 * 64);
        let held = bytes(&rig);
        // How much detail there is takes a texture that is a thirty-second of the first.
        let detail = both * 3 / 8 / 32;
        assert!(
            held > both / 2 && held <= both * 5 / 8 + detail,
            "{held} of {both}"
        );
    }

    /// A window at rest draws no frame in which textures could go by themselves.
    #[test]
    fn a_window_at_rest_gives_back_what_it_does_not_show() {
        let Some(mut rig) = Rig::new(SIZE, 1.0, |s| s.view = several) else {
            return;
        };
        let trim = |rig: &Rig, trim| rig.pass.borrow_mut().trim_caches(trim);
        let held = bytes(&rig);
        assert!(held > 0);
        assert!(!trim(&rig, CacheTrim::Rest { all: false }), "it is shown");
        assert_eq!(bytes(&rig), held);
        rig.stepper.update(|state, _| state.page = 2);
        rig.frames(1);
        assert!(trim(&rig, CacheTrim::Rest { all: false }));
        assert_eq!(bytes(&rig), 0);
        rig.stepper.update(|state, _| state.page = 0);
        rig.frames(1);
        assert!(trim(&rig, CacheTrim::Rest { all: true }));
        assert_eq!(bytes(&rig), 0);
        rig.frames(1);
        assert_eq!(bytes(&rig), held);
        assert!(trim(&rig, CacheTrim::MemoryWarning { all: false }));
        assert_eq!(bytes(&rig), 0);
    }

    #[test]
    fn a_menu_that_opens_again_finds_its_textures() {
        let Some(mut rig) = Rig::new(SIZE, 1.0, |s| s.view = menu) else {
            return;
        };
        let mut most = 0;
        for round in 0..6 {
            rig.stepper.update(|state, _| state.out = !state.out);
            for _ in 0..30 {
                rig.frames(1);
                let held = bytes(&rig);
                assert!(round < 2 || held == most, "{held} after {most}");
                most = most.max(held);
            }
        }
        // No more than two sizes on the way up.
        assert!(most <= 2 * chains(200 + 72, 236 + 72), "{most}");
    }

    /// The device refuses, with a panic here, whatever is out of its limits.
    #[test]
    fn a_target_of_any_size_can_be_painted() {
        for view in [vast as fn(&State) -> El, company, several, menu] {
            let Some(mut rig) = Rig::new(SIZE, 1.0, |s| s.view = view) else {
                return;
            };
            rig.stepper.update(|state, _| state.out = true);
            for (w, h, scale) in [
                (1_u16, 1_u16, 1.0_f32),
                (1, 300, 1.0),
                (8192, 40, 1.0),
                (40, 8192, 1.0),
                (420, 300, 0.25),
                (420, 300, 8.0),
                (3, 3, 1.0),
            ] {
                let size = (f32::from(w), f32::from(h));
                rig.stepper.resize(size, scale).unwrap();
                rig.frames(2);
                let (w, h) = rig.stepper.pixel_size();
                // Rounded up on both sides. No more sets than the painter keeps at a time.
                let whole = chains(u64::from(w) + 128, u64::from(h) + 128);
                // What the last size needed goes, so that this is what this one takes.
                let rest = CacheTrim::Rest { all: true };
                rig.pass.borrow_mut().trim_caches(rest);
                rig.frames(1);
                let held = bytes(&rig);
                assert!(held <= 4 * whole, "{held} in {w} by {h}");
            }
        }
    }
}
