//! Random windows driven through random histories, without a window: whatever an app writes, does
//! or measures wrongly, the stage must not panic, must hand on finite numbers, must come to rest,
//! must end up as if nothing had happened before, and must let go of everything.

use std::collections::HashSet;

use rune::{Color, El};

use super::*;
use crate::Selection;

const FRAME: f32 = 1.0 / 60.0;
/// Frames within which everything has to rest once nothing happens any more. The slowest thing
/// here, the last of a staggered row, takes under three seconds.
const REST: usize = 4 * 60;

/// Numbers that look random and are the same in every run.
struct Dice(u32);

impl Dice {
    fn new(seed: u32) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9) | 1)
    }

    fn bits(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 >> 8
    }

    fn below(&mut self, most: usize) -> usize {
        self.bits() as usize % most
    }

    /// 0 to 1.
    fn share(&mut self) -> f32 {
        f32::from(u16::try_from(self.bits() >> 8).unwrap()) / 65535.0
    }

    fn chance(&mut self, share: f32) -> bool {
        self.share() < share
    }

    fn one<T: Copy>(&mut self, of: &[T]) -> T {
        of[self.below(of.len())]
    }

    /// Up to `most`, and now and then what no app should give.
    fn number(&mut self, most: f32) -> f32 {
        if self.chance(0.9) {
            return self.share() * most;
        }
        self.one(&[
            0.0,
            -0.0,
            -20.0,
            1e-30,
            1e7,
            f32::MAX,
            f32::MIN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NAN,
        ])
    }

    fn colour(&mut self) -> Color {
        Color {
            r: self.number(1.0),
            g: self.number(1.0),
            b: self.number(1.0),
            a: self.number(1.0),
        }
    }

    fn glass(&mut self) -> Glass {
        let (tone, ink) = match self.below(4) {
            0 => (Color::WHITE, Color::BLACK),
            1 => (Color::BLACK, Color::WHITE),
            _ => (self.colour(), self.colour()),
        };
        match self.below(4) {
            0 => Glass::icon(tone, ink),
            1 => Glass::clear(),
            2 => Glass::regular(tone, ink).prominent(),
            _ => Glass::regular(tone, ink),
        }
    }

    fn env(&mut self) -> Env {
        Env {
            reduced_motion: self.chance(0.2),
            reduced_transparency: self.chance(0.2),
            increased_contrast: self.chance(0.2),
            show_borders: self.chance(0.2),
            reduced_bright_effects: self.chance(0.2),
            focused: self.chance(0.8),
            strength: self.number(1.0),
            ring: self.colour(),
        }
    }

    /// Mostly the frame of some display.
    fn time(&mut self) -> f32 {
        self.one(&[
            FRAME,
            FRAME,
            FRAME,
            1.0 / 165.0,
            1.0 / 1000.0,
            0.05,
            0.0,
            -1.0,
            1e-9,
            3600.0,
            f32::INFINITY,
            f32::NAN,
        ])
    }
}

/// One piece as an app writes it, and where its layout puts it.
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent wishes, as in the crate"
)]
#[derive(Clone, Debug)]
struct Written {
    key: String,
    glass: Glass,
    radii: [f32; 4],
    behind: Option<String>,
    shown: bool,
    disabled: bool,
    turn: (usize, usize),
    travel: usize,
    quick: bool,
    arrives: bool,
    area: Option<Area>,
}

impl Written {
    fn roll(dice: &mut Dice) -> Self {
        let mut piece = Self {
            key: format!("p{}", dice.below(24)),
            glass: dice.glass(),
            radii: [dice.number(60.0); 4],
            behind: None,
            shown: dice.chance(0.6),
            disabled: dice.chance(0.2),
            turn: (dice.below(6), dice.below(6)),
            travel: dice.below(3),
            quick: dice.chance(0.2),
            arrives: dice.chance(0.3),
            area: None,
        };
        piece.lay(dice);
        for _ in 0..6 {
            piece.change(dice);
        }
        piece
    }

