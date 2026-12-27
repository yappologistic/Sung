//! The sound around the cover: the cover cut to one of Material's shapes, and a ring of bars that
//! stand out from its edge.
//!
//! The low notes are at the top and the high ones run down both sides, so the ring is the same in
//! a mirror and what moves most is where the eye goes first. It is open at the bottom: there
//! previous, play and next stand, and bars behind their glass would be bent into their signs. Each
//! bar follows its band on a spring. Every few seconds the shape becomes the next one, and the ring
//! goes with its edge.
//!
//! It costs something only while it is seen and a song plays. The engine measures the sound for as
//! long as it is asked, and here nothing asks otherwise.

use std::cell::Cell;
use std::rc::Rc;

use rune::{El, LineCap, Live, LiveRev, Shape, Tx, WakeKey, canvas_with_live, el};
use sung_model::{BANDS, Command, Setting, Status};
use sung_theme::{FORMS, Form, SQUARE, motion, space};
use sung_ui::cut;

use crate::App;
use crate::app::Face;

/// How far round the bars go on either side of the top, in radians: to the upper corners of
/// previous and next, at every size the cover has.
const ROUND: f32 = 2.05;
/// As wide as the line of Material's progress indicators, with round ends: a silent bar is a dot.
const WIDTH: f32 = 4.0;
/// From the edge of the cover to the bars.
const GAP: f32 = space::S;
/// How much larger the ring at its loudest is than the cover in it.
const ROOM: f32 = 1.5;
/// The most of its room that a bar takes when its spring carries it on.
const MOST: f32 = 1.1;
/// How long the cover keeps a shape, in seconds. Material asks for such shapes to be used
/// sparingly, so it is much longer than the change.
const STAYS: f64 = 12.0;
/// Between two pictures of the ring.
const STEP: f64 = 1.0 / 60.0;
/// A longer wait than this was no pause between two pictures, and nothing is made up for it.
const LONGEST: f64 = 0.1;
/// Less than this nobody sees.
const REST: f32 = 0.002;

/// Where something is on its spring and how fast it goes.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Pose {
    pub(crate) at: f32,
    pub(crate) speed: f32,
}

impl Pose {
    /// At rest here.
    pub(crate) fn resting(at: f32) -> Self {
        Self { at, speed: 0.0 }
    }

    /// At rest here.
    pub(crate) const fn still(at: f32) -> Self {
        Self { at, speed: 0.0 }
    }

    /// Goes on for `seconds`. Returns whether it still moves.
    pub(crate) fn go(&mut self, spring: rune::Spring, to: f32, seconds: f32) -> bool {
        let (at, speed) = spring.sample(self.at, self.speed, to, seconds);
        let moves = (at - to).abs() > REST || speed.abs() > 10.0 * REST;
        *self = if moves {
            Self { at, speed }
        } else {
            Self { at: to, speed: 0.0 }
        };
        moves
    }
}

