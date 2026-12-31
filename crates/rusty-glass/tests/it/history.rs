//! Random histories of a whole window: a view that says anything, a pointer, a finger and keys that
//! come at any time, frames of any length. It runs without a graphics card.

use std::cell::Cell;
use std::rc::Rc;

use rune::compose::CpuFrame;
use rune::render::cpu_boot::CpuPainter;
use rune::{App, AppSpec, Color, Cx, Direction, El, Key, KeyEvent, Mods, Runtime, TouchPhase};
use rusty_glass::{Env, Glass, GlassPass, Selection, Stage};

use crate::rig::{Dice, grey};

pub(crate) const SIZE: (f32, f32) = (360.0, 240.0);
pub(crate) const FRAME: f64 = 1.0 / 60.0;

/// A window that is only driven, and painted when a test asks for it.
pub(crate) struct Bare<S: 'static> {
    pub(crate) runtime: Runtime<S>,
    pub(crate) pass: GlassPass,
    stage: fn(&S) -> &Stage,
    size: (f32, f32),
}

impl<S: Default + 'static> Bare<S> {
    pub(crate) fn new(state: S, view: fn(&S, &mut Cx<S>) -> El, stage: fn(&S) -> &Stage) -> Self {
        Self::sized(SIZE, state, view, stage)
    }

    pub(crate) fn sized(
        size: (f32, f32),
        state: S,
        view: fn(&S, &mut Cx<S>) -> El,
        stage: fn(&S) -> &Stage,
    ) -> Self {
        let app = App::new(AppSpec::new("bare", size, S::default, view));
        let mut runtime = app.headless_runtime(size, rune::Env::new(false, 1.0));
        runtime.update(|old, _| *old = state);
        Self {
            runtime,
            pass: GlassPass::default(),
            stage,
            size,
        }
    }

    pub(crate) fn frame(&mut self, dt: f64) {
        self.runtime.frame(dt);
        self.paint(dt, false);
    }

    /// The frame that is there now, as pixels if `whole`.
    pub(crate) fn paint(&mut self, dt: f64, whole: bool) -> Vec<u8> {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a small window"
        )]
        let (width, height) = (self.size.0 as u32, self.size.1 as u32);
        let mut pixels = vec![0_u8; (width * height * 4) as usize];
        let mut painter = CpuPainter::new(1);
        let stage = (self.stage)(&self.runtime.state).clone();
        let mut frame = CpuFrame::new(
            &mut painter,
            &mut pixels,
            (width, height),
            width as usize * 4,
            false,
            false,
            dt,
            0.0,
            &mut self.runtime,
        );
        self.pass.begin_cpu(&stage, &frame);
        if whole {
            let pass = &self.pass;
            frame
                .draw_ui_with(&mut |site| {
                    pass.hook_cpu(site);
                })
                .unwrap();
        }
        pixels
    }

    pub(crate) fn rest(&mut self) {
        for _ in 0..400 {
            self.frame(FRAME);
            if !self.pass.animating() && !self.runtime.animating() {
                return;
            }
        }
        panic!("it never rests");
    }

    /// A press with Space lasts until the key comes up.
    pub(crate) fn let_go_of_space(&mut self) {
        self.runtime.key_up(KeyEvent {
            key: Key::Text(" ".to_owned()),
            mods: Mods::default(),
        });
    }

    pub(crate) fn key(&mut self, key: Key) {
        self.runtime.key(KeyEvent {
            key,
            mods: Mods::default(),
        });
    }
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "independent wishes, as in the crate"
)]
#[derive(Clone, Copy, Debug)]
struct Button {
    size: [f32; 2],
    radius: f32,
    glass: Glass,
    behind: Option<usize>,
    shown: bool,
    disabled: bool,
    travel: usize,
    quick: bool,
    arrives: bool,
    turn: (usize, usize),
}

#[derive(Default)]
struct Window {
    stage: Stage,
    env: Env,
    groups: Vec<(usize, Vec<(usize, Button)>)>,
    cells: Vec<f32>,
    thickness: f32,
    selected: Option<usize>,
    sweeps: bool,
    /// Buttons that answered: group, piece.
    log: Vec<(usize, usize)>,
}