    fn lay(&mut self, dice: &mut Dice) {
        self.area = dice.chance(0.95).then(|| Area {
            centre: [dice.number(800.0), dice.number(600.0)],
            half: [dice.number(200.0), dice.number(80.0)],
        });
    }

    fn change(&mut self, dice: &mut Dice) {
        match dice.below(9) {
            0 | 1 => self.shown = !self.shown,
            2 => self.disabled = !self.disabled,
            3 => self.radii = std::array::from_fn(|_| dice.number(60.0)),
            4 => self.glass = dice.glass(),
            // A key that may not be there, may be its own, and may close a circle.
            5 => self.behind = dice.chance(0.8).then(|| format!("p{}", dice.below(24))),
            6 => self.lay(dice),
            7 => {
                self.turn = dice.one(&[
                    (0, 0),
                    (5, 0),
                    (0, 1),
                    (3, 4),
                    (900, 1000),
                    (usize::MAX, usize::MAX),
                    (0, usize::MAX),
                ]);
            }
            _ => {
                self.travel = dice.below(3);
                self.quick = dice.chance(0.3);
            }
        }
    }
}

/// A window: groups of pieces, back to front, and a selection.
#[derive(Clone, Debug, Default)]
struct Window {
    env: Env,
    groups: Vec<(String, Vec<Written>)>,
    cells: Vec<f32>,
    selected: Option<usize>,
    thickness: f32,
    sweeps: bool,
}

impl Window {
    fn change(&mut self, dice: &mut Dice) {
        match dice.below(12) {
            0 => self.env = dice.env(),
            1 if self.groups.len() < 4 => {
                let pieces = (0..dice.below(24)).map(|_| Written::roll(dice)).collect();
                let key = format!("g{}", dice.below(6));
                self.groups.push((key, pieces));
            }
            1 | 2 if dice.chance(0.4) && !self.groups.is_empty() => {
                let gone = dice.below(self.groups.len());
                self.groups.remove(gone);
            }
            3 => self.selected = dice.chance(0.8).then(|| dice.below(7)),
            4 => {
                self.sweeps = dice.chance(0.8);
                self.cells = (0..dice.below(6)).map(|_| dice.number(90.0)).collect();
                self.thickness = dice.number(50.0);
            }
            _ if self.groups.is_empty() => {}
            what => {
                let group = dice.below(self.groups.len());
                let pieces = &mut self.groups[group].1;
                match what {
                    5 if !pieces.is_empty() => {
                        let gone = dice.below(pieces.len());
                        pieces.remove(gone);
                    }
                    6 => pieces.push(Written::roll(dice)),
                    7 if !pieces.is_empty() => {
                        let turn = dice.below(pieces.len());
                        pieces.rotate_left(turn);
                    }
                    _ if pieces.is_empty() => {}
                    _ => {
                        let which = dice.below(pieces.len());
                        pieces[which].change(dice);
                    }
                }
            }
        }
    }

    /// Keys are told apart, as an app has to.
    fn tell_apart(&mut self) {
        let mut seen = HashSet::new();
        self.groups.retain(|(key, _)| seen.insert(key.clone()));
        for (_, pieces) in &mut self.groups {
            let mut seen = HashSet::new();
            pieces.retain(|piece| seen.insert(piece.key.clone()));
        }
    }

    /// One run of the view. The window lives as long as what this returns.
    fn view(&self, stage: &Stage) -> Vec<El> {
        stage.set_env(self.env);
        let mut elements = Vec::new();
        let mut ink = None;
        for (key, pieces) in &self.groups {
            let mut group = stage.group(key);
            let mut row = rune::row();
            for written in pieces {
                let mut piece = group.piece(&written.key, written.glass);
                piece = piece.corners(written.radii).shown(written.shown);
                piece = piece.disabled(written.disabled);
                piece = piece.stagger(written.turn.0, written.turn.1);
                if let Some(parent) = &written.behind {
                    piece = piece.behind(parent);
                }
                piece = match written.travel {
                    0 => piece,
                    1 => piece.unrolls(),
                    _ => piece.opens(),
                };
                if written.quick {
                    piece = piece.quick();
                }
                if written.arrives {
                    piece = piece.arrives();
                }
                ink = Some(piece.ink());
                row = row.child(piece.on_press(|(): &mut ()| {}).el());
            }
            if self.sweeps {
                row = group.sweep(row, |(): &mut (), _, _| {});
            }
            elements.push(group.el(row));
        }
        if let Some(ink) = ink {
            let mut bar = Selection::new(stage, "bar", self.selected, &ink);
            bar = bar.thickness(self.thickness);
            for length in &self.cells {
                bar = bar.cell(*length, "cell", |_| rune::el());
            }
            elements.push(bar.on_choose(|(): &mut (), _, _| {}));
        }
        elements
    }

