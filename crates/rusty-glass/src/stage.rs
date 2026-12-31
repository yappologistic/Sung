//! What moves, kept between frames.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::{Rc, Weak};
use std::sync::Arc;

use rune::{Color, Live};

use crate::adapt::{Ask, Reading};
use crate::env::{Air, Env, Weather};
use crate::grip::Grip;
use crate::group::Group;
use crate::material::{Glass, Look};
use crate::piece::{Area, Body, Lives, Piece, Place, Pull, Spec, point};
use crate::progress::Progress;
use crate::render::{Draw, MAX_PIECES, frost};
use crate::selection::Marker;
use crate::wave::Wave;

/// The largest step motion takes, in seconds. After a stall things continue, they do not leap.
const LONGEST_STEP: f32 = 0.05;
/// The most a movement takes for its first step, in seconds, before any frame has told how long one
/// is. It is what Rune gives its own movements then.
const FIRST_STEP: f32 = 1.0 / 120.0;
/// A sweep moves on when the pointer is this many points past the middle of a gap, so that a
/// hand at the boundary does not flicker between two pieces.
const SWEEP_SLACK: f32 = 4.0;
/// The fewest groups, or markers, with which a stage looks for some to forget outside of a frame.
const FEW: usize = 32;
/// Ids travel through Rune as the bits of an `f32`. Beyond this one, the largest finite number,
/// some are no numbers, and a copy of those need not have the same bits.
const LAST_ID: u32 = f32::MAX.to_bits();

/// Holds all motion of the glass in one window.
///
/// Keep one in the state of the window, and another one for each further window: a stage moves on
/// with every frame that is drawn from it. A clone is another handle to the same stage. Everything
/// runs on the UI thread.
///
/// The view says what is there, and the stage finds the way: the app holds one `bool` for a piece
/// that comes and goes, and no animation. What belongs to a group is dropped after its element is
/// gone, so a stage never holds more than the window shows.
///
/// ```
/// use rune::{Color, Cx, El, row};
/// use rusty_glass::{Env, Glass, Stage};
///
/// struct App { glass: Stage }
///
/// fn view(app: &App, cx: &mut Cx<App>) -> El {
///     // Once, at the top.
///     app.glass.set_env(Env::of(cx, Color::BLACK));
///     let mut group = app.glass.group("bar");
///     let bar = group
///         .piece("bar", Glass::regular(Color::WHITE, Color::BLACK))
///         .size(320.0, 56.0)
///         .pill()
///         .el();
///     group.el(row().child(bar))
/// }
/// ```
#[derive(Clone, Debug, Default)]
pub struct Stage(Rc<RefCell<Inner>>);

#[derive(Debug, Default)]
struct Inner {
    env: Env,
    weather: Weather,
    /// The id given last.
    ids: u32,
    /// In the order of their ids.
    groups: Vec<GroupState>,
    markers: Vec<Marker>,
    progress: Vec<Progress>,
    grips: Vec<Grip>,
    waves: Vec<Wave>,
    /// With as many of one kind it looks which of them are still there: twice
    /// what it found last time, so that it costs nothing in a window that has many.
    room: usize,
    moving: bool,
    /// Whether the card draws no glass, so that every piece is a plain surface.
    plain: bool,
    /// Whether the view was written since the last frame.
    written: bool,
    /// How long the last frames took, in seconds: the pace of the display.
    pace: Option<[f32; 2]>,
}

#[derive(Debug)]
struct GroupState {
    id: u32,
    key: Rc<str>,
    alive: Weak<()>,
    /// Opacity of the surface: 1 while there is glass in it, else 0. Rune passes over an element
    /// that cannot be seen, and does not copy the window for it.
    there: Live<f32>,
    pieces: Vec<Piece>,
    /// For each piece the place of its parent among them, and whether it is one too many to be
    /// glass. As of the last [`Stage::commit`].
    order: Vec<(Option<usize>, bool)>,
    /// Top left corner in window points.
    corner: [f32; 2],
    swept: Option<u32>,
    /// Held by the handler that sweeps. Rune does not end the drag of a handler that the view took
    /// off an element which stays.
    sweeper: Weak<()>,
}