/// The ring, as it is now.
#[derive(Debug)]
pub(crate) struct Ring {
    /// Whether the cover has, or is on its way to, one of the shapes.
    on: bool,
    bars: Rc<Cell<[Pose; BANDS]>>,
    /// Counted up when the bars are to be drawn again.
    drawn: LiveRev,
    /// Which shape the cover comes from and which it goes to. A ring that leaves reads it too.
    forms: Rc<Cell<[&'static Form; 2]>>,
    /// Which of [`FORMS`] it had last.
    at: usize,
    morph: Live<f32>,
    turning: Pose,
    /// When the next shape is due.
    due: Option<f64>,
    /// When it was drawn last, while it moves.
    last: Option<f64>,
}

impl Default for Ring {
    fn default() -> Self {
        Self {
            on: false,
            bars: Rc::new(Cell::new([Pose::default(); BANDS])),
            drawn: LiveRev::new(),
            forms: Rc::new(Cell::new([&SQUARE, &SQUARE])),
            at: 0,
            morph: Live::new(1.0),
            turning: Pose {
                at: 1.0,
                speed: 0.0,
            },
            due: None,
            last: None,
        }
    }
}

/// How far from the middle a bar begins at `turn`, in shares of half the cover: where the outline,
/// pushed out by `margin` everywhere, crosses that line. Measured square to the edge and not along
/// the bar, so a bar in a notch keeps as clear of both sides as one on a lobe does of its tip.
fn start(outline: impl Fn(f32) -> f32, turn: f32, margin: f32) -> f32 {
    const SIDE: i16 = 16;
    // No shape is nearer to its middle than half of this, so nothing further round can matter.
    let window = (2.0 * margin).min(0.5);
    let mut far = 0.0_f32;
    for step in -SIDE..=SIDE {
        let off = window * f32::from(step) / f32::from(SIDE);
        let reach = outline(turn + off);
        let (across, on) = (reach * off.sin(), reach * off.cos());
        if across.abs() <= margin {
            far = far.max(on + (margin * margin - across * across).sqrt());
        }
    }
    far
}

impl App {
    /// Whether the sound is shown around the cover, where there is one large enough.
    pub(crate) fn is_ringed(&self) -> bool {
        self.now.settings.visualiser
    }

    pub(crate) fn toggle_ring(&self) {
        self.send(Command::Set(Setting::Visualiser(!self.is_ringed())));
    }

    /// Whether the now playing page is open and shows the cover.
    pub(crate) fn cover_shown(&self) -> bool {
        match self.full {
            _ if self.is_staged() => false,
            None => false,
            Some(Face::Cover) => true,
            Some(_) => self.layout.get().class.panes() > 1,
        }
    }

    /// Moves the ring on. Returns whether the cover has another shape to go to.
    pub(crate) fn sound(&mut self, clock: f64, key: WakeKey, tx: &mut Tx) -> bool {
        let (on, seen) = (self.is_ringed(), self.cover_shown());
        if on != self.ring.on {
            self.ring.on = on;
            let to = if on { self.ring.shape() } else { &SQUARE };
            self.ring.turn(to);
            if !seen {
                // Nobody is there to see one become the other.
                self.ring.calm();
            }
        }
        let ringed = on && seen;
        if !(ringed || self.ring.turns()) || !tx.window_visible() {
            self.ring.last = None;
            self.ring.due = None;
            return false;
        }
        if self.rests() {
            return self.ring.calm();
        }
        let plays = ringed && self.now.player.status == Status::Playing;
        let bands = if plays {
            self.engine.bands()
        } else {
            [0.0; BANDS]
        };
        let ring = &mut self.ring;
        let mut turned = false;
        if plays {
            let due = *ring.due.get_or_insert(clock + STAYS);
            if clock >= due {
                ring.due = Some(clock + STAYS);
                ring.at = (ring.at + 1) % FORMS.len();
                ring.turn(ring.shape());
                turned = true;
            }
        } else {
            ring.due = None;
        }
        let passed = ring.last.map_or(0.0, |last| clock - last);
        #[expect(clippy::cast_possible_truncation, reason = "a tenth at most")]
        let passed = passed.clamp(0.0, LONGEST) as f32;
        let was = ring.turns();
        let mut moves = ring.turning.go(motion::DEFAULT_SPATIAL, 1.0, passed);
        // A cover that is a square again is not cut any more.
        turned |= was && !moves && !ringed;
        ring.morph.set(ring.turning.at);
        let mut bars = ring.bars.get();
        for (bar, band) in bars.iter_mut().zip(bands) {
            moves |= bar.go(motion::FAST_SPATIAL, band.clamp(0.0, 1.0), passed);
        }
        ring.bars.set(bars);
        if passed > 0.0 || turned {
            ring.drawn.bump();
        }
        if plays || moves {
            ring.last = Some(clock);
            tx.wake_after_key(key, std::time::Duration::from_secs_f64(STEP));
        } else {
            ring.last = None;
        }
        turned
    }
}

impl Ring {
    /// The shape it stays in now.
    fn shape(&self) -> &'static Form {
        FORMS.get(self.at).unwrap_or(&SQUARE)
    }