    /// What Rune would report of its layout.
    fn laid(&self, stage: &Stage) -> (Vec<Surface>, Vec<Laid>) {
        let inner = stage.0.borrow();
        let (mut surfaces, mut laid) = (Vec::new(), Vec::new());
        for (key, pieces) in &self.groups {
            let state = inner.groups.iter().find(|g| *g.key == **key).unwrap();
            surfaces.push(Surface {
                slot: u32::try_from(surfaces.len()).unwrap(),
                group: state.id,
                corner: [10.0, 20.0],
            });
            for written in pieces {
                let piece = state.pieces.iter().find(|p| *p.key == *written.key);
                let (Some(piece), Some(area)) = (piece, written.area) else {
                    continue;
                };
                laid.push(Laid {
                    group: state.id,
                    piece: piece.id,
                    area,
                    radii: written.radii,
                });
            }
        }
        // An element that cannot be seen is not painted.
        surfaces.retain(|s| {
            let state = inner.groups.iter().find(|g| g.id == s.group);
            state.is_some_and(|g| g.there.get() > 0.0)
        });
        (surfaces, laid)
    }

    fn frame(&self, stage: &Stage, dt: f32) -> Vec<Draw> {
        let (surfaces, laid) = self.laid(stage);
        let draws = stage.frame(&surfaces, &laid, 1.5, dt);
        for draw in &draws {
            assert!(draw.shapes.len() <= MAX_PIECES);
            for shape in &draw.shapes {
                let numbers = numbers(shape);
                assert!(numbers.iter().all(|v| v.is_finite()), "{shape:?}");
                assert!(shape.rect[2] >= 0.0 && shape.rect[3] >= 0.0, "{shape:?}");
                assert!(shape.radii.iter().all(|r| *r >= 0.0), "{shape:?}");
            }
        }
        let inner = stage.0.borrow();
        for state in &inner.groups {
            let glass = state.bodies(&inner.air()).iter().any(Option::is_some);
            let there = state.there.get();
            assert!(there > 0.5 || !glass, "glass is left out");
        }
        for piece in inner.groups.iter().flat_map(|g| &g.pieces) {
            let lives = &piece.lives;
            let opacity = lives.opacity.get();
            assert!((0.0..=1.0).contains(&opacity), "{opacity}");
            for value in [
                lives.offset.get(),
                lives.window.get(),
                [lives.wide.get(), lives.high.get()],
                lives.inside.get(),
            ] {
                // Rune keeps the last number and caps an infinite one: neither must come to that.
                assert!(value.iter().all(|v| v.abs() < 1e30), "{value:?}");
            }
        }
        draws
    }

    /// Frames until nothing moves, and what is drawn then.
    fn rest(&self, stage: &Stage, story: &str) -> Vec<Draw> {
        for _ in 0..REST {
            self.frame(stage, FRAME);
            if !stage.moving() {
                return self.frame(stage, FRAME);
            }
        }
        let inner = stage.0.borrow();
        let air = inner.weather.air(&inner.env);
        let moving: Vec<_> = inner
            .groups
            .iter()
            .flat_map(|g| &g.pieces)
            .filter(|p| !p.rests(&air))
            .collect();
        panic!("{story}: it never rests: {moving:#?} {:?}", inner.markers);
    }
}

fn numbers(shape: &crate::render::Shape) -> Vec<f32> {
    [
        shape.rect,
        shape.radii,
        shape.tone,
        shape.ink,
        shape.fx,
        shape.touch,
        shape.more,
    ]
    .concat()
}