pub(crate) fn number(dice: &mut Dice, most: f32) -> f32 {
    if dice.next() < 0.93 {
        return dice.next() * most;
    }
    let odd = [
        0.0,
        -20.0,
        1e-30,
        1e7,
        f32::MAX,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NAN,
    ];
    odd[below(dice, odd.len())]
}

/// A number under `most`, each as likely as the next.
pub(crate) fn below(dice: &mut Dice, most: usize) -> usize {
    let float = |n: usize| f32::from(u8::try_from(n).unwrap());
    let thrown = dice.next() * float(most);
    (1..most)
        .find(|&n| thrown < float(n))
        .map_or(most - 1, |n| n - 1)
}

fn button(dice: &mut Dice) -> Button {
    let make = [Glass::regular, Glass::icon][below(dice, 2)];
    Button {
        size: [number(dice, 90.0), number(dice, 60.0)],
        radius: number(dice, 40.0),
        glass: make(dice.colour(), dice.colour()),
        behind: (dice.next() < 0.6).then(|| below(dice, 6)),
        shown: dice.next() < 0.6,
        disabled: dice.next() < 0.2,
        travel: below(dice, 3),
        quick: dice.next() < 0.2,
        arrives: dice.next() < 0.3,
        turn: (below(dice, 4), below(dice, 4)),
    }
}

impl Window {
    fn change(&mut self, dice: &mut Dice) {
        match below(dice, 10) {
            0 => {
                self.env = Env {
                    reduced_motion: dice.next() < 0.2,
                    reduced_transparency: dice.next() < 0.2,
                    increased_contrast: dice.next() < 0.2,
                    show_borders: dice.next() < 0.2,
                    reduced_bright_effects: dice.next() < 0.2,
                    focused: dice.next() < 0.8,
                    strength: number(dice, 1.0),
                    ring: Color::BLACK,
                };
            }
            1 if self.groups.len() < 3 => {
                let key = (0..3).find(|key| self.groups.iter().all(|(k, _)| k != key));
                self.groups.push((key.unwrap(), Vec::new()));
            }
            2 if dice.next() < 0.3 && !self.groups.is_empty() => {
                let gone = below(dice, self.groups.len());
                self.groups.remove(gone);
            }
            3 => {
                self.cells = (0..below(dice, 5)).map(|_| number(dice, 60.0)).collect();
                self.thickness = number(dice, 40.0);
                self.selected = (dice.next() < 0.8).then(|| below(dice, 6));
            }
            4 if dice.next() < 0.2 => self.sweeps = !self.sweeps,
            _ if self.groups.is_empty() => {}
            what => {
                let which = below(dice, self.groups.len());
                let pieces = &mut self.groups[which].1;
                if what < 7 && pieces.len() < 6 {
                    let key = (0..6).find(|key| pieces.iter().all(|(k, _)| k != key));
                    let at = below(dice, pieces.len() + 1);
                    pieces.insert(at, (key.unwrap(), button(dice)));
                } else if !pieces.is_empty() {
                    let at = below(dice, pieces.len());
                    match below(dice, 6) {
                        0 => {
                            pieces.remove(at);
                        }
                        1 => pieces.reverse(),
                        2 => pieces[at].1 = button(dice),
                        3 => pieces[at].1.disabled ^= true,
                        _ => pieces[at].1.shown ^= true,
                    }
                }
            }
        }
    }

    fn answers(&self, (group, piece): (usize, usize)) -> bool {
        let group = self.groups.iter().find(|(key, _)| *key == group);
        let piece = group.and_then(|(_, pieces)| pieces.iter().find(|(key, _)| *key == piece));
        piece.is_some_and(|(_, button)| button.shown && !button.disabled)
    }
}

/// Everything an app can ask of a stage, from inside of whatever runs now.
fn ask(stage: &Stage) {
    assert!(stage.held().0 < 100);
    let _ = (stage.env(), stage.moving(), format!("{stage:?}"));
    stage.set_env(stage.env());
    // A group that is begun and never comes to be.
    let _ = stage.group("asked").piece("asked", Glass::clear()).ink();
}

