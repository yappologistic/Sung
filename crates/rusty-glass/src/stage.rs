//! What moves, kept between frames.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use rune::Color;

use crate::env::{Air, Env, Weather};
use crate::group::Group;
use crate::material::Glass;
use crate::piece::{Area, Body, Lives, Parent, Piece, Place, Pull, Spec};
use crate::render::{Draw, MAX_PIECES, frost};
use crate::selection::Marker;

/// The largest step motion takes, in seconds. After a stall things continue, they do not leap.
const LONGEST_STEP: f32 = 0.05;
/// The most a movement takes for its first step, in seconds, before any frame has told how long one
/// is. It is what Rune gives its own movements then.
const FIRST_STEP: f32 = 1.0 / 120.0;
/// A sweep moves on when the pointer is this many points past the middle of a gap, so that a
/// hand at the boundary does not flicker between two pieces.
const SWEEP_SLACK: f32 = 4.0;

/// Holds all motion of the glass in one window. Keep one in the state of the window.
///
/// A clone is another handle to the same stage. Everything runs on the UI thread. What belongs to
/// a group is dropped after its element is gone, so a stage never holds more than the window
/// shows.
#[derive(Clone, Debug, Default)]
pub struct Stage(Rc<RefCell<Inner>>);

#[derive(Debug, Default)]
struct Inner {
    env: Env,
    weather: Weather,
    ids: u32,
    groups: Vec<GroupState>,
    markers: Vec<Marker>,
    moving: bool,
    /// Whether the card draws no glass, so that every piece is a plain surface.
    plain: bool,
    /// How long the last frames took, in seconds: the pace of the display.
    pace: Option<[f32; 2]>,
}

#[derive(Debug)]
struct GroupState {
    id: u32,
    key: Rc<str>,
    alive: Weak<()>,
    pieces: Vec<Piece>,
    /// Top left corner in window points.
    corner: [f32; 2],
    swept: Option<u32>,
}

/// A slot Rune laid out this frame: a piece, and where it is in window points.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Laid {
    pub group: u32,
    pub piece: u32,
    pub area: Area,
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
    /// same group, and its motion goes on.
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
            inner.ids = inner.ids.wrapping_add(1);
            let (id, alive) = (inner.ids, Rc::new(()));
            inner.groups.push(GroupState {
                id,
                key: key.into(),
                alive: Rc::downgrade(&alive),
                pieces: Vec::new(),
                corner: [0.0; 2],
                swept: None,
            });
            (id, alive)
        };
        drop(inner);
        Group::new(self.clone(), id, alive)
    }

    /// Has every piece of the next view be a plain surface, or glass again. Returns whether that is
    /// a change.
    pub(crate) fn make_plain(&self, plain: bool) -> bool {
        std::mem::replace(&mut self.0.borrow_mut().plain, plain) != plain
    }

    /// How many pieces of a group are glass. The rest are opaque.
    pub(crate) fn glassy(&self) -> usize {
        if self.0.borrow().plain { 0 } else { MAX_PIECES }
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
        let air = inner.weather.air(&inner.env);
        let id = inner.ids.wrapping_add(1);
        let new = || Piece::new(id, key.into(), spec.clone(), &air);
        let Some(state) = inner.groups.iter_mut().find(|g| g.id == group) else {
            // Only when a group's builder outlives its element. It gets motionless values.
            return (id, new().lives);
        };
        if let Some(piece) = state.pieces.iter().find(|p| &*p.key == key) {
            return (piece.id, piece.lives.clone());
        }
        let piece = new();
        let lives = piece.lives.clone();
        state.pieces.push(piece);
        inner.ids = id;
        (id, lives)
    }

    /// Hands a piece what the view says about it.
    pub(crate) fn piece(&self, group: u32, key: &str, spec: Spec) -> (u32, Lives) {
        let found = self.reserve(group, key, &spec);
        let air = {
            let inner = self.0.borrow();
            inner.weather.air(&inner.env)
        };
        self.with(group, found.0, |piece| piece.update(spec, &air));
        found
    }

    pub(crate) fn lives(&self, group: u32, key: &str) -> Option<Lives> {
        let inner = self.0.borrow();
        let state = inner.groups.iter().find(|g| g.id == group)?;
        let piece = state.pieces.iter().find(|p| &*p.key == key)?;
        Some(piece.lives.clone())
    }

    /// Ends a run of the view: `seen` are the pieces it wrote, back to front as written.
    pub(crate) fn commit(&self, group: u32, seen: &[u32]) {
        let mut inner = self.0.borrow_mut();
        let Some(state) = inner.groups.iter_mut().find(|g| g.id == group) else {
            return;
        };
        state.pieces.retain(|p| seen.contains(&p.id));
        // A piece lies behind the one it comes out of, and that one behind its own parent.
        let parents: Vec<(Rc<str>, Option<Rc<str>>)> = state
            .pieces
            .iter()
            .map(|p| (p.key.clone(), p.spec.behind.clone()))
            .collect();
        let depth = |key: &Rc<str>| {
            let mut at = key.clone();
            let mut depth = 0_usize;
            while depth < parents.len() {
                let parent = parents.iter().find(|(k, _)| *k == at);
                let Some((_, Some(next))) = parent else { break };
                at = next.clone();
                depth += 1;
            }
            depth
        };
        state.pieces.sort_by_key(|p| {
            let written = seen.iter().position(|id| *id == p.id);
            (std::cmp::Reverse(depth(&p.key)), written)
        });
    }

    pub(crate) fn touch(&self, group: u32, piece: u32, at: [f32; 2]) -> bool {
        self.with(group, piece, |p| {
            p.touch = Some(at);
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
        let state = inner.groups.iter_mut().find(|g| g.id == group)?;
        state.pieces.iter_mut().find(|p| p.id == piece).map(f)
    }

    /// Moves a sweep to the point, in points from the group's corner. Returns the key of the
    /// piece it is on.
    pub(crate) fn sweep(&self, group: u32, at: [f32; 2]) -> Option<Rc<str>> {
        let mut inner = self.0.borrow_mut();
        let state = inner.groups.iter_mut().find(|g| g.id == group)?;
        let at = [at[0] + state.corner[0], at[1] + state.corner[1]];
        let far = |p: &Piece| {
            let place = p.place?;
            let x = (at[0] - place.centre[0]).abs() - place.half[0];
            let y = (at[1] - place.centre[1]).abs() - place.half[1];
            Some(x.max(0.0).hypot(y.max(0.0)))
        };
        let nearest = state
            .pieces
            .iter()
            .filter(|p| p.wanted() && !p.spec.disabled)
            .filter_map(|p| Some((p.id, far(p)?)))
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        let current = state.swept.and_then(|id| {
            let piece = state.pieces.iter().find(|p| p.id == id)?;
            far(piece)
        });
        if current.is_none_or(|current| current > nearest.1 + SWEEP_SLACK) {
            state.swept = Some(nearest.0);
        }
        let id = state.swept?;
        state
            .pieces
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.key.clone())
    }

    pub(crate) fn end_sweep(&self, group: u32) {
        let mut inner = self.0.borrow_mut();
        if let Some(state) = inner.groups.iter_mut().find(|g| g.id == group) {
            state.swept = None;
        }
    }

    pub(crate) fn marker<T>(&self, key: &str, f: impl FnOnce(&mut Marker, &Env) -> T) -> T {
        let mut inner = self.0.borrow_mut();
        let env = inner.env;
        if let Some(marker) = inner.markers.iter_mut().find(|m| m.is(key)) {
            return f(marker, &env);
        }
        let mut marker = Marker::new(key);
        let out = f(&mut marker, &env);
        inner.markers.push(marker);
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
        inner.groups.retain(|g| g.alive.strong_count() > 0);
        inner.markers.retain(Marker::alive);
        for state in &mut inner.groups {
            for piece in &mut state.pieces {
                let mine = |l: &&Laid| l.group == state.id && l.piece == piece.id;
                let area = laid.iter().find(mine).map(|l| l.area);
                piece.settle(area);
            }
        }
        let air = inner.weather.air(&inner.env);
        let mut draws = Vec::with_capacity(surfaces.len());
        for surface in surfaces {
            let Some(state) = inner.groups.iter_mut().find(|g| g.id == surface.group) else {
                continue;
            };
            state.corner = surface.corner;
            let shapes: Vec<_> = state
                .bodies(&air)
                .into_iter()
                .zip(&state.pieces)
                .filter_map(|(body, piece)| Some(piece.shape(&body?, scale)))
                .take(MAX_PIECES)
                .collect();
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
            });
        }
        let step = inner.pace(dt);
        inner.step(step);
        draws
    }
}