/// Where a pointer was last is remembered, and shows nowhere without a press.
fn at_rest(mut draws: Vec<Draw>) -> Vec<Draw> {
    for shape in draws.iter_mut().flat_map(|draw| &mut draw.shapes) {
        shape.touch[0] = 0.0;
        shape.touch[1] = 0.0;
    }
    draws
}

/// What the pointer does, as Rune hands it to the stage.
fn act(stage: &Stage, dice: &mut Dice) {
    let all: Vec<(u32, u32)> = {
        let inner = stage.0.borrow();
        let ids = |g: &GroupState| g.pieces.iter().map(|p| (g.id, p.id)).collect::<Vec<_>>();
        inner.groups.iter().flat_map(ids).collect()
    };
    if all.is_empty() {
        return;
    }
    let (group, mut piece) = dice.one(&all);
    if dice.chance(0.1) {
        // Of an element that is still there while the stage has forgotten its piece.
        piece = 0x00ff_ffff;
    }
    let at = [dice.number(300.0), dice.number(200.0)];
    match dice.below(6) {
        0 | 1 => stage.press(group, piece, dice.chance(0.6)),
        2 => stage.hover(group, piece, dice.chance(0.6)),
        3 => {
            stage.touch(group, piece, at);
        }
        4 => {
            stage.sweep(group, at);
        }
        _ => stage.end_sweep(group),
    }
}

/// The pointer leaves the window.
fn let_go(stage: &Stage) {
    for group in &mut stage.0.borrow_mut().groups {
        group.swept = None;
        for piece in &mut group.pieces {
            piece.pressed = false;
            piece.hovered = false;
        }
    }
}

/// One history of a window of `steps` changes, from the numbers of `seed`.
fn live(seed: u32, steps: usize) {
    let mut dice = Dice::new(seed);
    let stage = Stage::new();
    let mut window = Window::default();
    let mut elements = Vec::new();
    for _ in 0..steps {
        for _ in 0..=dice.below(3) {
            window.change(&mut dice);
        }
        window.tell_apart();
        elements = window.view(&stage);
        // On average three frames, and often none between two runs of the view.
        while dice.chance(0.75) {
            act(&stage, &mut dice);
            window.frame(&stage, dice.time());
        }
    }
    let story = format!("seed {seed}");
    let_go(&stage);
    let old = at_rest(window.rest(&stage, &story));
    let fresh = Stage::new();
    let others = window.view(&fresh);
    window.frame(&fresh, FRAME);
    let new = at_rest(window.rest(&fresh, &story));
    assert_eq!(
        format!("{old:#?}"),
        format!("{new:#?}"),
        "{story}: the past shows"
    );
    drop((elements, others));
    window.groups.clear();
    window.frame(&stage, FRAME);
    assert_eq!(stage.held(), (0, 0), "{story}");
    assert!(stage.0.borrow().markers.is_empty(), "{story}");
}

/// `GLASS_SEEDS=1000+5000` while it is built has it run 5,000 others.
#[test]
fn any_history_ends_like_none() {
    let (first, count) = option_env!("GLASS_SEEDS").map_or((1, 40), |v| {
        let (a, b) = v.split_once('+').unwrap();
        (a.parse().unwrap(), b.parse().unwrap())
    });
    for seed in first..first + count {
        live(seed, 40);
    }
}

fn quiet() -> Glass {
    Glass::regular(Color::WHITE, Color::BLACK)
}

/// A piece of 40 points as an app writes it when nothing is odd, the `at`th of a row.
fn plain(at: u8) -> Written {
    Written {
        key: format!("p{at}"),
        glass: quiet(),
        radii: [8.0; 4],
        behind: None,
        shown: true,
        disabled: false,
        turn: (0, 1),
        travel: 0,
        quick: false,
        arrives: false,
        area: Some(Area {
            centre: [f32::from(at) * 50.0, 40.0],
            half: [20.0; 2],
        }),
    }
}

fn row(pieces: Vec<Written>) -> Window {
    Window {
        groups: vec![("g".to_owned(), pieces)],
        sweeps: true,
        ..Window::default()
    }
}