    /// Goes from the shape it has to another. One that is still on its way is taken for arrived.
    fn turn(&mut self, to: &'static Form) {
        self.forms.set([self.forms.get()[1], to]);
        self.turning = Pose::default();
        self.morph.set(0.0);
    }

    /// Whether one shape is becoming another.
    fn turns(&self) -> bool {
        self.turning.at.to_bits() != 1.0_f32.to_bits()
    }

    /// Movement is to be avoided: a shape at rest and a ring of dots. Returns whether the shape
    /// has only now come to rest.
    fn calm(&mut self) -> bool {
        self.last = None;
        self.due = None;
        let turned = self.turns();
        let resting = self.bars.get().iter().all(|bar| bar.at.to_bits() == 0);
        if !resting || turned {
            self.turning = Pose {
                at: 1.0,
                speed: 0.0,
            };
            self.morph.set(1.0);
            self.bars.set([Pose::default(); BANDS]);
            self.drawn.bump();
        }
        turned
    }
}

/// A cover that has just lost its ring, until it is a square again.
pub(crate) fn back(app: &App, picture: El) -> El {
    let ring = &app.ring;
    if ring.turns() {
        let [from, to] = ring.forms.get();
        cut(picture, from, to, &ring.morph)
    } else {
        picture
    }
}

/// How large the cover is inside a ring that is `size` wide.
pub(crate) fn inner(size: f32) -> f32 {
    (size / ROOM).floor()
}

/// `picture`, which is [`inner`] wide, with the ring around it.
pub(crate) fn around(app: &App, picture: El, size: f32) -> El {
    let ring = &app.ring;
    let side = inner(size);
    let [from, to] = ring.forms.get();
    let ink = app.theme().accent;
    let (bars, forms, morph) = (
        Rc::clone(&ring.bars),
        Rc::clone(&ring.forms),
        ring.morph.clone(),
    );
    let bars = canvas_with_live(&ring.drawn, move |[width, _], _, shape| {
        spokes(
            shape,
            &bars.get(),
            forms.get(),
            morph.get(),
            [width, side],
            ink,
        )
    });
    el().size(size, size)
        .child(bars.absolute(0.0, 0.0).size(size, size).a11y_hidden())
        .child(
            cut(picture, from, to, &ring.morph)
                .absolute(((size - side) * 0.5).round(), ((size - side) * 0.5).round()),
        )
}

/// The bars, in a square `width` wide around a cover `side` wide.
fn spokes(
    mut shape: Shape,
    bars: &[Pose; BANDS],
    [from, to]: [&Form; 2],
    morph: f32,
    [width, side]: [f32; 2],
    ink: rune::Color,
) -> Shape {
    let (middle, half) = (width * 0.5, side * 0.5);
    let room = (middle - half - GAP - WIDTH).max(0.0);
    let outline = |turn: f32| {
        let near = from.at(turn);
        near + (to.at(turn) - near) * morph
    };
    let margin = (GAP + WIDTH * 0.5) / half;
    for (i, bar) in bars.iter().enumerate() {
        #[expect(clippy::cast_precision_loss, reason = "36 of them")]
        let turn = (i as f32 + 0.5) / BANDS as f32 * ROUND;
        let begins = half * start(outline, turn, margin);
        // A line of no length is not drawn, and its round ends are the dot.
        let ends = begins + (bar.at.clamp(0.0, MOST) * room).max(0.5);
        let (sin, cos) = turn.sin_cos();
        for side in [-1.0, 1.0] {
            let at = |far: f32| [middle + side * far * sin, middle - far * cos];
            shape = shape.line(at(begins), at(ends), WIDTH, LineCap::Round, ink);
        }
    }
    shape
}
