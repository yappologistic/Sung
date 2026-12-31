//! Windows beside a plain model of what they ought to be. The histories elsewhere compare a window
//! with a fresh one, and a fault that both have does not show there.

use rune::a11y::Toggled;
use rune::{Color, Cx, Direction, El, Key};
use rusty_glass::components::{NavigationBar, NavigationRail, Segments};
use rusty_glass::material3::Hct;
use rusty_glass::{Env, Glass, Stage};

use crate::audit::{SIGN, at, focused, rect, scheme};
use crate::history::{Bare, FRAME, SIZE, below};
use crate::rig::{Dice, Rig, State, grey};

/// One place of the window, and what the app says of the button in it.
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent facts, each of which the app may change"
)]
#[derive(Clone, Copy, Debug)]
struct Place {
    written: bool,
    shown: bool,
    disabled: bool,
    dark: bool,
    behind: Option<usize>,
    travel: usize,
}

const PLACES: usize = 12;
/// Those of the first group. The others belong to a second one.
const FIRST: usize = 7;

#[derive(Default)]
struct Board {
    stage: Stage,
    env: Env,
    places: Vec<Place>,
    heard: Vec<usize>,
}

fn corner(index: usize) -> [f32; 2] {
    let small = |v: usize| f32::from(u8::try_from(v).unwrap());
    [
        20.0 + 80.0 * small(index % 4),
        20.0 + 72.0 * small(index / 4),
    ]
}

fn board(state: &Board, _: &mut Cx<Board>) -> El {
    state.stage.set_env(state.env);
    let mut page = rune::el().w_full().h_full().fill(grey(0.5));
    for (name, from, to) in [("first", 0, FIRST), ("second", FIRST, PLACES)] {
        let mut group = state.stage.group(name);
        let mut all = rune::el().w_full().h_full();
        let places = state.places.iter().enumerate().take(to).skip(from);
        for (index, place) in places.filter(|(_, place)| place.written) {
            let [light, dark] = [grey(0.97), grey(0.09)];
            let glass = if place.dark {
                Glass::regular(dark, light)
            } else {
                Glass::regular(light, dark)
            };
            let name = |index: usize| format!("place {index}");
            let mut piece = group.piece(&name(index), glass).size(40.0, 40.0).pill();
            piece = piece.shown(place.shown).disabled(place.disabled);
            if let Some(parent) = place.behind {
                piece = piece.behind(&name(parent));
            }
            piece = match place.travel {
                0 => piece,
                1 => piece.unrolls(),
                _ => piece.opens(),
            };
            let piece = piece
                .label(name(index))
                .on_press(move |state: &mut Board| state.heard.push(index));
            let [x, y] = corner(index);
            all = all.child(piece.el().absolute(x, y));
        }
        page = page.child(group.el(all).absolute(0.0, 0.0).w_full().h_full());
    }
    page
}

fn change(state: &mut Board, dice: &mut Dice) {
    let which = below(dice, PLACES);
    let behind = (dice.next() < 0.7).then(|| below(dice, PLACES));
    let place = &mut state.places[which];
    match below(dice, 8) {
        0 => place.written ^= true,
        1..=3 => place.shown ^= true,
        4 => place.disabled ^= true,
        5 => place.dark ^= true,
        6 => (place.behind, place.travel) = (behind, below(dice, 3)),
        _ => {
            state.env.reduced_motion = dice.next() < 0.3;
            state.env.strength = dice.next();
        }
    }
}