fn view(state: &Window, _: &mut Cx<Window>) -> El {
    let stage = &state.stage;
    stage.set_env(state.env);
    let mut page = rune::el().w_full().h_full().fill(grey(0.5));
    let mut ink = None;
    for (at, (group_key, pieces)) in state.groups.iter().enumerate() {
        let mut group = stage.group(&format!("group {group_key}"));
        let mut row = rune::row().gap(8.0);
        for &(key, button) in pieces {
            let me = (*group_key, key);
            let [w, h] = button.size;
            let name = |key: usize| format!("{group_key}/{key}");
            let mut piece = group.piece(&name(key), button.glass).size(w, h);
            piece = piece.radius(button.radius).shown(button.shown);
            piece = piece.disabled(button.disabled).label(name(key));
            piece = piece.stagger(button.turn.0, button.turn.1);
            if let Some(parent) = button.behind {
                piece = piece.behind(&name(parent));
            }
            piece = match button.travel {
                0 => piece,
                1 => piece.unrolls(),
                _ => piece.opens(),
            };
            if button.quick {
                piece = piece.quick();
            }
            if button.arrives {
                piece = piece.arrives();
            }
            ink = Some(piece.ink());
            ask(stage);
            let piece = piece.on_press(move |state: &mut Window| {
                ask(&state.stage);
                state.log.push(me);
            });
            row = row.child(piece.el());
        }
        if state.sweeps {
            let at = *group_key;
            row = group.sweep(row, move |state: &mut Window, key, _| {
                ask(&state.stage);
                let key = key.rsplit('/').next().unwrap().parse().unwrap();
                state.log.push((at, key));
            });
        }
        let top = [10.0, 85.0, 160.0][at];
        page = page.child(rune::row().absolute(20.0, top).child(group.el(row)));
    }
    if let Some(ink) = ink {
        let mut bar = Selection::new(stage, "bar", state.selected, &ink);
        bar = bar.thickness(state.thickness);
        for length in &state.cells {
            let stage = stage.clone();
            bar = bar.cell(*length, "cell", move |_| {
                ask(&stage);
                rune::el().size(8.0, 8.0).fill(Color::BLACK)
            });
        }
        let bar = bar.on_choose(|state: &mut Window, index, _| {
            ask(&state.stage);
            state.selected = Some(index);
        });
        page = page.child(rune::row().absolute(20.0, 200.0).child(bar));
    }
    page
}

/// One input. The pointer goes to where something may be.
fn act(rig: &mut Bare<Window>, dice: &mut Dice, clock: f64) {
    let runtime = &mut rig.runtime;
    let key = format!("{}/{}", below(dice, 3), below(dice, 6));
    let place = runtime.find(&key).filter(|_| dice.next() < 0.8);
    let anywhere = (dice.next() * SIZE.0, dice.next() * SIZE.1);
    let (x, y) = place.unwrap_or(anywhere);
    match below(dice, 12) {
        0 | 1 => runtime.pointer_move(x, y),
        2 | 3 => {
            runtime.pointer_move(x, y);
            runtime.pointer_down(x, y);
        }
        4 => runtime.pointer_up(x, y),
        5 => runtime.pointer_leave(),
        6 => runtime.cancel_pointer(),
        7 => {
            let phases = [
                TouchPhase::Started,
                TouchPhase::Moved,
                TouchPhase::Ended,
                TouchPhase::Cancelled,
            ];
            runtime.touch(1, phases[below(dice, 4)], x, y, clock);
        }
        8 => rig.key(Key::Tab),
        9 => rig.let_go_of_space(),
        _ => {
            let keys = [
                Key::Enter,
                Key::Text(" ".to_owned()),
                Key::Left,
                Key::Right,
                Key::Escape,
            ];
            rig.key(keys[below(dice, keys.len())].clone());
        }
    }
}