/// A slot Rune laid out this frame: a piece, and where it is in window points.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Laid {
    pub group: u32,
    pub piece: u32,
    pub area: Area,
    /// Its corner radii as Rune drew them, in points.
    pub radii: [f32; 4],
}

/// A group's own slot this frame.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Surface {
    pub slot: u32,
    pub group: u32,
    pub corner: [f32; 2],
}

impl Stage {
    /// An empty stage.
    pub fn new() -> Self {
        Self::default()
    }

    /// Tells the glass what the person asked of their system. Call it at the top of the view.
    pub fn set_env(&self, env: Env) {
        let mut inner = self.0.borrow_mut();
        inner.env = env;
        inner.weather.aim(&env);
    }

    /// The conditions set last.
    pub fn env(&self) -> Env {
        self.0.borrow().env
    }

    /// Starts a group: pieces that share one surface, can join, and push each other.
    ///
    /// `key` tells groups of one window apart. The same key in the next run of the view is the
    /// same group, and its motion goes on. Of two groups with one key in one run only the last has
    /// glass.
    pub fn group(&self, key: &str) -> Group {
        let mut inner = self.0.borrow_mut();
        let found = inner.groups.iter_mut().find(|g| &*g.key == key);
        let (id, alive) = if let Some(group) = found {
            let alive = group.alive.upgrade().unwrap_or_else(|| {
                let alive = Rc::new(());
                group.alive = Rc::downgrade(&alive);
                alive
            });
            (group.id, alive)
        } else {
            inner.make_room();
            let (id, alive) = (inner.new_id(), Rc::new(()));
            let at = inner.groups.partition_point(|g| g.id < id);
            let group = GroupState {
                id,
                key: key.into(),
                alive: Rc::downgrade(&alive),
                there: Live::new(1.0),
                pieces: Vec::new(),
                order: Vec::new(),
                corner: [0.0; 2],
                swept: None,
                sweeper: Weak::new(),
            };
            inner.groups.insert(at, group);
            (id, alive)
        };
        drop(inner);
        Group::new(self.clone(), id, alive)
    }

    /// Whether anything still moves.
    pub fn moving(&self) -> bool {
        self.0.borrow().moving
    }

    /// Lets everything arrive at once. For still pictures and tests of what stands at rest.
    pub fn settle(&self) {
        let mut inner = self.0.borrow_mut();
        for _ in 0..200 {
            inner.step(LONGEST_STEP);
        }
    }

    /// Groups and pieces remembered now.
    pub fn held(&self) -> (usize, usize) {
        let inner = self.0.borrow();
        let pieces = inner.groups.iter().map(|g| g.pieces.len()).sum();
        (inner.groups.len(), pieces)
    }

    /// The key of every piece that is shown, and the colour its glass is made of. For tests of what
    /// an app dresses its glass in.
    pub fn tones(&self) -> Vec<(String, Color)> {
        let inner = self.0.borrow();
        let pieces = inner.groups.iter().flat_map(|group| &group.pieces);
        pieces
            .filter(|piece| piece.spec.shown)
            .map(|piece| (piece.key.to_string(), piece.spec.glass.tone()))
            .collect()
    }

    /// Finds the piece or makes it. Until [`piece`](Self::piece) it stands where it first will.
    pub(crate) fn reserve(&self, group: u32, key: &str, spec: &Spec) -> (u32, Lives) {
        let mut inner = self.0.borrow_mut();
        let known = inner.group(group);
        if let Some(piece) = known.and_then(|g| g.pieces.iter().find(|p| &*p.key == key)) {
            return (piece.id, piece.lives.clone());
        }
        let id = inner.new_id();
        let piece = Piece::new(id, key.into(), spec.clone(), &inner.air());
        let lives = piece.lives.clone();
        if let Some(state) = inner.group(group) {
            state.pieces.push(piece);
        }
        (id, lives)
    }

