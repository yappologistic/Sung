//! What the stage remembers about one piece, and where the piece is drawn at this moment.

use std::cell::Cell;
use std::rc::Rc;

use rune::{Color, Live};

use crate::colour;
use crate::env::Air;
use crate::material::{Glass, Look, SYMBOL_CONTRAST};
use crate::motion::{self, Value};
use crate::render::Shape;

/// Growth of a pressed piece per side, as a share of half its size: 1.12 in all.
const GROWTH: f32 = 0.12;
/// Growth never passes this many points per side, so that a wide bar does not lurch.
const GROWTH_CAP: f32 = 8.0;
/// How much farther the side of a held piece goes that the finger moved toward, as a share of the
/// growth, and how much less it grows across. In Apple's film a button of 1.17 times its size is
/// 1.24 by 1.10 while a finger drags on it (<https://developer.apple.com/videos/play/wwdc2025/219/>,
/// 3:51).
const STRETCH: f32 = 0.4;
/// A neighbour gives up at most this share of its size.
const YIELD_CAP: f32 = 0.4;
/// Pieces farther apart than this, in points, do not push each other.
const NEIGHBOUR: f32 = 24.0;
/// Size of a piece without a parent when it begins to form.
const FORMING: f32 = 0.92;
/// A piece that is lower than its parent by the first share of the height or less takes that height
/// on the way, so that the two are one bar. From the second share on it keeps its own, and between
/// the two it takes the more of it the nearer it is.
const ALIKE: [f32; 2] = [0.15, 0.4];
/// Over this range of progress a piece on its way home is absorbed, and stops pulling at the
/// corners of its parent. The end of the way is slow: waiting for it would look like a second
/// movement.
const ABSORBED: [f32; 2] = [0.05, 0.25];
/// Longest reach of a travelling piece, as a share of half its present size.
const REACH: f32 = 1.6;
/// The same for a piece that unrolls. With less, the ends of rows of different lengths would stand
/// out of the drop that they still are as corners. With more, they would part all at once.
const ROW_REACH: f32 = 1.8;
/// How much of the lead of its near side a piece takes that slides whole. All of it would make it so
/// narrow inside its parent, which it is as high as, that the lens shows a place twice.
const LEAD: f32 = 0.7;
/// Where a piece that unrolled goes past its end as far as its spring: about as far as that ever
/// is.
const PAST: f32 = 1.03;
/// Opacity of what stands on a disabled piece. Material 3's disabled content.
const DISABLED: f32 = 0.38;
/// Extra density under the pointer, and extra light on the rim.
const HOVER_DENSITY: f32 = 0.04;
const HOVER_RIM: f32 = 0.35;
/// Strength of the glow under a press.
const GLOW: f32 = 0.16;

/// A piece that comes out of another takes on its own colours over this share of the way, while the
/// other one still hides it or nearly so: a rim of its own colour around the parent would be a seam.
const OWN: f32 = 0.3;

/// A dark piece that comes out of light glass, or the other way round, has its words only with more
/// than this share of its own look. Below that its tone is on the way to the other one, over a grey
/// that nothing can be read on but in solid glass.
const WORDS: f32 = 0.7;

/// Glass that turns with the page does so when the luminance behind it is this many times past the
/// one at which black and white are read equally well. Between the two a picture that moves would
/// have it flicker.
const MARGIN: f32 = 1.5;
/// Seconds between two turns. There and back is one flash, and WCAG 2.2 allows three in a second
/// (<https://www.w3.org/TR/WCAG22/#three-flashes-or-below-threshold>).
const HOLD: f32 = 0.5;
/// How much is there of one that comes back and waits to be told what it comes back to, and how long
/// it waits for that at most, in seconds. An answer takes two or three frames.
const PEEK: f32 = 0.004;
const WAIT: f32 = 0.1;