/// Runs the view, two frames, and gives what the second one draws.
fn drawn(window: &Window, stage: &Stage) -> (Vec<El>, Vec<Draw>) {
    let elements = window.view(stage);
    window.frame(stage, FRAME);
    (elements, window.frame(stage, FRAME))
}

/// A bar that has no places yet is laid out without any room. No line of glass stands there, neither
/// by itself nor under a press or on the way out of another piece, and it is glass once it has some.
#[test]
fn what_has_no_room_is_no_glass() {
    for half in [[0.0, 28.0], [28.0, 0.0], [0.0, f32::NAN]] {
        for travel in 0..3 {
            let stage = Stage::new();
            let mut window = row(vec![plain(0), plain(1)]);
            let piece = &mut window.groups[0].1[1];
            (piece.travel, piece.behind) = (travel, Some("p0".to_owned()));
            (piece.shown, piece.area.as_mut().unwrap().half) = (false, half);
            let _elements = drawn(&window, &stage);
            window.groups[0].1[1].shown = true;
            let (_elements, _) = drawn(&window, &stage);
            for _ in 0..60 {
                let shapes = &window.frame(&stage, FRAME)[0].shapes;
                assert_eq!(shapes.len(), 1, "{half:?}, {travel}");
            }
            window.groups[0].1[1].area = plain(1).area;
            let shapes = &window.frame(&stage, FRAME)[0].shapes;
            assert_eq!(shapes.len(), 2, "{half:?}, {travel}");
        }
    }
}

#[test]
fn a_frame_of_no_length_moves_nothing_and_breaks_nothing() {
    let stage = Stage::new();
    let mut window = row(vec![plain(0)]);
    let _elements = drawn(&window, &stage);
    window.groups[0].1[0].shown = false;
    let _elements = window.view(&stage);
    window.frame(&stage, FRAME);
    let before = stage.0.borrow().groups[0].pieces[0].lives.opacity.get();
    for dt in [f32::NAN, 0.0, -1.0, f32::NEG_INFINITY] {
        window.frame(&stage, dt);
        let now = stage.0.borrow().groups[0].pieces[0].lives.opacity.get();
        assert_eq!(now.to_bits(), before.to_bits(), "after {dt}");
        assert!(stage.moving());
    }
    window.frame(&stage, f32::INFINITY);
    window.rest(&stage, "after an endless frame");
}

#[test]
fn the_last_of_a_long_row_does_not_come_minutes_later() {
    for turn in [(900, 1000), (usize::MAX, usize::MAX), (0, usize::MAX)] {
        let stage = Stage::new();
        let mut late = plain(0);
        late.turn = turn;
        let mut window = row(vec![late]);
        let _elements = window.view(&stage);
        for shown in [false, true, false] {
            window.groups[0].1[0].shown = shown;
            let _elements = window.view(&stage);
            window.rest(&stage, "a late piece");
        }
    }
}

/// The group is painted by depth, and which pieces are one too many follows the order they are
/// written in. The two must agree, or one piece is neither glass nor opaque.
#[test]
fn the_pieces_too_many_are_those_that_are_opaque() {
    let count = u8::try_from(MAX_PIECES).unwrap();
    let mut pieces: Vec<Written> = (0..=count).map(plain).collect();
    pieces.last_mut().unwrap().behind = Some("p0".to_owned());
    let window = row(pieces);
    let stage = Stage::new();
    let (_elements, draws) = drawn(&window, &stage);
    let mut places: Vec<f32> = draws[0].shapes.iter().map(|s| s.rect[0]).collect();
    places.sort_by(f32::total_cmp);
    let first: Vec<f32> = (0..count).map(|at| f32::from(at) * 75.0).collect();
    assert_eq!(places, first);
}

#[test]
fn a_piece_behind_itself_is_behind_none() {
    let mut own = plain(0);
    own.behind = Some("p0".to_owned());
    let [of_itself, of_none] = [own, plain(0)].map(|mut piece| {
        piece.shown = false;
        let stage = Stage::new();
        let mut window = row(vec![piece]);
        let _elements = drawn(&window, &stage);
        window.groups[0].1[0].shown = true;
        let _elements = window.view(&stage);
        let film = (0..60).map(|_| window.frame(&stage, FRAME));
        format!("{:?}", film.collect::<Vec<_>>())
    });
    assert_eq!(of_itself, of_none);
}