    /// Hands a piece what the view says about it.
    pub(crate) fn piece(&self, group: u32, key: &str, spec: Spec) -> (u32, Lives) {
        let found = self.reserve(group, key, &spec);
        let air = self.0.borrow().air();
        self.with(group, found.0, |piece| piece.update(spec, &air));
        found
    }

    pub(crate) fn lives(&self, group: u32, key: &str) -> Option<Lives> {
        let inner = self.0.borrow();
        let state = inner.groups.iter().find(|g| g.id == group)?;
        let piece = state.pieces.iter().find(|p| &*p.key == key)?;
        Some(piece.lives.clone())
    }

    /// `color` as it can be seen in every frame, with a contrast of `floor`, on the piece whose ink
    /// is `ink`, or on a thing there that is `on`. `None` if that wears `look` already, for which the
    /// colour was chosen.
    pub(crate) fn tint(
        &self,
        ink: &Live<Color>,
        look: &Look,
        color: Color,
        on: Option<Color>,
        floor: f32,
    ) -> Option<Live<Color>> {
        let mut inner = self.0.borrow_mut();
        let mut pieces = inner.groups.iter_mut().flat_map(|g| &mut g.pieces);
        let piece = pieces.find(|p| Arc::ptr_eq(&ink.source, &p.lives.ink.source))?;
        piece.tint(look, color, on, floor)
    }

    /// Whether glass of the piece can be seen in the next frame.
    pub(crate) fn shows(&self, group: u32, key: &str) -> bool {
        let inner = self.0.borrow();
        let state = inner.groups.iter().find(|g| g.id == group);
        let piece = state.and_then(|g| g.pieces.iter().find(|p| &*p.key == key));
        piece.is_some_and(Piece::is_there)
    }

    /// Ends a run of the view: `seen` are the pieces it wrote, back to front as written. Returns
    /// the opacity of the group's surface.
    pub(crate) fn commit(&self, group: u32, seen: &[u32]) -> Live<f32> {
        let mut inner = self.0.borrow_mut();
        inner.written = true;
        let glassy = inner.glassy();
        let Some(state) = inner.group(group) else {
            return Live::new(1.0);
        };
        state.commit(seen, glassy);
        state.there.clone()
    }

    /// Has every piece of the next view be a plain surface, or glass again. Returns whether that is
    /// a change.
    pub(crate) fn make_plain(&self, plain: bool) -> bool {
        std::mem::replace(&mut self.0.borrow_mut().plain, plain) != plain
    }

    /// How many pieces of a group are glass. The rest are opaque.
    pub(crate) fn glassy(&self) -> usize {
        self.0.borrow().glassy()
    }

    /// Whether the view was written since the last call, and whether a piece turns with the page.
    pub(crate) fn asks(&self) -> (bool, bool) {
        let mut inner = self.0.borrow_mut();
        let written = std::mem::take(&mut inner.written);
        let mut pieces = inner.groups.iter().flat_map(|g| &g.pieces);
        (written, pieces.any(|p| p.spec.other.is_some()))
    }

    /// Tells pieces how bright it is behind them.
    pub(crate) fn found(&self, readings: &[Reading]) {
        let mut inner = self.0.borrow_mut();
        let pieces = inner.groups.iter_mut().flat_map(|g| &mut g.pieces);
        // One that no longer asks would take the answer for that of the next page.
        for piece in pieces.filter(|p| p.spec.other.is_some()) {
            if let Some(mine) = readings.iter().find(|r| r.piece == piece.id) {
                piece.told(mine.light);
            }
        }
    }

    pub(crate) fn touch(&self, group: u32, piece: u32, at: [f32; 2]) -> bool {
        self.with(group, piece, |p| {
            p.touch = point(at);
            p.pressed
        })
        .unwrap_or(false)
    }