/// With increased contrast glass is black or white, so its colour is known without asking how glass
/// is painted. Whatever has happened, what is written and shown is there and answers, and nothing
/// else is and does.
#[test]
fn at_rest_a_window_holds_what_the_app_says_and_nothing_else() {
    for seed in 1..13 {
        let mut dice = Dice::new(seed);
        let start = Board {
            places: vec![
                Place {
                    written: true,
                    shown: true,
                    disabled: false,
                    dark: false,
                    behind: None,
                    travel: 0,
                };
                PLACES
            ],
            ..Board::default()
        };
        let mut rig = Bare::new(start, board, |state| &state.stage);
        for _ in 0..4 {
            rig.runtime
                .update(|state, _| state.env.increased_contrast = false);
            for _ in 0..25 {
                rig.runtime.update(|state, _| change(state, &mut dice));
                for _ in 0..below(&mut dice, 12) {
                    rig.frame(FRAME);
                }
            }
            rig.runtime
                .update(|state, _| state.env.increased_contrast = true);
            rig.rest();
            let picture = rig.paint(0.0, true);
            let places = rig.runtime.state.places.clone();
            let written = places.iter().filter(|place| place.written).count();
            assert_eq!(rig.runtime.state.stage.held(), (2, written), "seed {seed}");
            for (index, place) in places.iter().enumerate() {
                let [x, y] = corner(index).map(|v| v + 20.0);
                let there = place.written && place.shown;
                let wanted = match (there, place.dark) {
                    (false, _) => 128,
                    (true, true) => 0,
                    (true, false) => 255,
                };
                let seen = at(&picture, x, y);
                assert!(
                    seen.iter().all(|v| v.abs_diff(wanted) <= 2),
                    "seed {seed}: {seen:?} at {index}, {place:?}"
                );
                rig.runtime.state.heard.clear();
                rig.runtime.pointer_move(x, y);
                rig.runtime.pointer_down(x, y);
                rig.runtime.pointer_up(x, y);
                rig.frame(FRAME);
                let answers = there && !place.disabled;
                let wanted = if answers { vec![index] } else { Vec::new() };
                assert_eq!(rig.runtime.state.heard, wanted, "seed {seed}: {place:?}");
            }
            rig.runtime.pointer_leave();
        }
    }
}

#[derive(Default)]
struct Choice {
    stage: Stage,
    kind: usize,
    count: usize,
    chosen: usize,
    mirrored: bool,
}

fn choice(state: &Choice, _: &mut Cx<Choice>) -> El {
    let scheme = scheme(false);
    let mut group = state.stage.group("choice");
    let name = |index: usize| format!("choice {index}");
    let names = (0..state.count).map(name);
    let choose = |state: &mut Choice, index: usize, _: &mut rune::Tx| state.chosen = index;
    let bar = match state.kind {
        0 => names
            .fold(
                Segments::new(&scheme, "bar", "Bar", state.chosen),
                Segments::item,
            )
            .on_choose(&mut group, choose),
        1 => names
            .fold(
                NavigationBar::new(&scheme, "bar", "Bar", state.chosen),
                |bar, name| bar.item(&SIGN, &SIGN, name),
            )
            .item_width(50.0)
            .on_choose(&mut group, choose),
        _ => names
            .fold(
                NavigationRail::new(&scheme, "bar", "Bar", state.chosen),
                |bar, name| bar.item(&SIGN, &SIGN, name),
            )
            .on_choose(&mut group, choose),
    };
    let page = rune::el().w_full().h_full().fill(grey(0.6));
    let page = page.child(group.el(rune::row().child(bar)));
    page.dir([Direction::Ltr, Direction::Rtl][usize::from(state.mirrored)])
}

/// A bar of choices is a list with an index, and the arrow keys go round it in the order seen, Home and
/// End to the first and the last as they are read.
#[test]
fn keys_go_through_choices_as_through_a_list() {
    let mut dice = Dice::new(3);
    for kind in 0..3 {
        for mirrored in [false, true] {
            for count in 1..=5 {
                let start = Choice {
                    kind,
                    count,
                    mirrored,
                    chosen: below(&mut dice, count),
                    ..Choice::default()
                };
                let mut model = start.chosen;
                let mut rig = Bare::new(start, choice, |state| &state.stage);
                rig.frame(FRAME);
                rig.key(Key::Tab);
                for step in 0..24 {
                    let onward = (model + 1) % count;
                    let back = (model + count - 1) % count;
                    // A rail stands, and reads from the top whichever way words run.
                    let (left, right) = if mirrored && kind < 2 {
                        (onward, back)
                    } else {
                        (back, onward)
                    };
                    let (key, wanted) = match below(&mut dice, 6) {
                        0 => (Key::Left, left),
                        1 => (Key::Right, right),
                        2 => (Key::Up, back),
                        3 => (Key::Down, onward),
                        4 => (Key::Home, 0),
                        _ => (Key::End, count - 1),
                    };
                    let story = format!("{kind} of {count}, {mirrored}, {step}: {key:?}");
                    rig.key(key);
                    rig.frame(FRAME);
                    model = wanted;
                    assert_eq!(rig.runtime.state.chosen, model, "{story}");
                    let name = format!("choice {model}");
                    assert_eq!(focused(&rig).as_deref(), Some(&*name), "{story}");
                    // What a reader says is chosen is what the app holds.
                    let nodes = rig.runtime.accessibility_tree().nodes;
                    let chosen = nodes.iter().filter(|(_, node)| {
                        node.toggled() == Some(Toggled::True) || node.is_selected() == Some(true)
                    });
                    let chosen: Vec<_> = chosen.filter_map(|(_, node)| node.label()).collect();
                    assert_eq!(chosen, [&*name], "{story}");
                }
                if kind < 2 && count > 1 {
                    let role = ["radio", "tab"][kind];
                    let first = rect(&rig, role, "choice 0")[0];
                    let second = rect(&rig, role, "choice 1")[0];
                    assert_eq!(first > second, mirrored);
                }
            }
        }
    }
}