/// Rune draws text on whole pixels in height, and quarters of one in width, unless its scale
/// changes: then it draws the outlines where they are. So the scale changes while the content
/// moves, by 1/50 of a point in the largest piece.
const STIR: f32 = 1.0001;

/// Opacity of content that is not seen yet and answers already. Rune gives no press to anything at
/// 0.001 or less, and this is a third of one level out of 255.
const UNSEEN: f32 = 0.0013;

/// The last turn in a staggered row: that of the last piece that can be glass
/// ([`MAX_PIECES`](crate::MAX_PIECES)). A list of hundreds would keep the window drawing for
/// minutes.
const LAST_TURN: u8 = 15;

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

/// A colour of something on the glass that is not its ink, such as an accent.
#[derive(Debug)]
struct Tint {
    wanted: Color,
    /// The least contrast to the glass, whatever that is on its way through.
    floor: f32,
    /// The colour of the thing it lies on, where that is not the glass itself. That has the
    /// contrast then, and this is seen on it.
    on: Option<Color>,
    live: Live<Color>,
}

impl Tint {
    fn over(&self, look: &Look) -> Color {
        let Some(under) = self.on else {
            return look.readable(self.wanted, self.floor);
        };
        let under = colour::encode(look.readable(under, self.floor));
        if colour::contrast(under, colour::encode(self.wanted)) >= SYMBOL_CONTRAST {
            self.wanted
        } else {
            colour::decode(colour::pole(under))
        }
    }
}

/// So many colours of a piece follow it. Those that no view asked for the longest go first.
const TINTS: usize = 16;

/// Beyond any window, in points. Numbers up to here can be squared and scaled without a thought.
const FAR: f32 = 1e5;

/// A length as an app or a layout gives it, made into one that can be drawn: less than nothing and
/// no number at all are 0, and nothing is larger than any window.
pub(crate) fn length(points: f32) -> f32 {
    if points > 0.0 { points.min(FAR) } else { 0.0 }
}

/// The same for a point. One that is nowhere is none.
pub(crate) fn point(at: [f32; 2]) -> Option<[f32; 2]> {
    at.iter()
        .all(|v| v.is_finite())
        .then(|| at.map(|v| v.clamp(-FAR, FAR)))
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
    /// The glass it becomes where that suits the page better.
    pub other: Option<Glass>,
    /// Corner radii as the view writes them. The layout would hand them on as well, but there Rune
    /// moves them on a spring of its own, and a spring that follows a spring is late.
    pub radii: [f32; 4],
    /// Whether left and right of those change places where Rune lays the piece out from right to
    /// left, as they do for everything else.
    pub turns: bool,
    /// The corners it takes under a press, written like `radii`. One that has them keeps its size
    /// and its neighbours keep theirs: it stands too near to them to grow.
    pub pressed: Option<[f32; 4]>,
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
    /// Whether it was laid out from right to left, as far as its corners tell.
    turned: bool,
    /// Where the pointer is, in points from the piece's corner.
    pub touch: Option<[f32; 2]>,
    pub pressed: bool,
    pub hovered: bool,
    /// How bright it is behind the piece, as far as that was asked and is known.
    pub behind: Option<f32>,
    /// Whether it wears the glass for a bright page. `None` until something is known.
    bright: Option<bool>,
    /// Seconds before it may turn again.
    hold: f32,
    presence: Value,
    delay: f32,
    /// Seconds for which one that adapts still waits for the page before it comes. The page may be
    /// another one than when it went.
    blind: f32,
    /// 1 on its way home and while it is there: the parent opens to it.
    homing: Value,
    /// The corners the view asks for. A view that changes them changes the shape, on a spring.
    round: [Value; 4],
    /// What `round` was made from.
    asked: [f32; 4],
    grow: Value,
    /// Where the finger was when it took hold, in points like `touch`.
    grip: Option<[f32; 2]>,
    /// Which way it has gone since, -1 to 1 on each axis: the glass leans after it.
    lean: [Value; 2],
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
    /// The look the glass was drawn with last, and what follows it.
    drawn: Cell<Look>,
    tints: Vec<Tint>,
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
    /// How much of its glass is there. One that is not glass, or away, still says where from.
    pub presence: f32,
    pub look: Look,
}