    pub(crate) fn press(&self, group: u32, piece: u32, down: bool) {
        self.with(group, piece, |p| p.pressed = down && !p.spec.disabled);
    }

    pub(crate) fn hover(&self, group: u32, piece: u32, over: bool) {
        self.with(group, piece, |p| p.hovered = over);
    }

    fn with<T>(&self, group: u32, piece: u32, f: impl FnOnce(&mut Piece) -> T) -> Option<T> {
        let mut inner = self.0.borrow_mut();
        let state = inner.group(group)?;
        state.pieces.iter_mut().find(|p| p.id == piece).map(f)
    }

    /// What a handler that sweeps the group has to hold.
    pub(crate) fn sweeper(&self, group: u32) -> Rc<()> {
        let mut inner = self.0.borrow_mut();
        let Some(state) = inner.group(group) else {
            return Rc::default();
        };
        let sweeper = state.sweeper.upgrade().unwrap_or_default();
        state.sweeper = Rc::downgrade(&sweeper);
        sweeper
    }

    /// Moves a sweep to the point, in points from the group's corner. Returns the key of the
    /// piece it is on: the nearest of those that answer.
    pub(crate) fn sweep(&self, group: u32, at: [f32; 2]) -> Option<Rc<str>> {
        let mut inner = self.0.borrow_mut();
        let state = inner.group(group)?;
        let at = [at[0] + state.corner[0], at[1] + state.corner[1]];
        let far = |p: &Piece| {
            let place = p.place?;
            let x = (at[0] - place.centre[0]).abs() - place.half[0];
            let y = (at[1] - place.centre[1]).abs() - place.half[1];
            Some(x.max(0.0).hypot(y.max(0.0)))
        };
        let there = state.pieces.iter().filter(|p| p.answers());
        let there = there.filter_map(|p| Some((p, far(p)?)));
        let nearest = there.clone().min_by(|a, b| a.1.total_cmp(&b.1));
        // The one it is on may have gone since, or answer no more.
        let current = there.clone().find(|(p, _)| state.swept == Some(p.id));
        let stays =
            |on: &(&Piece, f32)| nearest.is_some_and(|(_, near)| on.1 <= near + SWEEP_SLACK);
        let on = current.filter(stays).or(nearest).map(|(p, _)| p);
        state.swept = on.map(|p| p.id);
        on.map(|p| p.key.clone())
    }

    pub(crate) fn end_sweep(&self, group: u32) {
        let mut inner = self.0.borrow_mut();
        if let Some(state) = inner.group(group) {
            state.swept = None;
        }
    }

    pub(crate) fn marker<T>(&self, key: &str, f: impl FnOnce(&mut Marker, &Env) -> T) -> T {
        let mut inner = self.0.borrow_mut();
        let env = inner.env;
        if let Some(marker) = inner.markers.iter_mut().find(|m| m.is(key)) {
            return f(marker, &env);
        }
        inner.make_room();
        let mut marker = Marker::new(key);
        let out = f(&mut marker, &env);
        inner.markers.push(marker);
        out
    }

    /// What is done with the progress indicator `key`, which is made if there is none.
    pub(crate) fn progress<T>(&self, key: &str, f: impl FnOnce(&mut Progress, &Env) -> T) -> T {
        let mut inner = self.0.borrow_mut();
        let env = inner.env;
        if let Some(progress) = inner.progress.iter_mut().find(|p| p.is(key)) {
            return f(progress, &env);
        }
        inner.make_room();
        let mut progress = Progress::new(key);
        let out = f(&mut progress, &env);
        inner.progress.push(progress);
        out
    }

    /// The handle of the control `key`, which is made if there is none.
    pub(crate) fn grip<T>(&self, key: &str, f: impl FnOnce(&mut Grip) -> T) -> T {
        let mut inner = self.0.borrow_mut();
        if let Some(grip) = inner.grips.iter_mut().find(|g| g.is(key)) {
            return f(grip);
        }
        inner.make_room();
        let mut grip = Grip::new(key);
        let out = f(&mut grip);
        inner.grips.push(grip);
        out
    }

