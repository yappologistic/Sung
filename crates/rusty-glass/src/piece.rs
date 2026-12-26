//! What the stage remembers about one piece, and where the piece is drawn at this moment.

use std::rc::Rc;

use rune::{Color, Live};

use crate::colour;
use crate::env::Air;
use crate::material::{Glass, Look};
use crate::motion::{self, Value};
use crate::render::Shape;

/// Growth of a pressed piece per side, as a share of half its size: 1.12 in all.
const GROWTH: f32 = 0.12;
/// Growth never passes this many points per side, so that a wide bar does not lurch.
const GROWTH_CAP: f32 = 8.0;
/// A neighbour gives up at most this share of its size.
const YIELD_CAP: f32 = 0.4;
/// Pieces farther apart than this, in points, do not push each other.
const NEIGHBOUR: f32 = 24.0;
/// Size of a piece without a parent when it begins to form.
const FORMING: f32 = 0.92;
/// A piece lower than its parent by this share of the height keeps its own height on the way.
/// Nearer to the parent's height it takes that, the more the nearer it is.
const ALIKE: f32 = 0.3;
/// Over this range of progress a piece on its way home is absorbed, and stops pulling at the
/// corners of its parent. The end of the way is slow: waiting for it would look like a second
/// movement.
const ABSORBED: [f32; 2] = [0.05, 0.25];
/// Longest reach of a travelling piece, as a share of half its present size.
const REACH: f32 = 1.6;
/// The same for a piece that unrolls. Rows lie close to each other and are of different lengths on
/// the way: a longer reach would span a sail between their ends.
const ROW_REACH: f32 = 0.8;
/// Opacity of what stands on a disabled piece. Material 3's disabled content.
const DISABLED: f32 = 0.38;
/// Extra density under the pointer, and extra light on the rim.
const HOVER_DENSITY: f32 = 0.04;
const HOVER_RIM: f32 = 0.35;
/// Strength of the glow under a press.
const GLOW: f32 = 0.16;

/// Rune draws text on whole pixels in height, and quarters of one in width, unless its scale
/// changes: then it draws the outlines where they are. So the scale changes while the content moves,
/// by 1/50 of a point in the largest piece.
const STIR: f32 = 1.0001;

/// Opacity of content that is not seen yet and answers already. Rune gives no press to anything at
/// 0.001 or less, and this is a third of one level out of 255.
const UNSEEN: f32 = 0.0013;

/// Values that Rune reads for the content of a piece.
#[derive(Clone, Debug)]
pub(crate) struct Lives {
    pub offset: Live<[f32; 2]>,
    /// For a piece that opens: how far the window in which its content is seen stands from its
    /// place, and its width and height as shares of the piece's own.
    pub window: Live<[f32; 2]>,
    pub wide: Live<f32>,
    pub high: Live<f32>,
    /// Where the content is in that window.
    pub inside: Live<[f32; 2]>,
    /// Scale of the content: 1 at rest, and a hair more, another one in each frame, while it moves.
    pub stir: Live<f32>,
    pub opacity: Live<f32>,
    pub ink: Live<Color>,
}

/// Where the layout put a piece, in window points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Area {
    pub centre: [f32; 2],
    pub half: [f32; 2],
}

/// A rectangle in window points with its corner radii.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Place {
    pub centre: [f32; 2],
    pub half: [f32; 2],
    pub radii: [f32; 4],
}

impl Place {
    fn low(&self, axis: Axis) -> f32 {
        axis.of(self.centre) - axis.of(self.half)
    }

    fn high(&self, axis: Axis) -> f32 {
        axis.of(self.centre) + axis.of(self.half)
    }

    pub(crate) fn short(&self) -> f32 {
        self.half[0].min(self.half[1])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Axis {
    X,
    Y,
}

impl Axis {
    pub(crate) fn of(self, v: [f32; 2]) -> f32 {
        match self {
            Self::X => v[0],
            Self::Y => v[1],
        }
    }

    fn set(self, v: &mut [f32; 2], to: f32) {
        match self {
            Self::X => v[0] = to,
            Self::Y => v[1] = to,
        }
    }

    pub(crate) fn other(self) -> Self {
        match self {
            Self::X => Self::Y,
            Self::Y => Self::X,
        }
    }
}

/// How a piece comes out of its parent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Travel {
    /// It slides out from behind it, joined to it on the way.
    #[default]
    Slides,
    /// The same as a circle, which spreads at the end.
    Unrolls,
    /// A drop leaves the parent and spreads.
    Opens,
}

/// What the view said about the piece last time it ran.
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent wishes of the view, each with a method of its own"
)]
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Spec {
    pub glass: Glass,
    /// Corner radii as the view writes them. The layout would hand them on as well, but there Rune
    /// moves them on a spring of its own, and a spring that follows a spring is late.
    pub radii: [f32; 4],
    pub behind: Option<Rc<str>>,
    pub shown: bool,
    /// Place in a staggered row, and the length of the row.
    pub turn: (usize, usize),
    pub travel: Travel,
    /// It comes and goes at the pace of a menu.
    pub quick: bool,
    /// It was away before it was first written.
    pub arrives: bool,
    pub disabled: bool,
}

/// A piece across frames. All motion of the piece is here.
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent facts about the pointer, not a state in disguise"
)]
#[derive(Debug)]
pub(crate) struct Piece {
    pub id: u32,
    pub key: Rc<str>,
    pub spec: Spec,
    pub lives: Lives,
    pub place: Option<Place>,
    /// Where the pointer is, in points from the piece's corner.
    pub touch: Option<[f32; 2]>,
    pub pressed: bool,
    pub hovered: bool,
    presence: Value,
    delay: f32,
    /// 1 on its way home and while it is there: the parent opens to it.
    homing: Value,
    /// The corners the view asks for. A view that changes them changes the shape, on a spring.
    round: [Value; 4],
    /// What `round` was made from.
    asked: [f32; 4],
    grow: Value,
    /// A press ended before the growth could be seen: it still grows to this much.
    tapped: bool,
    corner: Value,
    glow: Value,
    hover: Value,
    dim: Value,
    /// Low x, high x, low y, high y: points given up to a pressed neighbour.
    give: [Value; 4],
    /// The way from one look to another when the glass is another one. With the strength of all
    /// glass `to` moves on its own.
    from: Look,
    to: Look,
    change: Value,
    outlined: bool,
    /// Not written by the view yet: the first time it stands still.
    fresh: bool,
}

/// What the pieces that come out of another do to its corners: 0 leaves them, 1 makes a pill.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Pull {
    /// From pieces that move out of it or into it.
    pub strain: f32,
    /// From a row that has closed into it.
    pub kept: f32,
}

/// The piece another one comes out of: where it is laid out, and what a press makes of it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Parent {
    pub rest: Place,
    pub now: Place,
}

/// A piece at one moment, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Body {
    pub place: Place,
    /// Where the content is, from the centre of the glass. A piece that unrolls holds its content
    /// at the left end, or at the top, where a row is read from: centred, it would stick out.
    pub lead: [f32; 2],
    pub reach: f32,
    pub presence: f32,
    pub content: f32,
}