/// A piece at one moment, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Body {
    pub place: Place,
    /// Where the content is, from the centre of the glass. A piece that unrolls holds its content
    /// at the left end, or at the top, where a row is read from: centred, it would stick out.
    pub lead: [f32; 2],
    pub reach: f32,
    /// Points over which its colour goes over into that of the piece it hangs on.
    pub run: f32,
    pub presence: f32,
    pub content: f32,
    /// The look of the parent, and how much of its own look the piece has instead.
    pub beside: Option<(Look, f32)>,
}

fn sub(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

/// Corners in a mirror that stands on its edge.
fn mirrored([top_left, top_right, bottom_right, bottom_left]: [f32; 4]) -> [f32; 4] {
    [top_right, top_left, bottom_left, bottom_right]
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
            turned: false,
            touch: None,
            pressed: false,
            hovered: false,
            behind: None,
            bright: None,
            hold: 0.0,
            presence: Value::resting(presence),
            delay: 0.0,
            blind: WAIT,
            homing: Value::resting(1.0 - presence),
            round: [Value::resting(0.0); 4],
            asked: spec.radii,
            grow: Value::resting(0.0),
            grip: None,
            lean: [Value::resting(0.0); 2],
            tapped: false,
            corner: Value::resting(0.0),
            glow: Value::resting(0.0),
            hover: Value::resting(0.0),
            dim: Value::resting(dim),
            give: [Value::resting(0.0); 4],
            from: look,
            to: look,
            change: Value::resting(1.0),
            drawn: Cell::new(look),
            tints: Vec::new(),
            outlined: air.contrast,
            fresh: true,
            spec,
        }
    }

    /// Takes over what the view says now. Nothing jumps: only targets change.
    pub(crate) fn update(&mut self, spec: Spec, air: &Air) {
        if self.fresh {
            let comes = spec.arrives && spec.shown;
            let tints = std::mem::take(&mut self.tints);
            *self = Self::at_rest(self.id, self.key.clone(), self.lives.clone(), spec, air);
            self.tints = tints;
            self.colour(self.drawn.get());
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
                count.saturating_sub(index.saturating_add(1))
            };
            // A piece in flight turns round at once.
            self.delay = if self.presence.rests() {
                motion::STAGGER
                    * f32::from(u8::try_from(turn).map_or(LAST_TURN, |v| v.min(LAST_TURN)))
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
        }
        self.dim.to = if spec.disabled { DISABLED } else { 1.0 };
        let before = *self.glass();
        self.spec = spec;
        if self.spec.other.is_none() {
            (self.behind, self.bright) = (None, None);
        }
        if *self.glass() != before {
            self.recast();
        }
    }

    /// The one of its glasses that it wears.
    fn glass(&self) -> &Glass {
        let own = &self.spec.glass;
        let (Some(other), Some(bright)) = (&self.spec.other, self.bright) else {
            return own;
        };
        let ink = |glass: &Glass| colour::luminance(colour::encode(glass.ink()));
        // Light glass is the one with the darker ink.
        if (ink(other) < ink(own)) == bright {
            other
        } else {
            own
        }
    }

    /// Whether the page asks for the glass for a bright one. Near the middle it keeps what it has.
    fn asked_for(&self) -> Option<bool> {
        let light = self.behind?;
        Some(match self.bright {
            None => light > colour::EVEN,
            Some(true) => light > colour::EVEN / MARGIN,
            Some(false) => light > colour::EVEN * MARGIN,
        })
    }

    /// Takes over how bright it is behind it.
    pub(crate) fn told(&mut self, light: f32) {
        self.behind = Some(light);
        // What nobody has seen need not turn before their eyes.
        if std::mem::take(&mut self.blind) > 0.0 && self.presence.at <= PEEK {
            self.bright = None;
            self.bright = self.asked_for();
            self.hold = 0.0;
            self.recast();
            self.change.snap();
        }
    }

    /// Follows the page.
    fn turn(&mut self, dt: f32) {
        self.hold = (self.hold - dt).max(0.0);
        let wish = self.asked_for();
        if self.hold > 0.0 || wish == self.bright {
            return;
        }
        let before = *self.glass();
        self.bright = wish;
        if *self.glass() != before {
            self.recast();
            self.hold = HOLD;
        }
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

    /// Learns the direction it is laid out in from the corners `laid` that Rune has made of those it
    /// was given. They may be on their way, and where both directions are as near it has the one it
    /// had.
    pub(crate) fn face(&mut self, laid: [f32; 4]) {
        if !self.spec.turns {
            self.turned = false;
            return;
        }
        let far = |radii: [f32; 4]| -> f32 {
            let apart = radii.iter().zip(laid).map(|(own, laid)| (own - laid).abs());
            apart.sum()
        };
        let (kept, turned) = (far(self.spec.radii), far(mirrored(self.spec.radii)));
        if (kept - turned).abs() > 0.01 {
            self.turned = turned < kept;
        }
    }

    /// Takes over where the layout puts it. Corners the view asks for anew move there. The others
    /// belong to the size and follow it at once, or a pill would lose its ends when the window is
    /// resized.
    pub(crate) fn settle(&mut self, area: Option<Area>) {
        let known = self.place.is_some();
        self.place = area.and_then(|Area { centre, half }| {
            let (centre, half) = (point(centre)?, half.map(length));
            let short = half[0].min(half[1]);
            // A pill is written as a radius beyond any size, and no spring should start out there.
            let radii = if self.turned {
                mirrored(self.spec.radii)
            } else {
                self.spec.radii
            };
            let radii = radii.map(|radius| length(radius).min(short));
            Some(Place {
                centre,
                half,
                radii,
            })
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

    /// Whether any of its glass can be seen in the next frame.
    pub(crate) fn is_there(&self) -> bool {
        self.spec.shown || self.presence.at > 0.0
    }

    /// Whether the layout gave it any room. Without some there is nothing to be glass, as in a bar
    /// that has no places yet, and a press or a neighbour would still make a line of it.
    pub(crate) fn has_room(&self) -> bool {
        self.place.is_some_and(|place| place.short() > 0.0)
    }

    /// How far it has grown under a press, 0 to 1.
    #[cfg(test)]
    pub(crate) fn grown(&self) -> f32 {
        self.grow.at
    }

    /// Whether a pointer can do something with it.
    pub(crate) fn answers(&self) -> bool {
        self.wanted() && !self.spec.disabled
    }

    pub(crate) fn rests(&self, air: &Air) -> bool {
        self.presence.rests()
            && self.homing.rests()
            && self.round.iter().all(Value::rests)
            && self.grow.rests()
            && self.lean.iter().all(Value::rests)
            && self.corner.rests()
            && self.glow.rests()
            && self.hover.rests()
            && self.dim.rests()
            && self.change.rests()
            && self.give.iter().all(Value::rests)
            // A press that is held stands still at its full size.
            && (!self.tapped || self.grow.at >= motion::TAP)
            && self.asked_for() == self.bright
            && self.to == air.look(self.glass())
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
        let quick = self.spec.quick || self.spec.travel == Travel::Opens;
        if quick && out && travels {
            return motion::QUICK;
        }
        if quick && !travels {
            return motion::CLOSE;
        }
        // Many that go home one after the other, and a whole menu, have less time each.
        if quick && self.spec.travel != Travel::Slides {
            return motion::EMERGE;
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
        if !self.spec.shown {
            if self.presence.at <= 0.0 {
                // Home hides it, and there is nothing behind that.
                self.presence.snap();
                self.blind = WAIT;
            }
        } else if self.blind > 0.0 && self.spec.other.is_some() && self.presence.at > PEEK {
            if self.presence.rests() {
                self.blind = 0.0;
            } else {
                self.blind -= dt;
                (self.presence.at, self.presence.speed) = (PEEK, 0.0);
            }
        }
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
        self.follow(held && grown, dt);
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
        self.glow.to = pressed * air.glow;
        let light = if pressed > 0.0 {
            motion::EFFECT
        } else {
            motion::DIM
        };
        self.glow.step(light, dt, 0.002);
        // The next press may be one of a key, and has its light in the middle.
        if !self.hovered && !held && self.glow.rests() {
            self.touch = None;
        }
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
        self.turn(dt);
        self.to = air.look(self.glass());
        self.change.step(motion::EFFECT, dt, 0.002);
    }

    /// Leans after the finger that holds it, and back when it lets go.
    fn follow(&mut self, held: bool, dt: f32) {
        self.grip = self.grip.or(self.touch).filter(|_| held);
        let way = match (self.grip, self.touch) {
            (Some(from), Some(to)) => sub(to, from),
            _ => [0.0; 2],
        };
        // The first points count most, and no way is so long that it comes away from its place.
        let near = self.place.map_or(1.0, |place| place.short().max(1.0));
        let far = way[0].hypot(way[1]).hypot(near);
        for (value, way) in self.lean.iter_mut().zip(way) {
            value.to = way / far;
            value.step(motion::GROW, dt, 0.001);
        }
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
            // The rows of a menu are where they will be, so a hand that knows the way need not
            // wait.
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
        let look = body.map_or_else(|| self.look(), |body| self.worn(body));
        self.lives.ink.set(colour::decode(look.ink));
        if self.drawn.replace(look) != look {
            self.colour(look);
        }
    }

    /// `color` as it can be seen in every frame on the glass, or on a thing on the glass that has
    /// the colour `on`, with this contrast at least. `None` if the glass has the look already that
    /// it is `meant` for.
    pub(crate) fn tint(
        &mut self,
        meant: &Look,
        color: Color,
        on: Option<Color>,
        floor: f32,
    ) -> Option<Live<Color>> {
        let look = self.drawn.get();
        if look == *meant {
            self.tints.clear();
            return None;
        }
        let same =
            |t: &Tint| t.wanted == color && t.on == on && t.floor.to_bits() == floor.to_bits();
        let tint = if let Some(at) = self.tints.iter().position(same) {
            self.tints.remove(at)
        } else {
            let live = Live::new(color);
            let tint = Tint {
                wanted: color,
                floor,
                on,
                live,
            };
            tint.live.set(tint.over(&look));
            tint
        };
        if self.tints.len() >= TINTS {
            self.tints.remove(0);
        }
        let live = tint.live.clone();
        self.tints.push(tint);
        Some(live)
    }

    /// Moves what follows the glass to where it can be seen on `look`.
    fn colour(&self, look: Look) {
        for tint in &self.tints {
            tint.live.set(tint.over(&look));
        }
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

    /// Whether it is close to its parent: 1 when it hides there and 0 when it is out. On its way home
    /// it is so earlier, but not before its words are gone.
    fn close(&self) -> f32 {
        let progress = self.presence.at;
        // It becomes what it is while it comes away, not before.
        let size = motion::range(progress, 0.2, 0.8);
        let home = self.homing.at.clamp(0.0, 1.0) * (1.0 - motion::range(progress, 0.25, 0.6));
        1.0 - size * (1.0 - home)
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
        let [alike, apart] = ALIKE;
        let lower = 1.0 - half / across.of(parent.half).max(1.0);
        ((lower - alike) / (apart - alike)).clamp(0.0, 1.0)
    }

    /// The place with what a press adds: size, tighter corners, and the lean toward the finger. The
    /// side it leans away from stays where it is. One with corners of its own for that has nothing
    /// but those.
    fn pressed_place(&self, rest: &Place, mut place: Place) -> Place {
        if let Some(pressed) = self.spec.pressed {
            let short = place.short();
            let pressed = if self.turned {
                mirrored(pressed)
            } else {
                pressed
            };
            for (radius, to) in place.radii.iter_mut().zip(pressed) {
                let to = length(to).min(short);
                *radius = lerp(radius.min(short), to, self.corner.at).clamp(0.0, short);
            }
            return place;
        }
        let [x, y] = self.lean.map(|value| value.at);
        let longer = (x * x - y * y) * STRETCH;
        let growth = Self::growth(rest);
        place.half = [
            (place.half[0] + growth[0] * (self.grow.at + longer)).max(0.5),
            (place.half[1] + growth[1] * (self.grow.at - longer)).max(0.5),
        ];
        place.centre = [
            place.centre[0] + growth[0] * STRETCH * x,
            place.centre[1] + growth[1] * STRETCH * y,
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
            presence: self.presence.at.clamp(0.0, 1.0),
            look: self.look(),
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
            Some(parent) if self.spec.travel == Travel::Opens => opening(&rest, parent, progress),
            Some(parent) => self.travelling(&rest, parent, progress),
            None => forming(rest, progress, air.reduced_motion || self.appears()),
        };
        // It begins with the colours of the drop that it is a part of. Its own run into them.
        let own = motion::range(progress, 0.0, OWN);
        body.beside = parent
            .map(|parent| (parent.look, 1.0 - (1.0 - own) * parent.presence))
            .filter(|(_, own)| *own < 1.0);
        if let Some((look, own)) = body.beside.as_ref()
            && look.side().to_bits() != self.look().side().to_bits()
        {
            body.content *= motion::range(*own, WORDS, 1.0);
        }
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
        let Parent {
            rest: parent, now, ..
        } = parent;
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
            *radius = lerp(radius.min(short), theirs, close * alike);
        }
        let side = if way.of(seed) >= way.of(parent.centre) {
            1.0
        } else {
            -1.0
        };
        let mut tucked = seed;
        let depth = way.of(now.half) - way.of(hidden);
        way.set(&mut tucked, way.of(now.centre) + side * depth);
        let room = (across.of(now.half) - across.of(hidden)).max(0.0);
        let home = across.of(now.centre);
        across.set(
            &mut tucked,
            axis_clamp(across.of(seed), home - room, home + room),
        );
        let mut lead = [0.0; 2];
        let mut centre = [
            lerp(tucked[0], seed[0], progress),
            lerp(tucked[1], seed[1], progress),
        ];
        // The near side lets go first, as that of a menu does.
        let left = 1.0 - progress.clamp(0.0, 1.0);
        let ahead =
            (motion::near(left) - progress.clamp(0.0, 1.0)) * (way.of(seed) - way.of(tucked)).abs();
        let mut ahead = motion::soft_min(ahead, way.of(half));
        if self.unrolls() {
            // It swells out of its parent before it pulls away. Ahead from the start, it would come
            // out as a thorn.
            ahead *= motion::range(progress, 0.2, 0.6);
        } else if !self.spec.quick {
            ahead *= LEAD * motion::range(progress, 0.1, 0.5);
        }
        let there = way.of(centre) + side * ahead * 0.5;
        way.set(&mut centre, there);
        let thin = way.of(half) - ahead * 0.5;
        way.set(&mut half, thin);
        if self.unrolls() {
            // Thinner all round: a ball, and not a slab.
            let thin = across.of(half) - ahead * 0.5;
            across.set(&mut half, thin);
        } else {
            // While the two are one bar it has a round end, for which it needs as much depth as it
            // is high. That lies inside the parent.
            let round = motion::capsule(progress) * alike;
            let room = across.of(half).min(way.of(now.half)) - way.of(half);
            let deep = room.max(0.0) * round;
            let deeper = way.of(half) + deep;
            way.set(&mut half, deeper);
            let inner = way.of(centre) - side * deep;
            way.set(&mut centre, inner);
            // What stands on it stays where it is, as seen from the far side.
            way.set(&mut lead, side * (deep - ahead * 0.5));
            let ends = half[0].min(half[1]);
            radii = radii.map(|radius| ends * lerp((radius / short.max(0.5)).min(1.0), 1.0, round));
        }
        if self.unrolls() {
            let low = lerp(long.of(centre) - long.of(half), rest.low(long), plan.unroll);
            let high = lerp(
                long.of(centre) + long.of(half),
                rest.high(long),
                plan.unroll,
            );
            // Past the end the whole piece moves on, at its full length. It has stood for a moment,
            // and so it starts softly.
            let past = if way == long {
                (long.of(centre) - long.of(seed)) * motion::range(progress, 1.0, PAST)
            } else {
                0.0
            };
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
            run: motion::run(progress),
            presence: 1.0,
            content: plan.content,
            beside: None,
        }
    }

    fn look(&self) -> Look {
        blend(&self.from, &self.to, self.change.at)
    }

    /// The look it is drawn with: its own, or on its way out of another one that one's.
    fn worn(&self, body: &Body) -> Look {
        match &body.beside {
            Some((parent, own)) if parent.side().to_bits() == self.look().side().to_bits() => {
                blend(parent, &self.look(), *own)
            }
            Some((parent, own)) => drained(parent, &self.look(), *own),
            None => self.look(),
        }
    }

    /// The piece as the shader takes it, in device pixels.
    pub(crate) fn shape(&self, body: &Body, scale: f32) -> Shape {
        let look = self.worn(body);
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
                0.0,
            ],
            // Under words the page is a little softer than they are, or a line of its own would
            // lie in one plane with them. Under a symbol it is as clear as it can be.
            page: [1.0 - look.words(), body.run * scale, 0.0, 0.0],
        }
    }
}

/// How far the middle of glass this thick, in points, shows the picture blurred and nothing of the
/// sharp one. A piece as large as a menu carries lines of text over lines of text, and contrast
/// alone does not keep the two apart, so it scatters. Glass that only
/// carries a symbol does not, at any size.
fn scatter(thick: f32) -> f32 {
    let t = ((thick - 80.0) / 56.0).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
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
/// away from it goes with the progress. The near side is ahead of it and lets go first, so there
/// are two shapes with a neck between them long before the piece stands. While it is on its way it
/// is rounder than at its place, and narrower: it falls first and then spreads. It never covers
/// more than the two of them do, and what is written on it stands where it will be: the edge
/// uncovers it.
fn opening(rest: &Place, parent: &Parent, progress: f32) -> Body {
    let motion::Opening {
        near,
        wide,
        round,
        glass,
        content,
        reach,
    } = motion::opening(progress, parent.presence);
    let parent = &parent.now;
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
        run: motion::run(progress),
        presence: glass,
        content,
        beside: None,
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
        run: 0.0,
        presence: progress,
        content: progress,
        beside: None,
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

/// The way between a light look and a dark one for glass that carries no words. Without them it need
/// not close where [`blend`] does, and the picture is seen through it all the time.
fn drained(from: &Look, to: &Look, t: f32) -> Look {
    Look {
        tone: colour::mix(from.tone, to.tone, t),
        ink: if t < 0.5 { from.ink } else { to.ink },
        density: lerp(from.density, to.density, t),
        // The backdrop is moved away from the ink, which changes sides in the middle: there it is
        // left alone.
        lift: lerp(from.lift, to.lift, t) * (2.0 * t - 1.0).powi(2),
        chroma: lerp(from.chroma, to.chroma, t),
        clear: lerp(from.clear, to.clear, t),
        soft: lerp(from.soft, to.soft, t),
        floor: lerp(from.floor, to.floor, t),
    }
}

#[cfg(test)]
mod tests;