    /// The wave of the slider `key`, which is made if there is none.
    pub(crate) fn wave<T>(&self, key: &str, f: impl FnOnce(&mut Wave) -> T) -> T {
        let mut inner = self.0.borrow_mut();
        if let Some(wave) = inner.waves.iter_mut().find(|w| w.is(key)) {
            return f(wave);
        }
        inner.make_room();
        let mut wave = Wave::new(key);
        let out = f(&mut wave);
        inner.waves.push(wave);
        out
    }

    /// One frame. Returns what to draw, which is what the content on screen was placed by, and
    /// then moves everything on by `dt` seconds for the next frame.
    pub(crate) fn frame(
        &self,
        surfaces: &[Surface],
        laid: &[Laid],
        scale: f32,
        dt: f32,
    ) -> Vec<Draw> {
        let mut inner = self.0.borrow_mut();
        // By id, for a window with hundreds of groups. Of two with one id the first stays first.
        let mut laid = laid.to_vec();
        laid.sort_by_key(|l| (l.group, l.piece));
        inner.forget();
        for state in &mut inner.groups {
            for piece in &mut state.pieces {
                let me = (state.id, piece.id);
                let at = laid.partition_point(|l| (l.group, l.piece) < me);
                let mine = laid.get(at).filter(|l| (l.group, l.piece) == me);
                if let Some(laid) = mine {
                    piece.face(laid.radii);
                }
                piece.settle(mine.map(|l| l.area));
            }
        }
        let air = inner.air();
        let mut draws = Vec::with_capacity(surfaces.len());
        // Two surfaces of one group are two groups with one key. The last has the pieces.
        let mut drawn = HashSet::new();
        for surface in surfaces.iter().rev() {
            if !drawn.insert(surface.group) {
                continue;
            }
            let Some(state) = inner.group(surface.group) else {
                continue;
            };
            state.corner = surface.corner;
            let shapes: Vec<_> = state
                .bodies(&air)
                .into_iter()
                .zip(state.pieces.iter().zip(&state.order))
                .filter(|(_, (piece, (_, opaque)))| !opaque && piece.has_room())
                .filter_map(|(body, (piece, _))| Some((piece, piece.shape(&body?, scale))))
                .collect();
            let asks = shapes
                .iter()
                .filter(|(piece, _)| piece.spec.other.is_some());
            let asks = asks
                .map(|(piece, shape)| Ask {
                    piece: piece.id,
                    rect: shape.rect,
                })
                .collect();
            let shapes = shapes.into_iter().map(|(_, shape)| shape).collect();
            // From all pieces, also those that are away, so that it does not change when they come.
            let height = state
                .pieces
                .iter()
                .filter_map(|p| p.place)
                .map(|place| place.short() * 2.0)
                .fold(0.0, f32::max);
            draws.push(Draw {
                slot: surface.slot,
                shapes,
                style: air.style(frost(height)),
                asks,
            });
        }
        draws.reverse();
        let step = inner.pace(dt);
        inner.step(step);
        draws
    }
}

impl Inner {
    /// See [`Stage::glassy`].
    fn glassy(&self) -> usize {
        if self.plain { 0 } else { MAX_PIECES }
    }

    fn air(&self) -> Air {
        self.weather.air(&self.env)
    }

    fn group(&mut self, id: u32) -> Option<&mut GroupState> {
        let at = self.groups.binary_search_by_key(&id, |g| g.id).ok()?;
        self.groups.get_mut(at)
    }

    /// Drops what no element holds any more.
    fn forget(&mut self) {
        self.groups.retain(|g| g.alive.strong_count() > 0);
        self.markers.retain(Marker::alive);
        self.progress.retain(Progress::alive);
        self.grips.retain(Grip::alive);
        self.waves.retain(Wave::alive);
    }