/// A colour of eight bits a channel survives the way into hue, chroma and tone and back.
#[test]
fn a_colour_comes_back_from_its_hue_chroma_and_tone() {
    let mut dice = Dice::new(17);
    let edges = [0x00, 0x01, 0x7f, 0xfe, 0xff_u32];
    let edges = edges.into_iter().flat_map(|r| {
        edges
            .into_iter()
            .flat_map(move |g| edges.into_iter().map(move |b| (r << 16) | (g << 8) | b))
    });
    let random: Vec<_> = (0..3000).map(|_| dice.colour()).collect();
    for color in edges.map(Color::srgb).chain(random) {
        let hct = Hct::of(color);
        assert!(
            (0.0..360.0).contains(&hct.hue) && (0.0..=100.0).contains(&hct.tone),
            "{hct:?}"
        );
        let back = hct.color();
        let [a, b] = [color, back].map(|c| [c.r, c.g, c.b].map(rune::color::srgb_encode));
        let off = a
            .iter()
            .zip(b)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert!(
            off <= 1.01 / 255.0,
            "{} came back as {}",
            color.hex(),
            back.hex()
        );
    }
}

/// Three pieces on an even page, whose colour is the number `page`.
fn even(state: &State) -> El {
    let mut group = state.glass.group("even");
    let mut row = rune::row().gap(8.0);
    for (key, w, h, radius) in [("small", 48.0, 64.0, 24.0), ("wide", 140.0, 110.0, 14.0)] {
        row = row.child(group.piece(key, state.quiet).size(w, h).radius(radius).el());
    }
    let page = Color::srgb(u32::try_from(state.page).unwrap());
    let place = rune::row().absolute(40.0, 40.0).child(group.el(row));
    rune::el().w_full().h_full().fill(page).child(place)
}

mod screens {
    use super::*;

    /// The shader and the painter without a card are two programs with the same numbers in them.
    /// They have to agree on any glass, under any conditions, on any even page. Both round, and the
    /// shader adds a dither of one step.
    #[test]
    fn two_painters_paint_one_glass() {
        let mut dice = Dice::new(41);
        let Some(mut rig) = Rig::new(SIZE, 1.0, |state| state.view = even) else {
            return;
        };
        for round in 0..60 {
            let (tone, ink) = (dice.colour(), dice.colour());
            let glass = [
                Glass::regular(tone, ink),
                Glass::icon(tone, ink),
                Glass::regular(tone, ink).prominent(),
                Glass::icon(tone, ink).prominent(),
                Glass::clear(),
            ][round % 5];
            let env = Env {
                strength: dice.next(),
                focused: dice.next() < 0.7,
                show_borders: dice.next() < 0.3,
                increased_contrast: dice.next() < 0.1,
                reduced_transparency: dice.next() < 0.1,
                ..Env::default()
            };
            let ends = [0x00_0000, 0xff_ffff, 0xff_e000, 0x00_20ff];
            let any = (0..3).fold(0, |page, _| (page << 8) | below(&mut dice, 255));
            let page = ends.get(below(&mut dice, 8)).copied().unwrap_or(any);
            rig.stepper.update(|state, _| {
                (state.quiet, state.env, state.page) = (glass, Some(env), page);
            });
            rig.arrive();
            let card = rig.picture();
            let start = State {
                quiet: glass,
                page,
                env: Some(env),
                ..State::default()
            };
            let view = |state: &State, _: &mut Cx<State>| {
                state.glass.set_env(state.env.unwrap());
                even(state)
            };
            let mut bare = Bare::new(start, view, |state| &state.glass);
            bare.rest();
            let own = bare.paint(0.0, true);
            for (index, pixel) in own.as_chunks::<4>().0.iter().enumerate() {
                let (x, y) = (index % card.width, index / card.width);
                let [blue, green, red, _] = *pixel;
                let (a, b) = (card.pixel(x, y), [red, green, blue]);
                assert!(
                    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 3),
                    "{a:?} with a card and {b:?} without at {x}, {y} over {page:06x}: \
                     {env:?} {glass:?}"
                );
            }
        }
    }
}
