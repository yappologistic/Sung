//! What README promises to the eye, for every component, over any page: read from the pixels.

use rune::{Color, Cx, El, Key};
use rusty_glass::components::Ground;
use rusty_glass::material3::{Fill, Role, Seed, Style, state};
use rusty_glass::{Env, Glass, Selection, Stage};

use crate::audit_life::{KINDS, Kind, Window, part, view};
use crate::history::{Bare, FRAME, SIZE, below};
use crate::rig::{self, Dice, grey};

fn light([r, g, b]: [u8; 3]) -> f32 {
    let linear = |v: u8| Color::srgb(u32::from(v)).b;
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

fn contrast(a: [u8; 3], b: [u8; 3]) -> f32 {
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn pixels(picture: &[u8]) -> impl Iterator<Item = [u8; 3]> {
    picture
        .as_chunks::<4>()
        .0
        .iter()
        .map(|[b, g, r, _]| [*r, *g, *b])
}

/// A window with one component that shows all it has.
fn window(dice: &mut Dice, kind: Kind) -> Window {
    let pages = [Color::WHITE, Color::BLACK, dice.colour()];
    let mut one = part(dice, 0);
    one.kind = kind;
    (one.out, one.there, one.disabled) = (kind != Kind::Buttons || dice.next() < 0.5, true, false);
    one.count = 3 + below(dice, 2);
    one.size = below(dice, 3);
    (one.width, one.range, one.step) = (None, None, None);
    one.value = 0.4;
    let seed = Seed::new(dice.colour()).style(Style::ALL[below(dice, 6)]);
    Window {
        parts: vec![one],
        dark: dice.next() < 0.5,
        seed: Some(seed.contrast([-1.0, 0.0, 0.0, 0.5, 1.0][below(dice, 5)])),
        page: Some(pages[below(dice, 3)]),
        env: Env {
            reduced_motion: true,
            reduced_transparency: dice.next() < 0.2,
            increased_contrast: dice.next() < 0.3,
            show_borders: dice.next() < 0.3,
            strength: [0.0, 0.5, 0.75, 1.0][below(dice, 4)],
            ring: [Color::BLACK, Color::WHITE][below(dice, 2)],
            ..Env::default()
        },
        ..Window::default()
    }
}

/// How much of a ring the keyboard draws, at the control where it is least. 1 is what WCAG 2.2 asks
/// for (2.4.13): as many pixels as a line 2 points thick around the control has, and 3 to 1 between
/// the two states. <https://www.w3.org/TR/WCAG22/#focus-appearance>
#[expect(clippy::cast_precision_loss, reason = "pixels of a small window")]
fn ring<S: Default + 'static>(rig: &mut Bare<S>) -> f32 {
    rig.rest();
    let rest = rig.paint(0.0, true);
    // A field shows its caret instead.
    let mut least = f32::MAX;
    for _ in 0..4 {
        rig.key(Key::Tab);
        rig.frame(FRAME);
        rig.rest();
        let elements = rig.runtime.elements();
        let Some(el) = elements
            .iter()
            .find(|el| el.focused && el.role != "searchbox")
        else {
            continue;
        };
        let [x, y, w, h] = el.rect;
        if x < 4.0 || y < 4.0 || x + w > SIZE.0 - 4.0 || y + h > SIZE.1 - 4.0 {
            continue;
        }
        let picture = rig.paint(0.0, true);
        let changed = pixels(&rest)
            .zip(pixels(&picture))
            .filter(|(a, b)| contrast(*a, *b) >= 3.0)
            .count();
        least = least.min(changed as f32 / (2.0 * (w + h)));
    }
    least
}

/// A round button has less of an outline than the box around it.
const ROUND: f32 = 0.75;

#[test]
fn the_focus_ring_shows() {
    // The last two are bars of small buttons that show their borders, which lie under the ring.
    for seed in (0..60).chain([1018, 2005]) {
        let mut dice = Dice::new(seed);
        let kind = KINDS[below(&mut dice, KINDS.len())];
        let state = window(&mut dice, kind);
        let about = format!("{:?} {:?} {}", state.env, state.page, state.dark);
        let shown = ring(&mut Bare::new(state, view, |state| &state.stage));
        assert!(shown >= ROUND, "{seed}: {shown} of {kind:?} in {about}");
    }
}

/// Choices without a word about the ring, on dark glass if `dark`.
fn choices(state: &Window, _: &mut Cx<Window>) -> El {
    state.stage.set_env(state.env);
    let (tint, ink) = if state.dark {
        (Color::BLACK, Color::WHITE)
    } else {
        (Color::WHITE, Color::BLACK)
    };
    let mut group = state.stage.group("bar");
    let bar = group.piece("bar", Glass::regular(tint, ink));
    let choices = Selection::new(&state.stage, "bar", Some(1), &bar.ink())
        .marker(ink, tint)
        .cell(80.0, "One", |_| rune::el())
        .cell(80.0, "Two", |_| rune::el())
        .on_choose(|_: &mut Window, _, _| {});
    let bar = bar.pill().size(168.0, 48.0).child(choices).el();
    let place = rune::row().absolute(40.0, 40.0).child(group.el(bar));
    rune::el().w_full().h_full().fill(grey(0.5)).child(place)
}

#[test]
fn choices_without_a_colour_for_their_ring_have_one_that_shows() {
    for dark in [false, true] {
        for page in [Color::BLACK, Color::WHITE] {
            let mut state = Window {
                dark,
                ..Window::default()
            };
            state.env.ring = page;
            let shown = ring(&mut Bare::new(state, choices, |state| &state.stage));
            // Where the wide stroke is lost, the narrow one is left.
            assert!(shown >= ROUND * 0.5, "{shown} on {dark} with {page:?}");
        }
    }
}

/// The words of a window that are there to be read, and the contrast of each to what is under it.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "points in a small window"
)]
fn read(rig: &mut Bare<Window>) -> Vec<(f32, String)> {
    let picture = rig.paint(0.0, true);
    let picture: Vec<_> = pixels(&picture).collect();
    let mut all = vec![];
    for el in rig.runtime.elements() {
        let [x, y, w, h] = el.rect;
        let outside = x < 2.0 || y < 2.0 || x + w > SIZE.0 - 2.0 || y + h > SIZE.1 - 2.0;
        let Some(words) = el.text.filter(|_| !outside && w > 4.0) else {
            continue;
        };
        let mut inside = vec![];
        for row in y as usize..(y + h) as usize {
            let row = row * SIZE.0 as usize;
            inside.extend(&picture[row + x as usize..row + (x + w) as usize]);
        }
        inside.sort_by(|a, b| light(*a).total_cmp(&light(*b)));
        // Letters cover less than half of their box, and their stems have the full ink.
        let under = inside[inside.len() / 2];
        let most = inside.iter().map(|c| contrast(*c, under));
        let most = most.fold(1.0, f32::max);
        // The words of a piece that is gone are still laid out, and drawn nowhere.
        if most > 1.0 {
            all.push((most, words));
        }
    }
    all
}