    /// The same before something is added, for a view that runs and is never drawn.
    fn make_room(&mut self) {
        if self.most() >= self.room.max(FEW) {
            self.forget();
            self.room = 2 * self.most();
        }
    }

    /// As many as there are of what there is most of.
    fn most(&self) -> usize {
        let most = self.groups.len().max(self.markers.len());
        let most = most.max(self.progress.len()).max(self.grips.len());
        most.max(self.waves.len())
    }

    /// An id that nothing here has. They start again when all were given once.
    fn new_id(&mut self) -> u32 {
        loop {
            self.ids = if self.ids < LAST_ID { self.ids + 1 } else { 1 };
            let id = self.ids;
            let mut taken = self.groups.iter();
            if !taken.any(|g| g.id == id || g.pieces.iter().any(|p| p.id == id)) {
                return id;
            }
        }
    }

    /// How far a frame that came `dt` seconds after the last one moves things.
    ///
    /// The first frame after a rest comes at any time, and what changed in it is seen in the next
    /// one: it steps by the length of a frame on this display. With no step at all the answer to a
    /// press would come one frame later than it can.
    fn pace(&mut self, dt: f32) -> f32 {
        // What is no number is no time.
        let dt = if dt > 0.0 { dt.min(LONGEST_STEP) } else { 0.0 };
        // At rest Rune cuts the time to its own first step. A shorter one is a real frame.
        if dt > 0.0 && (self.moving || dt < FIRST_STEP * 0.99) {
            let [_, last] = self.pace.unwrap_or([dt; 2]);
            self.pace = Some([last, dt]);
        }
        if self.moving {
            return dt;
        }
        // One frame that came late does not make the display slow.
        self.pace.map_or(FIRST_STEP, |[a, b]| a.min(b))
    }

    fn step(&mut self, dt: f32) {
        let mut moving = self.weather.step(dt);
        let air = self.air();
        for state in &mut self.groups {
            moving |= state.step(&air, dt);
        }
        for marker in &mut self.markers {
            moving |= marker.step(dt);
        }
        for progress in &mut self.progress {
            moving |= progress.step(dt);
        }
        for grip in &mut self.grips {
            moving |= grip.step(dt);
        }
        for wave in &mut self.waves {
            moving |= wave.step(dt);
        }
        self.moving = moving;
    }
}

impl GroupState {
    /// See [`Stage::commit`]. As many as `glassy` of the pieces are glass.
    fn commit(&mut self, seen: &[u32], glassy: usize) {
        // Backwards, so that of a piece written twice the first place counts.
        let written: HashMap<u32, usize> = seen
            .iter()
            .enumerate()
            .rev()
            .map(|(at, id)| (*id, at))
            .collect();
        self.pieces.retain(|p| written.contains_key(&p.id));
        self.swept = self.swept.filter(|id| written.contains_key(id));
        // A piece lies behind the one it comes out of, and that one behind its own parent. Where
        // they go round in a circle the way up ends after as many steps as there are pieces.
        let parents = self.parents();
        let depth = |piece: usize| {
            let up = |at: &usize| parents.get(*at).copied().flatten();
            std::iter::successors(Some(piece), up)
                .take(parents.len())
                .count()
        };
        let depths: HashMap<u32, usize> = self
            .pieces
            .iter()
            .enumerate()
            .map(|(at, p)| (p.id, depth(at)))
            .collect();
        self.pieces.sort_by_key(|p| {
            let depth = depths.get(&p.id).copied();
            (std::cmp::Reverse(depth), written.get(&p.id).copied())
        });
        let opaque = |p: &Piece| written.get(&p.id).is_some_and(|at| *at >= glassy);
        let opaque: Vec<bool> = self.pieces.iter().map(opaque).collect();
        self.order = self.parents().into_iter().zip(opaque).collect();
        self.show();
    }