fn live(seed: u32) {
    let mut dice = Dice::new(seed);
    let mut rig = Bare::new(Window::default(), view, |state| &state.stage);
    let mut clock = 0.0;
    for _ in 0..40 {
        rig.runtime.update(|state, _| {
            for _ in 0..3 {
                state.change(&mut dice);
            }
        });
        // Before the next frame an input still meets the window as it was.
        let mut seen = false;
        while dice.next() < 0.8 {
            if dice.next() < 0.6 {
                act(&mut rig, &mut dice, clock);
            }
            let times = [FRAME, FRAME, 1.0 / 165.0, 0.0, 5.0];
            let dt = times[below(&mut dice, 5)];
            clock += dt;
            let heard = rig.runtime.state.log.len();
            rig.frame(dt);
            let state = &rig.runtime.state;
            for who in &state.log[heard..] {
                assert!(
                    !seen || state.answers(*who),
                    "seed {seed}: {who:?} is not there"
                );
            }
            seen = true;
        }
    }
    rig.runtime.touch(1, TouchPhase::Cancelled, 0.0, 0.0, clock);
    rig.runtime.cancel_pointer();
    rig.runtime.pointer_leave();
    rig.let_go_of_space();
    rig.rest();
    let old = rig.paint(0.0, true);
    let state = &rig.runtime.state;
    let again = Window {
        stage: Stage::new(),
        env: state.env,
        groups: state.groups.clone(),
        cells: state.cells.clone(),
        thickness: state.thickness,
        selected: state.selected,
        sweeps: state.sweeps,
        log: Vec::new(),
    };
    if rig.runtime.presented_focus_key().is_none() {
        let mut fresh = Bare::new(again, view, |state| &state.stage);
        fresh.rest();
        let new = fresh.paint(0.0, true);
        let off = old.iter().zip(&new).map(|(a, b)| a.abs_diff(*b)).max();
        assert!(off < Some(3), "seed {seed}: the past shows by {off:?}");
    }
    rig.runtime.update(|state, _| state.groups.clear());
    rig.frame(FRAME);
    rig.frame(FRAME);
    assert_eq!(rig.runtime.state.stage.held(), (0, 0), "seed {seed}");
}

/// `GLASS_SEEDS=1000+5000` while it is built has it run 5,000 others.
#[test]
fn any_history_of_a_window_ends_like_none() {
    let (first, count) = option_env!("GLASS_SEEDS").map_or((1, 12), |v| {
        let (a, b) = v.split_once('+').unwrap();
        (a.parse().unwrap(), b.parse().unwrap())
    });
    for seed in first..first + count {
        live(seed);
    }
}

/// A handler owns something whose end asks the stage. It ends when Rune takes the element away.
#[test]
fn a_stage_can_be_asked_while_an_element_ends() {
    struct Last(Stage, Rc<Cell<usize>>);
    impl Drop for Last {
        fn drop(&mut self) {
            ask(&self.0);
            self.0.settle();
            self.1.set(self.1.get() + 1);
        }
    }
    #[derive(Default)]
    struct One {
        stage: Stage,
        there: bool,
        ends: Rc<Cell<usize>>,
    }
    let view = |state: &One, _: &mut Cx<One>| {
        if !state.there {
            return rune::el();
        }
        let last = Last(state.stage.clone(), state.ends.clone());
        let mut group = state.stage.group("one");
        let piece = group.piece("one", Glass::clear()).size(40.0, 40.0);
        let piece = piece.on_press(move |_: &mut One| ask(&last.0)).el();
        group.el(piece)
    };
    let mut rig = Bare::new(One::default(), view, |state| &state.stage);
    for round in 1..=3 {
        rig.runtime.update(|state, _| state.there = true);
        rig.frame(FRAME);
        rig.runtime.update(|state, _| state.there = false);
        rig.frame(FRAME);
        rig.frame(FRAME);
        assert!(rig.runtime.state.ends.get() >= round);
        assert_eq!(rig.runtime.state.stage.held(), (0, 0));
    }
}

/// A button is held, or only under the pointer, while the view takes its handler away, moves it to
/// another place in the window, or takes it away and brings it back. It must not stay lit.
#[test]
fn a_press_ends_when_the_button_is_no_longer_there_to_end_it() {
    #[derive(Default)]
    struct One {
        stage: Stage,
        way: usize,
        after: bool,
    }
    let view = |state: &One, _: &mut Cx<One>| {
        let mut group = state.stage.group("one");
        let glass = Glass::regular(grey(0.9), grey(0.1));
        let mut piece = group.piece("one", glass).size(80.0, 60.0).radius(8.0);
        if !(state.after && state.way == 0) {
            piece = piece.on_press(|_: &mut One| {});
        }
        let mut place = rune::row().absolute(40.0, 40.0).child(piece.el());
        if state.after && state.way == 1 {
            place = rune::col().child(rune::el().child(place));
        }
        let page = rune::el().w_full().h_full().fill(grey(0.5));
        page.child(group.el(rune::el().w_full().h_full().child(place)))
    };
    for way in 0..2 {
        for down in [true, false] {
            let start = One {
                way,
                ..One::default()
            };
            let mut rig = Bare::new(start, view, |state| &state.stage);
            rig.rest();
            rig.runtime.pointer_move(80.0, 70.0);
            if down {
                rig.runtime.pointer_down(80.0, 70.0);
            }
            rig.rest();
            rig.runtime.update(|state, _| state.after = true);
            rig.frame(FRAME);
            rig.runtime.cancel_pointer();
            rig.runtime.pointer_leave();
            rig.rest();
            let old = rig.paint(0.0, true);
            let start = One {
                way,
                after: true,
                ..One::default()
            };
            let mut fresh = Bare::new(start, view, |state| &state.stage);
            fresh.rest();
            let new = fresh.paint(0.0, true);
            let off = old.iter().zip(&new).map(|(a, b)| a.abs_diff(*b)).max();
            assert!(off < Some(3), "way {way}, down {down}: off by {off:?}");
        }
    }
}