/// A drag is on a piece when that goes, is disabled, or is no longer written.
#[test]
fn a_sweep_leaves_a_piece_that_answers_no_more() {
    for way in 0..3 {
        let stage = Stage::new();
        let mut window = row(vec![plain(0), plain(1)]);
        let _elements = drawn(&window, &stage);
        let group = stage.0.borrow().groups[0].id;
        // From the corner of the group, which `Window::laid` puts at 10, 20.
        let at = [0.0, 20.0];
        assert_eq!(stage.sweep(group, at).as_deref(), Some("p0"));
        let pieces = &mut window.groups[0].1;
        match way {
            0 => pieces[0].shown = false,
            1 => pieces[0].disabled = true,
            _ => {
                pieces.remove(0);
            }
        }
        let _elements = window.view(&stage);
        for _ in 0..30 {
            window.frame(&stage, FRAME);
        }
        let grown = Piece::grown;
        let most = stage.0.borrow().groups[0]
            .pieces
            .iter()
            .map(grown)
            .fold(0.0, f32::max);
        assert!(most < 0.2, "{way}: still pressed by {most}");
        if way == 2 {
            // Nothing is swept any more, so a press counts again.
            let other = stage.0.borrow().groups[0].pieces[0].id;
            stage.press(group, other, true);
            for _ in 0..30 {
                window.frame(&stage, FRAME);
            }
            assert!(stage.0.borrow().groups[0].pieces[0].grown() > 0.8);
        }
        assert_eq!(stage.sweep(group, at).as_deref(), Some("p1"), "{way}");
    }
}

#[test]
fn ids_start_again_and_pass_over_those_in_use() {
    let stage = Stage::new();
    let mut window = row(vec![plain(0)]);
    let _elements = drawn(&window, &stage);
    stage.0.borrow_mut().ids = LAST_ID - 1;
    window
        .groups
        .push(("h".to_owned(), vec![plain(1), plain(2)]));
    let (_elements, draws) = drawn(&window, &stage);
    let inner = stage.0.borrow();
    let ids: Vec<u32> = inner
        .groups
        .iter()
        .flat_map(|g| g.pieces.iter().map(|p| p.id).chain([g.id]))
        .collect();
    assert_eq!(ids.iter().collect::<HashSet<_>>().len(), 5, "{ids:?}");
    assert!(ids.iter().all(|id| f32::from_bits(*id).is_finite()));
    let shapes: Vec<usize> = draws.iter().map(|draw| draw.shapes.len()).collect();
    assert_eq!(shapes, [1, 2]);
}

/// Endless choices, and so many large ones that the marker is far from 0.
#[test]
fn a_marker_among_odd_choices_rests() {
    for length in [f32::INFINITY, f32::MAX, f32::NAN, 1e5] {
        let stage = Stage::new();
        let mut window = row(vec![plain(0)]);
        window.cells = vec![length; 200];
        window.thickness = length;
        let mut elements = Vec::new();
        for selected in [0, 199, 3, 150] {
            window.selected = Some(selected);
            elements = window.view(&stage);
            window.rest(&stage, "a marker");
        }
        drop(elements);
    }
}

/// The view takes the handler away in the middle of a drag.
#[test]
fn a_sweep_ends_with_its_handler() {
    let stage = Stage::new();
    let mut window = row(vec![plain(0), plain(1)]);
    let mut elements = drawn(&window, &stage).0;
    let group = stage.0.borrow().groups[0].id;
    let pressed = || stage.0.borrow().groups[0].pieces[0].grown();
    stage.sweep(group, [0.0, 20.0]);
    for sweeps in [true, false] {
        window.sweeps = sweeps;
        elements = window.view(&stage);
        for _ in 0..90 {
            window.frame(&stage, FRAME);
        }
        assert_eq!(pressed() > 0.9, sweeps, "{}", pressed());
    }
    drop(elements);
}