    /// Has the surface painted if there is something in it. A piece that was only asked for has its
    /// first glass in the next frame.
    fn show(&self) {
        let there = self.pieces.iter().any(Piece::is_there);
        self.there.set(if there { 1.0 } else { 0.0 });
    }

    /// For each piece the place of the one it comes out of.
    fn parents(&self) -> Vec<Option<usize>> {
        let keys = self.pieces.iter().enumerate().map(|(at, p)| (&*p.key, at));
        let keys: HashMap<&str, usize> = keys.collect();
        let parent = |p: &Piece| keys.get(p.spec.behind.as_deref()?).copied();
        self.pieces.iter().map(parent).collect()
    }

    fn bodies(&self, air: &Air) -> Vec<Option<Body>> {
        let pulls = self.pulls(air);
        let pull = |at: usize| pulls.get(at).copied().unwrap_or_default();
        let body = |(at, piece): (usize, &Piece)| {
            let parent = self.parent(at).and_then(|(at, p)| p.as_parent(pull(at)));
            piece.body(parent.as_ref(), pull(at), air)
        };
        self.pieces.iter().enumerate().map(body).collect()
    }

    /// The piece that the one at this place comes out of, and its place.
    fn parent(&self, of: usize) -> Option<(usize, &Piece)> {
        let at = self.order.get(of)?.0?;
        Some((at, self.pieces.get(at)?))
    }

    /// What the pieces that come out of each one do to its corners.
    fn pulls(&self, air: &Air) -> Vec<Pull> {
        let mut pulls = vec![(0.0_f32, None::<f32>); self.pieces.len()];
        for (at, child) in self.pieces.iter().enumerate() {
            let Some((at, Some(place))) = self.parent(at).map(|(at, p)| (at, p.place)) else {
                continue;
            };
            let Some((strain, kept)) = pulls.get_mut(at) else {
                continue;
            };
            if !air.reduced_motion {
                *strain = strain.max(child.strain(&place));
            }
            // One that is still out keeps the row open.
            if let Some(more) = child.keeps(&place) {
                *kept = Some(kept.map_or(more, |least| least.min(more)));
            }
        }
        let pull = |(strain, kept): (f32, Option<f32>)| Pull {
            strain,
            kept: kept.unwrap_or(0.0),
        };
        pulls.into_iter().map(pull).collect()
    }

    /// Returns whether anything will look different in the next frame.
    fn step(&mut self, air: &Air, dt: f32) -> bool {
        if self.sweeper.strong_count() == 0 {
            self.swept = None;
        }
        let held: Vec<bool> = self
            .pieces
            .iter()
            .map(|p| match self.swept {
                Some(id) => id == p.id && p.answers(),
                None => p.pressed,
            })
            .collect();
        let pressed: Vec<(u32, Place)> = self
            .pieces
            .iter()
            .zip(&held)
            .filter(|(p, held)| **held && p.wanted() && p.spec.pressed.is_none())
            .filter_map(|(p, _)| Some((p.id, p.place?)))
            .collect();
        let mut moving = false;
        for (piece, held) in self.pieces.iter_mut().zip(held) {
            let mut give = [0.0_f32; 4];
            if let Some(place) = piece.place {
                for (_, other) in pressed.iter().filter(|(id, _)| *id != piece.id) {
                    for (sum, more) in give.iter_mut().zip(Piece::yields_to(&place, other)) {
                        *sum = sum.max(more);
                    }
                }
            }
            let rested = piece.rests(air);
            piece.step(air, dt, held, give);
            // One frame more after it lands, to draw it where it landed.
            moving |= !rested || !piece.rests(air);
        }
        let bodies = self.bodies(air);
        for (piece, body) in self.pieces.iter().zip(&bodies) {
            piece.publish(body.as_ref());
        }
        self.show();
        moving
    }
}

/// The material a group's own element falls back to when it has too many pieces.
pub(crate) fn flat(glass: &Glass) -> Color {
    crate::colour::decode(glass.look.flat())
}

#[cfg(test)]
mod tests;