/// 4.5 to 1 at rest, under the pointer and under a press.
#[test]
fn every_word_can_be_read() {
    let mut count = 0;
    for seed in 40..80 {
        let mut dice = Dice::new(seed);
        let kind = KINDS[below(&mut dice, KINDS.len())];
        let mut state = window(&mut dice, kind);
        state.parts[0].long = false;
        let about = format!("{:?} {:?} {}", state.env, state.page, state.dark);
        let mut rig = Bare::new(state, view, |state| &state.stage);
        rig.rest();
        let mut check = |rig: &mut Bare<Window>, when: &str| {
            rig.rest();
            for (contrast, words) in read(rig) {
                count += 1;
                let what = format!("{seed}: {contrast} {when} for {words} of {kind:?}");
                assert!(contrast >= 4.5, "{what} in {about}");
            }
        };
        check(&mut rig, "at rest");
        let mut controls = rig.runtime.elements();
        controls.retain(|el| el.focusable);
        for el in controls {
            let [x, y, w, h] = el.rect;
            let (x, y) = (x + w * 0.5, y + h * 0.5);
            rig.runtime.pointer_move(x, y);
            check(&mut rig, "under the pointer");
            rig.runtime.pointer_down(x, y);
            check(&mut rig, "under a press");
            rig.runtime.cancel_pointer();
        }
    }
    assert!(count > 500, "only {count}");
}

/// A solid ground is the colour it is made of, whatever the glass of the window is, and all that can
/// lie on it shows there.
#[test]
fn a_solid_ground_is_the_page_and_carries_every_control() {
    let mut dice = Dice::new(5);
    for round in 0..1000 {
        let seed = Seed::new(dice.colour()).style(Style::ALL[below(&mut dice, 6)]);
        let seed = seed.contrast(dice.next() * 2.0 - 1.0);
        let scheme = seed.scheme(dice.next() < 0.5);
        let stage = Stage::new();
        let env = window(&mut dice, Kind::Bar).env;
        stage.set_env(env);
        let roles = Role::ALL.map(|role| scheme.fill(role));
        let ink = scheme.on_surface;
        let pages = [scheme.surface, scheme.surface_container_low].map(|color| Fill { color, ink });
        let page = [&roles[..], &pages[..]].concat()[below(&mut dice, 12)];
        let ground = Ground::solid(&scheme, &stage, page);
        let about = format!("{round}: {page:?} {env:?}");
        let fill = ground.fill(0.0);
        assert!(rig::contrast(fill, page.color) < 1.01, "{fill:?} {about}");
        let (chosen, on_chosen) = ground.chosen(Role::Secondary);
        for (name, ink, under, floor) in [
            ("ink", ground.ink().get(), page.color, 4.5),
            ("line", ground.line(), page.color, 4.5),
            ("quiet", ground.quiet(), page.color, 4.5),
            ("held", ground.quiet(), ground.fill(state::PRESSED), 4.5),
            ("accent", ground.accent(scheme.primary), page.color, 3.0),
            ("chosen", on_chosen, chosen, 4.5),
        ] {
            let seen = rig::contrast(ink, under);
            assert!(seen >= floor - 2e-3, "{name} {seen} {about}");
        }
    }
}