/// A program that is only driven, or whose window has no compositor for the glass, draws no frame
/// in which the stage could let go.
#[test]
fn views_that_are_never_drawn_do_not_add_up() {
    let stage = Stage::new();
    for round in 0..2000 {
        let mut window = row(vec![plain(0)]);
        window.groups[0].0 = format!("g{round}");
        window.cells = vec![40.0];
        let elements = window.view(&stage);
        let ink = Live::new(Color::BLACK);
        let more = Selection::new(&stage, &format!("bar {round}"), None, &ink);
        drop((elements, more.on_choose(|(): &mut (), _, _| {})));
        let held = (stage.held().0, stage.0.borrow().markers.len());
        assert!(held.0 <= 64 && held.1 <= 64, "{held:?} after {round}");
    }
}

/// Glass painted twice in one place bends the picture twice.
#[test]
fn of_two_groups_with_one_key_the_last_is_glass_once() {
    let stage = Stage::new();
    let mut window = row(vec![plain(0)]);
    window.groups.push(("g".to_owned(), vec![plain(1)]));
    for _ in 0..3 {
        let _elements = window.view(&stage);
        let (surfaces, laid) = window.laid(&stage);
        assert_eq!(surfaces.len(), 2);
        let draws = stage.frame(&surfaces, &laid, 1.0, FRAME);
        assert_eq!(draws.len(), 1);
        assert_eq!((draws[0].slot, draws[0].shapes.len()), (1, 1));
        assert_eq!(stage.held(), (1, 1));
    }
}

#[test]
fn what_is_disabled_takes_no_press() {
    let stage = Stage::new();
    let mut off = plain(0);
    off.disabled = true;
    let window = row(vec![off]);
    let _elements = drawn(&window, &stage);
    let [group, piece] = {
        let group = &stage.0.borrow().groups[0];
        [group.id, group.pieces[0].id]
    };
    stage.press(group, piece, true);
    for _ in 0..30 {
        window.frame(&stage, FRAME);
    }
    assert!(stage.0.borrow().groups[0].pieces[0].grown() < 1e-3);
}

/// A sweep goes over some points past the middle of a gap, and not at it.
#[test]
fn a_hand_at_a_boundary_stays_on_its_piece() {
    let stage = Stage::new();
    let window = row(vec![plain(0), plain(1)]);
    let _elements = drawn(&window, &stage);
    let (group, middle) = {
        let group = &stage.0.borrow().groups[0];
        let [a, b] = [0, 1].map(|at| group.pieces[at].place.unwrap().centre[0]);
        (group.id, f32::midpoint(a, b) - group.corner[0])
    };
    let on = |x: f32| stage.sweep(group, [x, 0.0]).unwrap().to_string();
    assert_eq!(on(middle - 10.0), "p0");
    assert_eq!(on(middle + 1.0), "p0", "it went over at the middle");
    assert_eq!(on(middle + 6.0), "p1");
    assert_eq!(on(middle - 1.0), "p1", "it went back at the middle");
    assert_eq!(on(middle - 6.0), "p0");
}

/// The first step after a rest is one frame of the display, also when the last frame was late.
#[test]
fn a_late_frame_does_not_make_the_next_motion_jump() {
    let first = |late: f32| {
        let stage = Stage::new();
        let mut window = row(vec![plain(0)]);
        let _elements = drawn(&window, &stage);
        window.groups[0].1[0].shown = false;
        let _elements = window.view(&stage);
        while stage.moving() || stage.0.borrow().pace.is_none() {
            window.frame(&stage, FRAME);
        }
        stage.0.borrow_mut().moving = true;
        window.frame(&stage, late);
        assert!(!stage.moving());
        window.groups[0].1[0].shown = true;
        let _elements = window.view(&stage);
        window.frame(&stage, 1.0);
        stage.0.borrow().groups[0].pieces[0].lives.opacity.get()
    };
    let (even, late) = (first(FRAME), first(0.05));
    assert!((even - late).abs() < 1e-6, "{late} instead of {even}");
}