fn sub(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn lerp(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

impl Piece {
    pub(crate) fn new(id: u32, key: Rc<str>, spec: Spec, air: &Air) -> Self {
        let lives = Lives {
            offset: Live::new([0.0; 2]),
            window: Live::new([0.0; 2]),
            wide: Live::new(1.0),
            high: Live::new(1.0),
            inside: Live::new([0.0; 2]),
            stir: Live::new(1.0),
            opacity: Live::new(0.0),
            ink: Live::new(Color::BLACK),
        };
        Self::at_rest(id, key, lives, spec, air)
    }

    fn at_rest(id: u32, key: Rc<str>, lives: Lives, spec: Spec, air: &Air) -> Self {
        let look = air.look(&spec.glass);
        let presence = if spec.shown { 1.0 } else { 0.0 };
        let dim = if spec.disabled { DISABLED } else { 1.0 };
        lives.opacity.set(presence * dim);
        lives.ink.set(colour::decode(look.ink));
        Self {
            id,
            key,
            lives,
            place: None,
            touch: None,
            pressed: false,
            hovered: false,
            presence: Value::resting(presence),
            delay: 0.0,
            homing: Value::resting(1.0 - presence),
            round: [Value::resting(0.0); 4],
            asked: spec.radii,
            grow: Value::resting(0.0),
            tapped: false,
            corner: Value::resting(0.0),
            glow: Value::resting(0.0),
            hover: Value::resting(0.0),
            dim: Value::resting(dim),
            give: [Value::resting(0.0); 4],
            from: look,
            to: look,
            change: Value::resting(1.0),
            outlined: air.contrast,
            fresh: true,
            spec,
        }
    }

    /// Takes over what the view says now. Nothing jumps: only targets change.
    pub(crate) fn update(&mut self, spec: Spec, air: &Air) {
        if self.fresh {
            let comes = spec.arrives && spec.shown;
            *self = Self::at_rest(self.id, self.key.clone(), self.lives.clone(), spec, air);
            self.fresh = false;
            if comes {
                self.presence.at = 0.0;
                self.homing = Value::resting(1.0);
                self.lives.opacity.set(UNSEEN);
            }
            return;
        }
        if spec.shown != self.spec.shown {
            let (index, count) = spec.turn;
            let turn = if spec.shown {
                index
            } else {
                // The last one out goes back first.
                count.saturating_sub(index + 1)
            };
            // A piece in flight turns round at once.
            self.delay = if self.presence.rests() {
                motion::STAGGER * count_to_f32(turn)
            } else {
                0.0
            };
            self.presence.to = if spec.shown { 1.0 } else { 0.0 };
            if !spec.shown {
                self.pressed = false;
                self.hovered = false;
            }
        }
        if spec.disabled {
            self.pressed = false;
            self.hovered = false;
        }
        self.dim.to = if spec.disabled { DISABLED } else { 1.0 };
        if spec.glass != self.spec.glass {
            self.recast();
        }
        self.spec = spec;
    }

    /// The look of now becomes the start of a way to another.
    fn recast(&mut self) {
        self.from = self.look();
        self.change = Value {
            at: 0.0,
            speed: 0.0,
            to: 1.0,
        };
    }

    /// Takes over where the layout puts it. Corners the view asks for anew move there. The others
    /// belong to the size and follow it at once, or a pill would lose its ends when the window is
    /// resized.
    pub(crate) fn settle(&mut self, area: Option<Area>) {
        let known = self.place.is_some();
        self.place = area.map(|Area { centre, half }| {
            // A layout that has gone wrong may say less than nothing, or no number at all.
            let half = half.map(|side| side.max(0.0));
            let short = half[0].min(half[1]);
            // A pill is written as a radius beyond any size, and no spring should start out there.
            let radii = self.spec.radii.map(|radius| radius.clamp(0.0, short));
            Place {
                centre,
                half,
                radii,
            }
        });
        let Some(place) = &self.place else { return };
        let asked = self.asked.iter().zip(&self.spec.radii);
        for ((value, to), (before, now)) in self.round.iter_mut().zip(place.radii).zip(asked) {
            if !known || (before.to_bits() == now.to_bits() && value.rests()) {
                *value = Value::resting(to);
            } else {
                value.to = to;
            }
        }
        self.asked = self.spec.radii;
    }

    /// Where it stands when nothing pulls at it.
    fn rest(&self) -> Option<Place> {
        let place = self.place?;
        let short = place.short();
        Some(Place {
            radii: self.round.map(|value| value.at.clamp(0.0, short)),
            ..place
        })
    }

    /// Whether the piece is out, or coming out.
    pub(crate) fn wanted(&self) -> bool {
        self.presence.to > 0.5
    }

    pub(crate) fn rests(&self, air: &Air) -> bool {
        self.presence.rests()
            && self.homing.rests()
            && self.round.iter().all(Value::rests)
            && self.grow.rests()
            && self.corner.rests()
            && self.glow.rests()
            && self.hover.rests()
            && self.dim.rests()
            && self.change.rests()
            && self.give.iter().all(Value::rests)
            // A press that is held stands still at its full size.
            && (!self.tapped || self.grow.at >= motion::TAP)
            && self.to == air.look(&self.spec.glass)
    }

    /// The spring it comes or goes on.
    fn pace(&self, air: &Air) -> motion::Spring {
        if air.reduced_motion {
            return motion::EFFECT;
        }
        let (travels, out) = (self.spec.behind.is_some(), self.spec.shown);
        if self.appears() {
            return motion::APPEAR;
        }
        if self.spec.quick || self.spec.travel == Travel::Opens {
            return if out && travels {
                motion::QUICK
            } else {
                motion::CLOSE
            };
        }
        match (travels, out) {
            (false, _) => motion::FORM,
            (true, true) => motion::EMERGE,
            (true, false) => motion::TUCK,
        }
    }

    fn unrolls(&self) -> bool {
        self.spec.travel == Travel::Unrolls
    }

    /// Whether it is there at once, at its size, and only gains strength.
    fn appears(&self) -> bool {
        self.spec.quick && self.spec.behind.is_none()
    }

    /// Advances everything by `dt` seconds. `held` is whether it counts as pressed, `give` the
    /// points it should give up on each side.
    pub(crate) fn step(&mut self, air: &Air, dt: f32, held: bool, give: [f32; 4]) {
        let grown = !air.reduced_motion;
        // Presence, after its turn has come.
        let wait = self.delay.min(dt);
        self.delay -= wait;
        self.presence.step(self.pace(air), dt - wait, 0.0003);
        let homing = !self.spec.shown && self.delay <= 0.0;
        self.homing.to = if homing { 1.0 } else { 0.0 };
        self.homing.step(motion::CLOSE, dt, 0.0005);
        let round = self.place.map_or(0.0, |place| place.short());
        let corner = |to: f32| {
            if to < round {
                motion::CORNER
            } else {
                motion::CLOSE
            }
        };
        for value in &mut self.round {
            value.step(corner(value.to), dt, 0.02);
        }

        // A tap too short to see still plays most of the growth.
        if held {
            // Without motion there is no growth to wait for, and waiting for it would have the
            // window draw for as long as the button is down.
            self.tapped = grown;
        } else if self.grow.at >= motion::TAP || !grown {
            self.tapped = false;
        }
        let pressed = if held || self.tapped { 1.0 } else { 0.0 };
        self.grow.to = if grown { pressed } else { 0.0 };
        self.grow.step(motion::GROW, dt, 0.001);
        self.corner.to = pressed;
        // A press ends in the corners the piece has.
        let own = self.round.iter().fold(0.0, |most: f32, v| most.max(v.to));
        let back = if pressed > 0.0 { 0.0 } else { own };
        self.corner.step(corner(back), dt, 0.001);
        // Shapes do not travel for someone who asked for less motion: the new one is there at once.
        if !grown {
            self.homing.snap();
            self.round.iter_mut().for_each(Value::snap);
            self.corner.snap();
        }
        self.glow.to = pressed;
        self.glow.step(motion::EFFECT, dt, 0.002);
        self.hover.to = if self.hovered && !self.spec.disabled {
            1.0
        } else {
            0.0
        };
        self.hover.step(motion::EFFECT, dt, 0.002);
        self.dim.step(motion::EFFECT, dt, 0.002);
        for (value, to) in self.give.iter_mut().zip(give) {
            value.to = if grown { to } else { 0.0 };
            value.step(motion::YIELD, dt, 0.02);
        }

        if air.contrast != self.outlined {
            self.outlined = air.contrast;
            self.recast();
        }
        self.to = air.look(&self.spec.glass);
        self.change.step(motion::EFFECT, dt, 0.002);
    }

    /// Writes what Rune draws on the glass. It is presented in the next frame, together with the
    /// glass drawn from the same values.
    pub(crate) fn publish(&self, body: Option<&Body>) {
        if let (Some(body), Some(place)) = (body, &self.place) {
            let glass = sub(body.place.centre, place.centre);
            let offset = [glass[0] + body.lead[0], glass[1] + body.lead[1]];
            if self.spec.travel == Travel::Opens {
                // The window has the corners of the piece at rest. Where the glass is rounder on
                // its way, the window lies as far inside of it as keeps it from sticking out:
                // two corner circles touch when the box is smaller by 1 - 1 / sqrt(2) of the
                // difference of their radii.
                let excess = body.place.radii.iter().zip(place.radii);
                let excess = excess.fold(0.0_f32, |most, (now, own)| most.max(now - own));
                let inset = excess * (1.0 - std::f32::consts::FRAC_1_SQRT_2);
                let share = |axis: Axis| {
                    (axis.of(body.place.half) - inset).max(0.0) / axis.of(place.half).max(0.5)
                };
                self.lives.window.set(glass);
                self.lives.wide.set(share(Axis::X));
                self.lives.high.set(share(Axis::Y));
                self.lives.inside.set(sub(offset, glass));
            } else {
                let stands = offset.map(f32::to_bits) == self.lives.offset.get().map(f32::to_bits);
                self.lives.stir.set(if stands {
                    1.0
                } else if self.lives.stir.get() > STIR {
                    STIR
                } else {
                    1.0 + 2.0 * (STIR - 1.0)
                });
                self.lives.offset.set(offset);
            }
            // The rows of a menu are where they will be, so a hand that knows the way need not wait.
            let answers = self.spec.travel == Travel::Opens && self.wanted();
            let least = if answers { UNSEEN } else { 0.0 };
            self.lives
                .opacity
                .set((body.content * self.dim.at).max(least));
        } else if self.place.is_none() && self.presence.rests() {
            // It was not painted yet, so there is no glass to go with. It stands where it will.
            self.lives.opacity.set(self.presence.at * self.dim.at);
        } else {
            self.lives.opacity.set(0.0);
        }
        self.lives.ink.set(colour::decode(self.look().ink));
    }

    /// Points a pressed piece gains on each side when it is fully grown.
    pub(crate) fn growth(place: &Place) -> [f32; 2] {
        place.half.map(|half| (half * GROWTH).min(GROWTH_CAP))
    }

    /// Points each side of `self` should give to `pressed`.
    pub(crate) fn yields_to(place: &Place, pressed: &Place) -> [f32; 4] {
        let growth = Self::growth(pressed);
        let along = |axis: Axis| {
            let across = axis.other();
            let beside = place.low(across) < pressed.high(across)
                && pressed.low(across) < place.high(across);
            let amount = axis.of(growth).min(axis.of(place.half) * 2.0 * YIELD_CAP);
            let after = place.low(axis) - pressed.high(axis);
            let before = pressed.low(axis) - place.high(axis);
            [after, before].map(|gap| {
                if beside && (0.0..=NEIGHBOUR).contains(&gap) {
                    amount
                } else {
                    0.0
                }
            })
        };
        let ([left, right], [top, bottom]) = (along(Axis::X), along(Axis::Y));
        [left, right, top, bottom]
    }

    /// Whether it is close to its parent: 1 when it hides there or goes home, 0 when it is out.
    fn close(&self) -> f32 {
        let size = motion::plan(self.presence.at, self.unrolls()).size;
        1.0 - size * (1.0 - self.homing.at.clamp(0.0, 1.0))
    }

    /// How much this piece pulls at the corners of the one it comes out of while it moves. A piece
    /// as high as its parent does so only on the way home, where both have one colour: on the way
    /// out the round corners would show as an oval inside the bar.
    pub(crate) fn strain(&self, parent: &Place) -> f32 {
        let Some(rest) = &self.place else { return 0.0 };
        if self.spec.travel == Travel::Opens {
            return 0.0;
        }
        let out = motion::strain(self.presence.at) * self.lower(rest, parent);
        let [gone, whole] = ABSORBED;
        let home = self.homing.at.clamp(0.0, 1.0) * motion::range(self.presence.at, gone, whole);
        out + home - out * home
    }

    /// How much this piece keeps its parent a pill while it is hidden there. Only one of the same
    /// height does: together they are a row that closed, and the shape says so. `None` for one
    /// that has no say, such as a menu.
    pub(crate) fn keeps(&self, parent: &Place) -> Option<f32> {
        let alike = 1.0 - self.lower(self.place.as_ref()?, parent);
        (self.spec.travel == Travel::Slides && alike > 0.0)
            .then(|| alike * self.homing.at.clamp(0.0, 1.0))
    }

    /// 0 for a piece nearly as high as its parent, 1 for one that is much lower.
    fn lower(&self, rest: &Place, parent: &Place) -> f32 {
        let across = way(rest, parent).other();
        let half = if self.unrolls() {
            rest.short()
        } else {
            across.of(rest.half)
        };
        ((1.0 - half / across.of(parent.half).max(1.0)) / ALIKE).clamp(0.0, 1.0)
    }

    /// The place with what a press adds: size, and tighter corners.
    fn pressed_place(&self, rest: &Place, mut place: Place) -> Place {
        let growth = Self::growth(rest).map(|v| v * self.grow.at);
        place.half = [
            (place.half[0] + growth[0]).max(0.5),
            (place.half[1] + growth[1]).max(0.5),
        ];
        let short = place.short();
        let pressed = motion::pressed_radius(rest.short() * 2.0);
        place.radii = place.radii.map(|radius| {
            let radius = radius.min(short);
            lerp(radius, radius.min(pressed), self.corner.at).clamp(0.0, short)
        });
        place
    }

    /// This piece as the parent of another.
    pub(crate) fn as_parent(&self, pull: Pull) -> Option<Parent> {
        let rest = self.rest()?;
        Some(Parent {
            rest,
            now: self.pulled_place(&rest, rest, pull),
        })
    }

    /// The place with what a press and other pieces do to it. The ends of a row that closed can be
    /// squeezed by a press. While something moves out of it or into it, it stays round.
    fn pulled_place(&self, rest: &Place, mut place: Place, pull: Pull) -> Place {
        let short = place.short();
        place.radii = place.radii.map(|radius| lerp(radius, short, pull.kept));
        place = self.pressed_place(rest, place);
        let short = place.short();
        place.radii = place.radii.map(|radius| lerp(radius, short, pull.strain));
        place
    }

    /// Where the piece is now. `None` when there is nothing to draw.
    pub(crate) fn body(&self, parent: Option<&Parent>, pull: Pull, air: &Air) -> Option<Body> {
        let rest = self.rest()?;
        let progress = self.presence.at;
        if progress <= 0.0 {
            return None;
        }
        let mut body = match parent.filter(|_| !air.reduced_motion) {
            Some(parent) if self.spec.travel == Travel::Opens => {
                opening(&rest, &parent.now, progress)
            }
            Some(parent) => self.travelling(&rest, parent, progress),
            None => forming(rest, progress, air.reduced_motion || self.appears()),
        };
        let place = &mut body.place;
        let [left, right, top, bottom] = self.give.map(|side| side.at);
        for (axis, from, to) in [(Axis::X, left, right), (Axis::Y, top, bottom)] {
            let half = axis.of(place.half) - f32::midpoint(from, to);
            axis.set(&mut place.half, half.max(1.0));
            let centre = axis.of(place.centre) + (from - to) * 0.5;
            axis.set(&mut place.centre, centre);
        }
        *place = self.pulled_place(&rest, *place, pull);
        Some(body)
    }

    fn travelling(&self, rest: &Place, parent: &Parent, progress: f32) -> Body {
        let Parent { rest: parent, now } = parent;
        let plan = motion::plan(progress, self.unrolls());
        let way = way(rest, parent);
        let short = rest.short();
        let long = if rest.half[0] >= rest.half[1] {
            Axis::X
        } else {
            Axis::Y
        };
        // A piece that unrolls travels as a circle, to the spot inside its place that is nearest
        // to the parent, and spreads from there.
        let mut seed = rest.centre;
        let mut whole = rest.half;
        if self.unrolls() {
            let spot = axis_clamp(
                long.of(parent.centre),
                rest.low(long) + short,
                rest.high(long) - short,
            );
            long.set(&mut seed, spot);
            whole = [short; 2];
        }
        // It waits with its outer side at the side of the parent, so it is hidden, and shows from
        // the first moment it moves. Nearly as high as the parent, it takes the parent's height
        // and corners while it is close: the two are one bar that grows longer and shorter. A
        // smaller one stays as it is.
        let across = way.other();
        let alike = 1.0 - self.lower(rest, parent);
        let close = self.close();
        let hidden_across = across.of(whole).min(across.of(now.half));
        let mut hidden = whole.map(|v| v.min(way.of(now.half)));
        across.set(&mut hidden, lerp(hidden_across, across.of(now.half), alike));
        // Its outer corners have to be as round as the parent's to stay behind them, and a corner
        // needs a piece as wide as its radius.
        let ends = now
            .radii
            .into_iter()
            .fold(0.0, f32::max)
            .min(way.of(now.half));
        let wide = way.of(hidden).max(ends * alike);
        way.set(&mut hidden, wide);
        let mut half = whole;
        way.set(&mut half, lerp(way.of(hidden), way.of(whole), plan.size));
        across.set(&mut half, lerp(across.of(whole), across.of(hidden), close));
        let mut radii = rest.radii;
        for (radius, theirs) in radii.iter_mut().zip(now.radii) {
            *radius = lerp(radius.min(short), theirs, (1.0 - plan.size) * alike);
        }
        let side = if way.of(seed) >= way.of(parent.centre) {
            1.0
        } else {
            -1.0
        };
        let mut tucked = seed;
        let depth = way.of(now.half) - way.of(hidden);
        way.set(&mut tucked, way.of(parent.centre) + side * depth);
        let room = (across.of(now.half) - across.of(hidden)).max(0.0);
        let home = across.of(parent.centre);
        across.set(
            &mut tucked,
            axis_clamp(across.of(seed), home - room, home + room),
        );
        let mut lead = [0.0; 2];
        let mut centre = [
            lerp(tucked[0], seed[0], progress),
            lerp(tucked[1], seed[1], progress),
        ];
        if self.unrolls() {
            let low = lerp(long.of(centre) - long.of(half), rest.low(long), plan.unroll);
            let high = lerp(
                long.of(centre) + long.of(half),
                rest.high(long),
                plan.unroll,
            );
            // Past the end the whole piece moves on, at its full length.
            let past = if way == long {
                long.of(centre) - long.of(seed)
            } else {
                0.0
            };
            let past = if progress > 1.0 { past } else { 0.0 };
            long.set(&mut centre, f32::midpoint(low, high) + past);
            long.set(&mut half, (high - low) * 0.5);
            long.set(&mut lead, long.of(rest.half) - long.of(half));
        }
        let share = if self.unrolls() { ROW_REACH } else { REACH };
        Body {
            place: Place {
                centre,
                half: half.map(|v| v.max(0.5)),
                radii,
            },
            lead,
            // A drop joins over a distance like its own size. With more it would be a wedge.
            reach: motion::soft_min(plan.reach, short * share),
            presence: 1.0,
            content: plan.content,
        }
    }

    fn look(&self) -> Look {
        blend(&self.from, &self.to, self.change.at)
    }

    /// The piece as the shader takes it, in device pixels.
    pub(crate) fn shape(&self, body: &Body, scale: f32) -> Shape {
        let look = self.look();
        let place = &body.place;
        let origin = self.place.map_or([0.0; 2], |rest| {
            [rest.centre[0] - rest.half[0], rest.centre[1] - rest.half[1]]
        });
        let touch = self
            .touch
            .map_or(place.centre, |at| [origin[0] + at[0], origin[1] + at[1]]);
        let [r, g, b] = look.tone;
        let density = (look.density + HOVER_DENSITY * self.hover.at).min(1.0);
        let [ir, ig, ib] = look.ink;
        Shape {
            rect: [
                place.centre[0] * scale,
                place.centre[1] * scale,
                place.half[0] * scale,
                place.half[1] * scale,
            ],
            radii: place.radii.map(|v| v * scale),
            tone: [r, g, b, density],
            ink: [ir, ig, ib, look.lift],
            fx: [
                body.reach * scale,
                body.presence,
                GLOW * self.glow.at,
                look.clear,
            ],
            touch: [
                touch[0] * scale,
                touch[1] * scale,
                look.limit(),
                look.chroma,
            ],
            more: [
                look.side(),
                1.0 + HOVER_RIM * self.hover.at,
                look.soft.max(look.words() * scatter(2.0 * place.short())),
                look.pool,
            ],
        }
    }
}

/// How far the middle of glass this thick, in points, shows the picture blurred. Small liquid glass
/// is clear. A piece as large as a menu carries lines of text over lines of text, and contrast alone
/// does not keep the two apart, so it scatters. The bend at its rim stays sharp. Glass that only
/// carries a symbol stays clear at any size.
fn scatter(thick: f32) -> f32 {
    let t = ((thick - 80.0) / 56.0).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn count_to_f32(count: usize) -> f32 {
    u16::try_from(count).map_or(f32::from(u16::MAX), f32::from)
}

/// The axis a piece leaves its parent along: over the side it is farthest beyond.
fn way(rest: &Place, parent: &Place) -> Axis {
    let beyond =
        |axis: Axis| (axis.of(rest.centre) - axis.of(parent.centre)).abs() - axis.of(parent.half);
    if beyond(Axis::X) >= beyond(Axis::Y) {
        Axis::X
    } else {
        Axis::Y
    }
}

/// `clamp` that does not mind an empty range: it gives the middle.
fn axis_clamp(v: f32, low: f32, high: f32) -> f32 {
    if low > high {
        f32::midpoint(low, high)
    } else {
        v.clamp(low, high)
    }
}

/// A drop that leaves its parent. It starts as the outline of the parent, and the side that looks
/// away from it goes with the progress. The near side is ahead of it and lets go first, so there are
/// two shapes with a neck between them long before the piece stands. While it is on its way it is
/// rounder than at its place, and narrower: it falls first and then spreads. It never covers more than the two of them do, and what is written on
/// it stands where it will be: the edge uncovers it.
fn opening(rest: &Place, parent: &Place, progress: f32) -> Body {
    let motion::Opening {
        near,
        wide,
        round,
        glass,
        content,
        reach,
    } = motion::opening(progress);
    let way = way(rest, parent);
    let (mut centre, mut half) = ([0.0; 2], [0.0; 2]);
    for axis in [Axis::X, Axis::Y] {
        let after = axis.of(rest.centre) >= axis.of(parent.centre);
        let (low, high) = match (axis == way, after) {
            (false, _) => (wide, wide),
            (true, true) => (near, progress),
            (true, false) => (progress, near),
        };
        let low = lerp(parent.low(axis), rest.low(axis), low);
        let high = lerp(parent.high(axis), rest.high(axis), high);
        axis.set(&mut centre, f32::midpoint(low, high));
        axis.set(&mut half, (high - low) * 0.5);
    }
    let short = motion::soft_min(half[0], half[1]);
    let mut radii = rest.radii;
    for (radius, theirs) in radii.iter_mut().zip(parent.radii) {
        *radius = lerp(lerp(theirs, *radius, progress.min(1.0)), short, round);
    }
    Body {
        place: Place {
            centre,
            half,
            radii,
        },
        lead: sub(rest.centre, centre),
        reach,
        presence: glass,
        content,
    }
}

/// A piece without a parent, or one that must not travel: it appears where it stands. What grows is
/// its strength: lens, tone, light and shadow together. Glass that faded in as a picture does would
/// show a grey box over what is behind it.
fn forming(rest: Place, progress: f32, still: bool) -> Body {
    let progress = progress.clamp(0.0, 1.0);
    let size = if still {
        1.0
    } else {
        lerp(FORMING, 1.0, progress)
    };
    Body {
        place: Place {
            half: rest.half.map(|v| v * size),
            ..rest
        },
        lead: [0.0; 2],
        reach: 0.0,
        presence: progress,
        content: progress,
    }
}

/// The way from one look to another.
///
/// When the ink stays on its side, dark or light, everything glides. When it changes sides, ink
/// and tone would meet on the way, and for some frames nothing could be read. Then the ink is
/// black or white, whichever reads better on the tone of the moment, and changes from one to the
/// other in one step, where both read equally well. Near that point the glass closes, as far as
/// the ink needs, and opens again after it.
pub(crate) fn blend(from: &Look, to: &Look, t: f32) -> Look {
    let t = t.clamp(0.0, 1.0);
    if t >= 1.0 {
        return *to;
    }
    let mut look = Look {
        tone: colour::mix(from.tone, to.tone, t),
        ink: colour::mix(from.ink, to.ink, t),
        density: lerp(from.density, to.density, t),
        lift: lerp(from.lift, to.lift, t),
        chroma: lerp(from.chroma, to.chroma, t),
        clear: lerp(from.clear, to.clear, t),
        soft: lerp(from.soft, to.soft, t),
        pool: lerp(from.pool, to.pool, t),
        floor: lerp(from.floor, to.floor, t),
    };
    if from.side().to_bits() != to.side().to_bits() {
        let pole = colour::pole(look.tone);
        let before = (colour::luminance(pole) > colour::EVEN)
            == (colour::luminance(from.ink) > colour::EVEN);
        look.ink = if before {
            colour::mix(from.ink, pole, (t / 0.25).min(1.0))
        } else {
            colour::mix(pole, to.ink, ((t - 0.75) / 0.25).max(0.0))
        };
    }
    look.thicken();
    look.strengthen();
    look
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::env::Env;
    use crate::material::SYMBOL_CONTRAST;
    use crate::render::screens;
    use crate::shape;

    const FRAME: f32 = 1.0 / 60.0;

    /// Numbers that look random and are the same in every run.
    struct Dice(u32);

    impl Dice {
        fn next(&mut self) -> f32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 17;
            self.0 ^= self.0 << 5;
            f32::from(u16::try_from(self.0 >> 16).unwrap()) / 65535.0
        }

        fn colour(&mut self) -> Color {
            colour::decode([self.next(), self.next(), self.next()])
        }
    }

    fn glass() -> Glass {
        Glass::regular(Color::WHITE, Color::BLACK)
    }

    fn spec(behind: Option<&str>, shown: bool) -> Spec {
        Spec {
            glass: glass(),
            behind: behind.map(Into::into),
            shown,
            radii: [32.0; 4],
            turn: (0, 1),
            travel: Travel::Slides,
            quick: false,
            arrives: false,
            disabled: false,
        }
    }

    fn piece(x: f32, half: [f32; 2], spec: Spec) -> Piece {
        let env = Air::from(&Env::default());
        let mut piece = Piece::new(1, "piece".into(), spec.clone(), &env);
        piece.update(spec, &env);
        piece.settle(Some(Area {
            centre: [x, 48.0],
            half,
        }));
        piece
    }

    /// What `child` does to `parent`, as a group works it out.
    fn pull(parent: &Piece, child: &Piece) -> Pull {
        let place = parent.place.unwrap();
        Pull {
            strain: child.strain(&place),
            kept: child.keeps(&place).unwrap_or(0.0),
        }
    }

    fn outline(body: &Body) -> shape::Body {
        shape::Body {
            centre: body.place.centre,
            half: body.place.half,
            radii: body.place.radii,
            reach: body.reach,
        }
    }

    /// The numbers a jump would show in.
    fn numbers(body: Option<Body>, tucked: [f32; 2]) -> [f32; 5] {
        body.map_or([tucked[0], tucked[1], 0.0, 0.0, 0.0], |b| {
            [
                b.place.centre[0],
                b.place.half[0],
                b.reach,
                b.content * 100.0,
                b.place.radii[0],
            ]
        })
    }

    #[test]
    fn ink_can_be_read_at_every_moment_of_a_colour_change() {
        let mut dice = Dice(7);
        let neutral = (glass(), Glass::regular(Color::BLACK, Color::WHITE));
        let mut icon = false;
        let random = std::iter::repeat_with(|| {
            let mut one = || {
                icon = !icon && dice.next() > 0.3;
                let make = if icon { Glass::icon } else { Glass::regular };
                make(dice.colour(), dice.colour())
            };
            (one(), one())
        });
        for (from, to) in std::iter::once(neutral).chain(random.take(200)) {
            for step in 0..=160_u16 {
                let look = blend(&from.look, &to.look, f32::from(step) / 160.0);
                let contrast = look.worst(look.ink);
                assert!(contrast >= look.floor - 1e-3, "{contrast} at {step}");
                assert!(look.floor >= SYMBOL_CONTRAST);
            }
        }
    }

    #[test]
    fn interrupting_and_reversing_never_jumps() {
        let env = Air::from(&Env::default());
        let parent = piece(0.0, [64.0, 48.0], spec(None, true));
        for travel in [Travel::Slides, Travel::Unrolls, Travel::Opens] {
            for turn_at in 1..60 {
                let half = match travel {
                    Travel::Slides => [32.0, 48.0],
                    Travel::Unrolls => [98.0, 24.0],
                    Travel::Opens => [100.0, 40.0],
                };
                let at = |shown| Spec {
                    travel,
                    ..spec(Some("parent"), shown)
                };
                let mut child = piece(170.0, half, at(false));
                child.update(at(true), &env);
                let mut speed = [0.0_f32; 5];
                let mut last = None;
                for frame in 0..200 {
                    if frame == turn_at {
                        child.update(at(false), &env);
                    }
                    if frame == turn_at + 9 {
                        child.update(at(true), &env);
                    }
                    child.step(&env, FRAME, false, [0.0; 4]);
                    let Some(body) = child.body(
                        parent.as_parent(Pull::default()).as_ref(),
                        Pull::default(),
                        &env,
                    ) else {
                        last = None;
                        speed = [0.0; 5];
                        continue;
                    };
                    let now = numbers(Some(body), [0.0; 2]);
                    if let Some(last) = last.replace(now) {
                        let moved: [f32; 5] = std::array::from_fn(|i| now[i] - last[i]);
                        for (i, (moved, before)) in moved.iter().zip(speed).enumerate() {
                            // Points a frame may differ from the frame before, and how far it
                            // may go at all. The fastest spring here changes 5 points a frame
                            // into 5 the other way within 4 frames.
                            let (most, change) = match (travel, i) {
                                // A stiffness of 800 at 60 frames: up to a fifth of the way.
                                (Travel::Opens, 3) => (80.0, 80.0),
                                (Travel::Opens, _) => (45.0, 30.0),
                                (_, 3) => (30.0, 30.0),
                                _ => (20.0, 9.0),
                            };
                            assert!(moved.abs() < most, "{i} jumped {moved} at {frame}");
                            assert!(
                                (moved - before).abs() < change,
                                "{i} kicked from {before} to {moved} at {frame}, turned {turn_at}"
                            );
                        }
                        speed = moved;
                    }
                }
                assert!(child.rests(&env));
                let body = child
                    .body(
                        parent.as_parent(Pull::default()).as_ref(),
                        Pull::default(),
                        &env,
                    )
                    .unwrap();
                assert_eq!(Some(body.place), child.place);
                assert_eq!(body.content.to_bits(), 1.0_f32.to_bits());
            }
        }
    }

    #[test]
    fn any_order_of_events_ends_at_rest_in_place() {
        let env = Air::from(&Env::default());
        let mut dice = Dice(99);
        let mut parent = piece(0.0, [64.0, 48.0], spec(None, true));
        let mut child = piece(104.0, [32.0, 48.0], spec(Some("parent"), false));
        let mut shown = false;
        for _ in 0..1000 {
            shown = dice.next() > 0.5;
            child.update(spec(Some("parent"), shown), &env);
            let held = dice.next() > 0.5;
            // On average ten frames, and often only one or two.
            while dice.next() < 0.9 {
                let place = child.place.unwrap();
                let give = if held && shown {
                    Piece::yields_to(&parent.place.unwrap(), &place)
                } else {
                    [0.0; 4]
                };
                parent.step(&env, FRAME, false, give);
                child.step(&env, FRAME, held && shown, [0.0; 4]);
                if let Some(body) = child.body(
                    parent.as_parent(Pull::default()).as_ref(),
                    Pull::default(),
                    &env,
                ) {
                    let Place {
                        centre,
                        half,
                        radii,
                    } = body.place;
                    assert!(
                        centre
                            .iter()
                            .chain(&half)
                            .chain(&radii)
                            .all(|v| v.is_finite())
                    );
                    assert!(half[0] >= 0.5 && half[1] >= 0.5);
                    assert!((0.0..=1.0).contains(&body.content));
                }
            }
        }
        for _ in 0..400 {
            parent.step(&env, FRAME, false, [0.0; 4]);
            child.step(&env, FRAME, false, [0.0; 4]);
        }
        assert!(parent.rests(&env) && child.rests(&env));
        assert_eq!(
            parent.body(None, Pull::default(), &env).unwrap().place,
            parent.place.unwrap()
        );
        let body = child.body(
            parent.as_parent(Pull::default()).as_ref(),
            Pull::default(),
            &env,
        );
        assert_eq!(body.map(|b| b.place), child.place.filter(|_| shown));
    }

    #[test]
    fn a_row_of_equal_height_keeps_that_height_on_the_way() {
        let env = Air::from(&Env::default());
        let parent = piece(0.0, [64.0, 48.0], spec(None, true));
        let mut child = piece(104.0, [32.0, 48.0], spec(Some("parent"), false));
        for shown in [true, false] {
            child.update(spec(Some("parent"), shown), &env);
            for frame in 0..90 {
                child.step(&env, FRAME, false, [0.0; 4]);
                let pull = pull(&parent, &child);
                let bodies: Vec<shape::Body> = [
                    parent.body(None, pull, &env),
                    child.body(parent.as_parent(pull).as_ref(), Pull::default(), &env),
                ]
                .iter()
                .flatten()
                .map(outline)
                .collect();
                for x in -8..18_i8 {
                    let top = shape::union([f32::from(x) * 8.0, -0.1], &bodies).unwrap();
                    assert!(top.distance > 0.0, "swells in frame {frame} at {x}");
                }
            }
        }
    }

    #[test]
    fn a_row_that_closed_is_a_pill_that_hides_it() {
        let env = Air::from(&Env::default());
        let mut parent = piece(0.0, [64.0, 48.0], spec(None, true));
        let mut child = piece(104.0, [32.0, 48.0], spec(Some("parent"), true));
        let mut hidden = 0;
        let mut last = parent.place.unwrap().radii[0];
        for (frames, shown) in [
            (200, false),
            (30, true),
            (12, false),
            (200, true),
            (200, false),
        ] {
            child.update(spec(Some("parent"), shown), &env);
            for frame in 0..frames {
                parent.step(&env, FRAME, false, [0.0; 4]);
                child.step(&env, FRAME, false, [0.0; 4]);
                let pull = pull(&parent, &child);
                let play = parent.body(None, pull, &env).unwrap();
                let radius = play.place.radii[0];
                // The spring's own top speed is 5 points a frame here, and a jump would be 16.
                assert!((radius - last).abs() < 6.0, "{last} to {radius} in {frame}");
                last = radius;
                // At the moment it is gone, nothing of it may stick out and vanish with it.
                let side = child.body(parent.as_parent(pull).as_ref(), Pull::default(), &env);
                if let Some(side) = side.filter(|_| child.presence.at < 0.004) {
                    hidden += 1;
                    for step in 0..=90_u8 {
                        let angle = f32::from(step).to_radians();
                        let (half, r) = (side.place.half, side.place.radii[1]);
                        let point = [
                            side.place.centre[0] + half[0] - r + r * angle.cos(),
                            side.place.centre[1] - half[1] + r - r * angle.sin(),
                        ];
                        let over = shape::union(point, &[outline(&play)]).unwrap().distance;
                        assert!(over < 0.8, "sticks out by {over} at {step} degrees");
                    }
                }
            }
            if frames == 200 {
                assert_eq!(
                    last.to_bits(),
                    if shown { 32.0_f32 } else { 48.0 }.to_bits()
                );
            }
        }
        assert!(hidden > 0, "never seen near the end");
    }

    /// The bodies of every frame in which `sides` come out of `parent`, or go back.
    fn frames(mut parent: Piece, mut sides: Vec<Piece>, held: bool) -> Vec<Vec<shape::Body>> {
        let env = Air::from(&Env::default());
        for side in &mut sides {
            let mut spec = side.spec.clone();
            spec.shown = !spec.shown;
            side.update(spec, &env);
        }
        let each = |frame: u8| {
            parent.step(&env, FRAME, held && frame < 6, [0.0; 4]);
            for side in &mut sides {
                side.step(&env, FRAME, false, [0.0; 4]);
            }
            let pull = pull(&parent, &sides[0]);
            let place = parent.as_parent(pull);
            let mut bodies: Vec<shape::Body> = sides
                .iter()
                .filter_map(|p| p.body(place.as_ref(), Pull::default(), &env))
                .map(|b| outline(&b))
                .collect();
            bodies.extend(parent.body(None, pull, &env).iter().map(outline));
            bodies
        };
        (0..56).map(each).collect()
    }

    #[test]
    fn joining_pieces_do_not_tear_the_picture() {
        let Some(gpu) = rune::render::Gpu::test_headless() else {
            return;
        };
        let landing = screens::kernel(&gpu, "landing");
        // More than what any of the films covers.
        let around = [-240.0, -120.0, 480.0, 240.0];
        for shown in [true, false] {
            let play = || piece(0.0, [64.0, 48.0], spec(None, true));
            let side = |x| piece(x, [32.0, 48.0], spec(Some("parent"), !shown));
            let mut row = spec(Some("parent"), !shown);
            row.travel = Travel::Unrolls;
            let films = [
                (
                    "split",
                    frames(play(), vec![side(-104.0), side(104.0)], false),
                ),
                (
                    "held",
                    frames(play(), vec![side(-104.0), side(104.0)], true),
                ),
                (
                    "opening",
                    frames(
                        piece(0.0, [24.0; 2], spec(None, true)),
                        vec![piece(
                            156.0,
                            [124.0, 100.0],
                            Spec {
                                travel: Travel::Opens,
                                radii: [16.0; 4],
                                ..spec(Some("parent"), !shown)
                            },
                        )],
                        false,
                    ),
                ),
                (
                    "row",
                    frames(
                        piece(0.0, [24.0; 2], spec(None, true)),
                        vec![piece(134.0, [98.0, 24.0], row)],
                        false,
                    ),
                ),
            ];
            for (name, film) in films {
                // At rest nothing joins, and single pieces have a test of their own.
                let joins = |bodies: &Vec<shape::Body>| bodies.iter().any(|b| b.reach > 0.0);
                for (frame, bodies) in film.iter().enumerate().filter(|(_, b)| joins(b)) {
                    // Frosted glass shows nothing twice. What opens grows by a tenth of its size in
                    // a frame, over a blurred picture: a narrow fold is gone before it is seen.
                    let (fold, at) = screens::worst_fold(&landing, 1.0, 0.0, bodies);
                    let most = if name == "opening" { 0.6 } else { 0.0 };
                    assert!(
                        fold <= most,
                        "{name}, frame {frame}: folds by {fold} at {at:?}"
                    );
                    // Liquid glass squeezes the picture up to 17 times at its edge. Where the
                    // outline had a corner, or its normal turned at once, two neighbours would show
                    // places that are farther apart than that.
                    let (apart, at) =
                        screens::worst_stretch(&landing, (1.0, 1.0), bodies, 0.5, around);
                    // In the last frames of a neck, a few points wide, it is up to twice as much.
                    let most = if name == "opening" { 24.0 } else { 13.0 };
                    assert!(
                        apart < most,
                        "{name}, frame {frame}: torn by {apart} at {at:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn what_opens_never_leaves_the_room_of_the_two() {
        let env = Air::from(&Env::default());
        let button = piece(300.0, [24.0; 2], spec(None, true));
        let menu = |shown| Spec {
            travel: Travel::Opens,
            radii: [16.0; 4],
            ..spec(Some("button"), shown)
        };
        let mut panel = piece(200.0, [124.0, 150.0], menu(false));
        panel.settle(Some(Area {
            centre: [200.0, 48.0 + 24.0 + 8.0 + 150.0],
            half: [124.0, 150.0],
        }));
        let mut times = [0.0_f32; 2];
        for (shown, time) in [true, false].into_iter().zip(&mut times) {
            panel.update(menu(shown), &env);
            while !panel.rests(&env) {
                *time += FRAME;
                panel.step(&env, FRAME, false, [0.0; 4]);
                let pull = pull(&button, &panel);
                assert!(pull.strain <= 0.0 && pull.kept <= 0.0, "{pull:?}");
                let parent = button.as_parent(pull);
                let Some(body) = panel.body(parent.as_ref(), Pull::default(), &env) else {
                    continue;
                };
                let edge = |axis: Axis| [body.place.low(axis), body.place.high(axis)];
                let ([left, right], [top, bottom]) = (edge(Axis::X), edge(Axis::Y));
                // 1.5 % past the end, of the way each edge has to go.
                assert!(
                    top >= 24.0 - 1e-3 && bottom <= 380.0 + 0.016 * 308.0,
                    "{top} {bottom}"
                );
                assert!(left >= 76.0 - 0.016 * 200.0, "{left}");
                assert!(right <= 324.0 + 1e-3, "{right}");
            }
        }
        // Not longer than a menu may take, and closed sooner than opened.
        assert!(times[0] < 0.6 && times[1] < 0.45, "{times:?}");
    }

    /// A drop: it comes away from the button before it stands, while a neck still joins the two, and
    /// it can be recognised after 0.08 s and used after 0.15.
    #[test]
    fn what_opens_hangs_on_a_neck_and_lets_go() {
        let env = Air::from(&Env::default());
        let button = piece(300.0, [24.0; 2], spec(None, true));
        let menu = |shown| Spec {
            travel: Travel::Opens,
            radii: [16.0; 4],
            ..spec(Some("button"), shown)
        };
        let mut panel = piece(200.0, [124.0, 150.0], menu(false));
        panel.settle(Some(Area {
            centre: [200.0, 48.0 + 24.0 + 8.0 + 150.0],
            half: [124.0, 150.0],
        }));
        panel.update(menu(true), &env);
        let parent = button.as_parent(Pull::default());
        let mut necks = 0;
        for tick in 1..=200_u16 {
            panel.step(&env, 0.001, false, [0.0; 4]);
            let body = panel
                .body(parent.as_ref(), Pull::default(), &env)
                .expect("it is on its way");
            let gap = body.place.low(Axis::Y) - 24.0;
            if gap > 0.0 && body.reach > 2.0 * gap {
                necks += 1;
                assert!(body.place.half[1] < 140.0, "it stands already: {body:?}");
                assert!(
                    body.place.radii[0] > 20.0,
                    "as square as at its place: {body:?}"
                );
            }
            // Of the way of its far side.
            let share = (body.place.high(Axis::Y) - 24.0) / 356.0;
            assert!(tick < 80 || share > 0.45, "{share} after {tick} ms");
            assert!(tick < 150 || share > 0.9, "{share} after {tick} ms");
            assert!(
                tick < 150 || body.content > 0.99,
                "no words after {tick} ms"
            );
        }
        assert!(necks > 15, "a neck for {necks} ms");
    }

    #[test]
    fn a_menu_does_not_shape_the_button_it_hides_in() {
        let button = piece(0.0, [24.0, 24.0], spec(None, true));
        let mut hidden = spec(Some("button"), false);
        hidden.travel = Travel::Unrolls;
        let menu = piece(0.0, [98.0, 24.0], hidden);
        assert_eq!(menu.keeps(&button.place.unwrap()), None);
    }

    /// The most a speed changes at once while a movement runs, is turned round after `turn` seconds,
    /// and runs out: per number of [`numbers`], a second.
    fn jolts(travel: Travel, rest: [f32; 2], x: f32, start: bool, turn: f32) -> [f32; 5] {
        const TICK: f32 = 1.0 / 4000.0;
        let env = Air::from(&Env::default());
        let parent = piece(0.0, [64.0, 48.0], spec(None, true));
        let mut spec = spec(Some("play"), start);
        spec.travel = travel;
        let mut side = piece(x, rest, spec.clone());
        spec.shown = !start;
        side.update(spec.clone(), &env);
        let mut worst = [0.0_f32; 5];
        let mut at: Vec<[f32; 5]> = Vec::new();
        for tick in 0..8_000_u16 {
            if (f32::from(tick) * TICK - turn).abs() < TICK * 0.5 {
                spec.shown = start;
                side.update(spec.clone(), &env);
            }
            side.step(&env, TICK, false, [0.0; 4]);
            let parent = parent.as_parent(pull(&parent, &side)).unwrap();
            let Some(body) = side.body(Some(&parent), Pull::default(), &env) else {
                at.clear();
                continue;
            };
            let mut now = numbers(Some(body), [0.0; 2]);
            // Too far out to join anything: this number shows nowhere.
            if side.presence.at > 0.9 {
                now[2] = 0.0;
            }
            at.push(now);
            // The change has to last for two ticks: a value that lands on its target from a hair's
            // breadth away is none.
            if let Some(five) = at.last_chunk::<5>() {
                for (i, worst) in worst.iter_mut().enumerate() {
                    if i == 2 && five.iter().any(|at| at[2] <= 0.0) {
                        continue;
                    }
                    let speed = |from: usize| (five[from + 1][i] - five[from][i]) / TICK;
                    let first = (speed(2) - speed(0)).abs();
                    let second = (speed(3) - speed(1)).abs();
                    *worst = worst.max(first.min(second));
                }
            }
        }
        worst
    }

    #[test]
    fn no_speed_changes_at_once() {
        for (travel, rest, x) in [
            (Travel::Slides, [32.0, 48.0], 104.0),
            (Travel::Slides, [24.0, 24.0], 96.0),
            (Travel::Unrolls, [98.0, 24.0], 180.0),
            (Travel::Opens, [124.0, 150.0], 60.0),
        ] {
            for start in [false, true] {
                for turn in [9.0, 0.05, 0.12, 0.2, 0.3, 0.45] {
                    let worst = jolts(travel, rest, x, start, turn);
                    // Up to sixteen times the stiffness changes a speed as much faster. A phase
                    // that began at full speed would show as more than a thousand.
                    let most = match travel {
                        Travel::Opens => [100.0, 100.0, 100.0, 300.0, 100.0],
                        _ => [25.0, 25.0, 25.0, 120.0, 25.0],
                    };
                    assert!(
                        worst.iter().zip(most).all(|(worst, most)| *worst < most),
                        "{travel:?} {rest:?} {start} {turn}: {worst:.1?}"
                    );
                }
            }
        }
    }

    #[test]
    fn corners_the_view_changes_move_and_do_not_jump() {
        let env = Air::from(&Env::default());
        let mut piece = piece(0.0, [64.0, 48.0], spec(None, true));
        let shape = |piece: &Piece| piece.body(None, Pull::default(), &env).unwrap().place;
        let place = piece.place.unwrap();
        let mut area = Area {
            centre: place.centre,
            half: place.half,
        };
        // As a pill is written, and back again.
        for (radius, landed) in [(4096.0, 48.0_f32), (28.0, 28.0), (4096.0, 48.0)] {
            let mut last = shape(&piece).radii[0];
            piece.spec.radii = [radius; 4];
            piece.settle(Some(area));
            assert_eq!(shape(&piece).radii[0].to_bits(), last.to_bits());
            assert!(!piece.rests(&env));
            for frame in 0..90 {
                piece.step(&env, FRAME, false, [0.0; 4]);
                let now = shape(&piece).radii[0];
                assert!((now - last).abs() < 7.0, "{last} to {now} in {frame}");
                // It starts at once, and does not wait beyond the size of the piece first.
                assert!(frame != 1 || (now - landed).abs() < 18.0, "{now} waits");
                last = now;
            }
            assert!(piece.rests(&env));
            assert_eq!(last.to_bits(), landed.to_bits());
        }
        assert_eq!(shape(&piece).radii, [48.0; 4]);
        // With a new size a pill stays one, in every frame.
        area.half = [80.0, 60.0];
        piece.settle(Some(area));
        assert_eq!(shape(&piece).radii, [60.0; 4]);
        assert!(piece.rests(&env));
        // A new size does not cut short the way to new corners.
        piece.spec.radii = [20.0; 4];
        piece.settle(Some(area));
        for frame in 0..90_u8 {
            area.half[0] += 1.0;
            let before = shape(&piece).radii[0];
            piece.settle(Some(area));
            assert_eq!(
                shape(&piece).radii[0].to_bits(),
                before.to_bits(),
                "{frame}"
            );
            piece.step(&env, FRAME, false, [0.0; 4]);
        }
        assert_eq!(shape(&piece).radii, [20.0; 4]);
    }

    #[test]
    fn with_reduced_motion_corners_change_at_once() {
        let env = Air::from(&Env {
            reduced_motion: true,
            ..Env::default()
        });
        let mut piece = piece(0.0, [64.0, 48.0], spec(None, true));
        let place = piece.place.unwrap();
        let area = Area {
            centre: place.centre,
            half: place.half,
        };
        let radius = |piece: &Piece| {
            let body = piece.body(None, Pull::default(), &env).unwrap();
            body.place.radii[0]
        };
        piece.spec.radii = [48.0; 4];
        piece.settle(Some(area));
        piece.step(&env, FRAME, false, [0.0; 4]);
        assert_eq!(radius(&piece).to_bits(), 48.0_f32.to_bits());
        piece.step(&env, FRAME, true, [0.0; 4]);
        assert_eq!(radius(&piece).to_bits(), 20.0_f32.to_bits());
        piece.step(&env, FRAME, false, [0.0; 4]);
        assert_eq!(radius(&piece).to_bits(), 48.0_f32.to_bits());
    }

    #[test]
    fn a_pressed_piece_takes_what_its_neighbours_give() {
        let env = Air::from(&Env::default());
        let mut middle = piece(0.0, [64.0, 48.0], spec(None, true));
        let mut side = piece(104.0, [32.0, 48.0], spec(None, true));
        let give = Piece::yields_to(&side.place.unwrap(), &middle.place.unwrap());
        for _ in 0..300 {
            middle.step(&env, FRAME, true, [0.0; 4]);
            side.step(&env, FRAME, false, give);
        }
        let (middle, side) = (
            middle.body(None, Pull::default(), &env).unwrap().place,
            side.body(None, Pull::default(), &env).unwrap().place,
        );
        assert!(middle.half[0] > 70.0, "it does not grow: {middle:?}");
        let gap = side.low(Axis::X) - middle.high(Axis::X);
        assert!((gap - 8.0).abs() < 0.1, "the gap is {gap}");
        assert!(
            (side.high(Axis::X) - 136.0).abs() < 0.1,
            "the row got longer"
        );
    }

    #[test]
    fn a_short_tap_can_be_seen() {
        let env = Air::from(&Env::default());
        let mut piece = piece(0.0, [64.0, 48.0], spec(None, true));
        piece.step(&env, FRAME, true, [0.0; 4]);
        let mut widest = 0.0_f32;
        for _ in 0..60 {
            piece.step(&env, FRAME, false, [0.0; 4]);
            widest = widest.max(piece.body(None, Pull::default(), &env).unwrap().place.half[0]);
        }
        assert!(widest > 69.0, "it only reached {widest}");
        assert!(piece.rests(&env));
    }

    #[test]
    fn reduced_motion_moves_nothing() {
        let env = Air::from(&Env {
            reduced_motion: true,
            ..Env::default()
        });
        let parent = piece(0.0, [64.0, 48.0], spec(None, true));
        let mut child = piece(104.0, [32.0, 48.0], spec(Some("parent"), false));
        child.update(spec(Some("parent"), true), &env);
        let mut seen = 0;
        for _ in 0..60 {
            child.step(&env, FRAME, true, [8.0; 4]);
            if let Some(body) = child.body(
                parent.as_parent(Pull::default()).as_ref(),
                Pull::default(),
                &env,
            ) {
                assert_eq!(body.place.centre, [104.0, 48.0]);
                assert_eq!(body.place.half, [32.0, 48.0]);
                seen += 1;
            }
        }
        assert!(seen > 50);
        assert!(child.rests(&env), "a press that is held draws without end");
        child.step(&env, FRAME, false, [0.0; 4]);
        for _ in 0..60 {
            child.step(&env, FRAME, false, [0.0; 4]);
        }
        assert!(child.rests(&env));
    }

    #[test]
    fn a_layout_that_has_gone_wrong_is_an_empty_place() {
        let air = Air::from(&Env::default());
        for side in [-20.0, f32::NAN, f32::NEG_INFINITY] {
            for half in [[side, 24.0], [24.0, side], [side; 2]] {
                let mut piece = piece(0.0, [64.0, 48.0], spec(None, true));
                piece.settle(Some(Area {
                    centre: [0.0; 2],
                    half,
                }));
                for held in [true, false] {
                    piece.step(&air, FRAME, held, [0.0; 4]);
                    let body = piece.body(None, Pull::default(), &air);
                    let sides = body.map_or([0.0; 2], |body| body.place.half);
                    assert!(sides.iter().all(|side| side.is_finite()), "{sides:?}");
                }
            }
        }
    }
}