impl Inner {
    /// How far a frame that came `dt` seconds after the last one moves things.
    ///
    /// The first frame after a rest comes at any time, and what changed in it is seen in the next
    /// one: it steps by the length of a frame on this display. With no step at all the answer to a
    /// press would come one frame later than it can.
    fn pace(&mut self, dt: f32) -> f32 {
        let dt = dt.clamp(0.0, LONGEST_STEP);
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
        let air = self.weather.air(&self.env);
        for state in &mut self.groups {
            moving |= state.step(&air, dt);
        }
        for marker in &mut self.markers {
            moving |= marker.step(dt);
        }
        self.moving = moving;
    }
}

impl GroupState {
    fn bodies(&self, air: &Air) -> Vec<Option<Body>> {
        self.pieces
            .iter()
            .map(|piece| piece.body(self.parent(piece, air).as_ref(), self.pull(piece, air), air))
            .collect()
    }

    /// What the pieces that come out of this one do to its corners.
    fn pull(&self, piece: &Piece, air: &Air) -> Pull {
        let Some(place) = piece.place else {
            return Pull::default();
        };
        let children = || {
            self.pieces
                .iter()
                .filter(|p| p.spec.behind.as_ref() == Some(&piece.key))
        };
        Pull {
            strain: children()
                .filter(|_| !air.reduced_motion)
                .map(|p| p.strain(&place))
                .fold(0.0, f32::max),
            // One that is still out keeps the row open.
            kept: children()
                .filter_map(|p| p.keeps(&place))
                .min_by(f32::total_cmp)
                .unwrap_or(0.0),
        }
    }

    fn parent(&self, piece: &Piece, air: &Air) -> Option<Parent> {
        let key = piece.spec.behind.as_ref()?;
        let parent = self.pieces.iter().find(|p| p.key == *key)?;
        parent.as_parent(self.pull(parent, air))
    }

    /// Returns whether anything will look different in the next frame.
    fn step(&mut self, air: &Air, dt: f32) -> bool {
        let held: Vec<bool> = self
            .pieces
            .iter()
            .map(|p| match self.swept {
                Some(id) => id == p.id,
                None => p.pressed,
            })
            .collect();
        let pressed: Vec<(u32, Place)> = self
            .pieces
            .iter()
            .zip(&held)
            .filter(|(p, held)| **held && p.wanted())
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
        moving
    }
}

/// The material a group's own element falls back to when it has too many pieces.
pub(crate) fn flat(glass: &Glass) -> Color {
    crate::colour::decode(glass.look.flat())
}