/// A button that cannot be used while it works, under a pointer that stays or goes meanwhile. Used
/// again it is lit where the pointer is on it, which nobody says a second time.
#[test]
fn a_button_that_can_be_used_again_knows_where_the_pointer_is() {
    #[derive(Default)]
    struct One(Stage, bool);
    let view = |state: &One, _: &mut Cx<One>| {
        let mut group = state.0.group("one");
        let piece = group.piece("one", Glass::regular(grey(0.9), grey(0.1)));
        let piece = piece.size(80.0, 60.0).disabled(state.1);
        let piece = piece.on_press(|_: &mut One| {}).el();
        let page = rune::el().w_full().h_full().fill(grey(0.5));
        page.child(rune::row().absolute(40.0, 40.0).child(group.el(piece)))
    };
    let mut rig = Bare::new(One::default(), view, |state| &state.0);
    rig.rest();
    let calm = rig.paint(0.0, true);
    rig.runtime.pointer_move(80.0, 70.0);
    rig.rest();
    let lit = rig.paint(0.0, true);
    assert!(lit != calm, "the pointer changes nothing");
    for (to, expected) in [((80.0, 70.0), &lit), ((300.0, 200.0), &calm)] {
        rig.runtime.update(|state, _| state.1 = true);
        rig.rest();
        rig.runtime.pointer_move(to.0, to.1);
        rig.runtime.update(|state, _| state.1 = false);
        rig.rest();
        assert!(
            rig.paint(0.0, true) == *expected,
            "the pointer is at {to:?}"
        );
    }
}

/// Rune mirrors rows where text runs from right to left. The marker has to go with its choice.
#[test]
fn a_marker_covers_its_choice_from_right_to_left() {
    #[derive(Default)]
    struct One(Stage, usize, bool);
    let view = |state: &One, _: &mut Cx<One>| {
        let mut group = state.0.group("bar");
        let bar = group.piece("bar", Glass::regular(Color::WHITE, Color::BLACK));
        let mut choices = Selection::new(&state.0, "tabs", Some(state.1), &bar.ink());
        choices = choices.marker(Color::srgb(0x00ff_0000), Color::WHITE);
        for length in [40.0, 70.0, 100.0] {
            choices = choices.cell(length, "cell", |_| rune::el());
        }
        let choices = choices.on_choose(|state: &mut One, index, _| state.1 = index);
        let bar = bar.size(220.0, 48.0).child(choices).el();
        let page = rune::el().w_full().h_full().fill(grey(0.5));
        let page = page.child(rune::row().absolute(20.0, 20.0).child(group.el(bar)));
        page.dir([Direction::Ltr, Direction::Rtl][usize::from(state.2)])
    };
    for mirrored in [false, true] {
        for index in 0..3 {
            let state = One(Stage::new(), index, mirrored);
            let mut rig = Bare::new(state, view, |state| &state.0);
            rig.rest();
            let (x, y) = rig.runtime.find(&format!("tabs/{index}")).unwrap();
            let pixels = rig.paint(0.0, true);
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a point in a small window"
            )]
            let at = (y as usize * 360 + x as usize) * 4;
            let [blue, green, red] = [pixels[at], pixels[at + 1], pixels[at + 2]];
            assert!(
                red > 200 && green < 60 && blue < 60,
                "{index}, {mirrored}: no marker"
            );
        }
    }
}