#[test]
fn a_parent_keeps_its_form_without_motion() {
    let widest = |reduced_motion: bool| {
        let stage = Stage::new();
        let mut child = plain(1);
        child.behind = Some("p0".to_owned());
        child.shown = false;
        // Lower than its parent, or the two would be a row and end in one round form.
        child.area = Some(Area {
            centre: [50.0, 40.0],
            half: [8.0; 2],
        });
        let mut window = row(vec![plain(0), child]);
        window.env.reduced_motion = reduced_motion;
        let _elements = drawn(&window, &stage);
        let form = |draws: &[Draw]| {
            let last = draws[0].shapes.last().unwrap();
            [last.rect, last.radii].concat()
        };
        let rest = form(&window.frame(&stage, FRAME));
        window.groups[0].1[1].shown = true;
        let _elements = window.view(&stage);
        (0..40)
            .map(|_| form(&window.frame(&stage, FRAME)))
            .map(|now| now.iter().zip(&rest).map(|(a, b)| (a - b).abs()).sum())
            .fold(0.0_f32, f32::max)
    };
    assert!(
        widest(false) > 0.1,
        "a piece that leaves pulls at its parent"
    );
    assert!(widest(true) < 1e-3);
}

/// The button that hides a whole row is a pill. With one of them out it is what the view asks for.
#[test]
fn one_that_is_still_out_keeps_the_row_open() {
    let stage = Stage::new();
    let mut window = row((0..3).map(plain).collect());
    for piece in &mut window.groups[0].1[1..] {
        piece.behind = Some("p0".to_owned());
    }
    for (out, radius) in [
        ([false; 2], 20.0),
        ([true, false], 8.0),
        ([false, true], 8.0),
    ] {
        for (piece, out) in window.groups[0].1[1..].iter_mut().zip(out) {
            piece.shown = out;
        }
        let _elements = window.view(&stage);
        let draws = window.rest(&stage, "a row");
        let button = draws[0].shapes.iter().find(|s| s.rect[0].abs() < 0.1);
        let radii = button.unwrap().radii;
        assert_eq!(radii.map(f32::round), [radius * 1.5; 4], "{out:?}");
    }
}

/// What comes out first goes back last, so that no piece goes home through another.
#[test]
fn the_last_one_out_goes_back_first() {
    let stage = Stage::new();
    let mut window = row((0..4).map(plain).collect());
    for (index, piece) in window.groups[0].1[1..].iter_mut().enumerate() {
        piece.behind = Some("p0".to_owned());
        piece.turn = (index, 3);
        piece.shown = false;
    }
    let _elements = window.view(&stage);
    window.rest(&stage, "a row that is away");
    for shown in [true, false] {
        for piece in &mut window.groups[0].1[1..] {
            piece.shown = shown;
        }
        let _elements = window.view(&stage);
        let places = || -> Vec<f32> {
            let inner = stage.0.borrow();
            let mut pieces: Vec<_> = inner.groups[0].pieces.iter().collect();
            pieces.sort_by_key(|p| p.id);
            let away = pieces.iter().skip(1);
            away.map(|p| p.lives.offset.get()[0]).collect()
        };
        let start = places();
        let mut began = Vec::new();
        for _ in 0..30 {
            window.frame(&stage, FRAME / 4.0);
            let now = places();
            for (at, (now, start)) in now.iter().zip(&start).enumerate() {
                if now.to_bits() != start.to_bits() && !began.contains(&at) {
                    began.push(at);
                }
            }
        }
        let wanted = if shown { [0, 1, 2] } else { [2, 1, 0] };
        assert_eq!(began, wanted, "shown: {shown}");
        window.rest(&stage, "a row on its way");
    }
}

/// Of a piece that is written twice the first place counts.
#[test]
fn a_piece_written_twice_lies_where_it_was_first() {
    let stage = Stage::new();
    let window = row(vec![plain(0), plain(1), plain(0)]);
    let _elements = window.view(&stage);
    let inner = stage.0.borrow();
    let keys: Vec<&str> = inner.groups[0].pieces.iter().map(|p| &*p.key).collect();
    assert_eq!(keys, ["p0", "p1"]);
}
