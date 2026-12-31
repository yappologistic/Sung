//! The wave that a line is while something goes on, as in Compose
//! (<https://github.com/androidx/androidx/blob/androidx-main/compose/material3/material3/src/commonMain/kotlin/androidx/compose/material3/WavyProgressIndicator.kt>).
//!
//! The line is drawn anew in every frame of its motion, as the way of a round pen. So a wave of any
//! height is as thick as a straight line, and a lower one is no squeezed picture of a high one. The
//! view does not run for it. Each end is round and stays where the line ends, wherever the wave is.

use std::cell::Cell;
use std::f32::consts::TAU;
use std::rc::{Rc, Weak};

use rune::{Color, El, LineCap, Live, LiveRev, Shape};

use crate::motion::{Spring, Value, range};

/// Height and length of the waves of a bar (`LinearProgressIndicatorTokens.kt`,
/// `ActiveWaveAmplitude`, `ActiveWaveWavelength` and `IndeterminateActiveWaveWavelength`), and of a
/// ring (`CircularProgressIndicatorTokens.kt`).
pub(crate) const BAR: [f32; 2] = [3.0, 40.0];
pub(crate) const UNKNOWN: f32 = 20.0;
pub(crate) const RING: [f32; 2] = [1.6, 15.0];
/// Waves in a second: `waveSpeed` of `WavyProgressIndicator.kt`.
pub(crate) const PACE: f32 = 1.0;
/// The same for a slider, which may run for as long as a song and more. Android's media controls
/// have 8 points of a wave of 20 (`qs_media_seekbar_progress_phase` and `_wavelength`,
/// <https://github.com/aosp-mirror/platform_frameworks_base/blob/master/packages/SystemUI/res/values/dimens.xml>).
const STROLL: f32 = 0.4;
/// The wave rises and lies down on this. It is within a hundredth of its end after half a second,
/// the time that Compose gives it (`IncreasingAmplitudeAnimationSpec`), and can turn round on the
/// way.
const SWELL: Spring = Spring {
    damping: 1.0,
    stiffness: 200.0,
};

/// A line of more waves than this lies straight. At 40 points each that is longer than any window,
/// and it bounds what is drawn.
const MOST: f32 = 200.0;
/// The most pieces of any line.
const PIECES: u16 = 8192;
/// Rune draws each piece of a line by itself, with an edge that is half covered over one pixel. Where
/// two lie on each other the edge is covered twice, and the line would be thicker by this, in pixels
/// on each side.
const TWICE: f32 = 0.17;

/// A wave at one moment: how high it is, how long, and how far it has run, in waves.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Crest {
    pub height: f32,
    pub long: f32,
    pub phase: f32,
}

/// Where a line runs.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Way {
    /// Straight on from a point, in the direction of a unit vector.
    Straight([f32; 2], [f32; 2]),
    /// Round a middle at a distance, from the top on with the clock.
    Round([f32; 2], f32),
}

impl Way {
    /// The point `along` it and `off` beside it.
    fn at(self, along: f32, off: f32) -> [f32; 2] {
        match self {
            // To the same side in both directions, so one from right to left is the mirror of the
            // other.
            Self::Straight([x, y], [dx, dy]) => [
                x + dx * along + dy.abs() * off,
                y + dy * along + dx.abs() * off,
            ],
            Self::Round([x, y], radius) => {
                let (sin, cos) = (along / radius).sin_cos();
                [x + (radius + off) * sin, y - (radius + off) * cos]
            }
        }
    }
}

/// How long the pieces of a line are that is `half` pixels thick on each side, in pixels.
///
/// The edge of a piece is covered again by the round ends of its neighbours. At this length that is
/// as much in the middle of a piece as at its ends, where two of them meet: 3/4 for what one alone
/// covers by half. So the line has no beads.
fn piece(half: f32) -> f32 {
    2.0 * (0.414 * half + 0.043).sqrt()
}

/// Adds a line with round ends to `shape`. It reaches from the first to the last point of `span`
/// along the way, ends included, and `pen` is its thickness. A point has `scale` pixels.
pub(crate) fn line(
    shape: Shape,
    way: Way,
    span: [f32; 2],
    pen: f32,
    scale: f32,
    (crest, color): (Crest, Color),
) -> Shape {
    let Some((points, pen)) = course(way, span, pen, scale, crest) else {
        return shape;
    };
    shape.stroke_with(points, false, pen, LineCap::Round, color)
}

/// The way of the pen for [`line()`], and how thick that has to be. `None` where there is nothing.
///
/// The wave is anchored to the beginning of the way, so a line that gets longer shows more of it. One
/// that is shorter than half a wave is lower: it would only be a dot that hops.
fn course(
    way: Way,
    span: [f32; 2],
    pen: f32,
    scale: f32,
    crest: Crest,
) -> Option<(Vec<[f32; 2]>, f32)> {
    let long = span[1] - span[0];
    let pen = pen.min(long);
    // Also where one of them is no number.
    if !(pen > 0.0 && long.is_finite()) {
        return None;
    }
    let ends = |half: f32| {
        let from = span[0] + half;
        [from, (span[1] - half).max(from)]
    };
    let [from, to] = ends(pen * 0.5);
    let height = crest.height * range(to - from, 0.0, crest.long * 0.5);
    let straight = !(height > 0.0 && (to - from) / crest.long <= MOST);
    if let (Way::Straight(..), true) = (way, straight) {
        return Some((vec![way.at(from, 0.0), way.at(to, 0.0)], pen));
    }
    let scale = Some(scale).filter(|v| *v > 0.0 && v.is_finite());
    let scale = scale.unwrap_or(1.0);
    let step = (piece(pen * 0.5 * scale) / scale).max((to - from) / f32::from(PIECES));
    let pen = (pen - 2.0 * TWICE / scale).max(pen * 0.5);
    let [from, to] = ends(pen * 0.5);
    // The corners go along with the wave, so nobody sees them pass, and are as many on each.
    let (ran, step) = if straight {
        (0.0, step)
    } else {
        let count = (crest.long / step).ceil();
        (crest.phase * crest.long, crest.long / count)
    };
    let point = |along: f32| {
        let off = if straight {
            0.0
        } else {
            height * ((along + ran) / crest.long * TAU).sin()
        };
        way.at(along, off)
    };
    let mut points = vec![point(from)];
    let first = from + step - (from + ran).rem_euclid(step);
    let corners = (0..=u16::MAX).map(|at| first + f32::from(at) * step);
    points.extend(corners.take_while(|along| *along < to).map(point));
    points.push(point(to));
    Some((points, pen))
}

/// What a wave was drawn from last.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Shown {
    pub crest: Crest,
    /// Where lines begin and end, and how thick they are. A slider has its line from the layout.
    pub lines: [[f32; 3]; 2],
    pub color: Color,
}

/// What an element needs to draw a wave.
#[derive(Clone, Debug)]
pub(crate) struct Drawn {
    pub shown: Rc<Cell<Shown>>,
    rev: LiveRev,
}

impl Drawn {
    /// `el` with what `build` makes of its size, the pixels in a point and the wave, now and whenever
    /// that changes. The view does not run for it.
    pub(crate) fn on(
        &self,
        el: El,
        build: impl Fn(Shape, [f32; 2], f32, Shown) -> Shape + 'static,
    ) -> El {
        let shown = Rc::clone(&self.shown);
        el.shape_with_live(&self.rev, move |size, scale, shape| {
            build(shape, size, scale, shown.get())
        })
    }
}

/// A wave that rises, runs and lies down.
#[derive(Debug)]
pub(crate) struct Swell {
    /// 0 straight, 1 as high as it gets.
    height: Value,
    phase: f32,
    color: Color,
    /// The colour on its way, while the glass below changes.
    tint: Option<Live<Color>>,
    drawn: Drawn,
}

impl Swell {
    pub(crate) fn new() -> Self {
        let shown = Shown {
            crest: Crest::default(),
            lines: [[0.0; 3]; 2],
            color: Color::TRANSPARENT,
        };
        Self {
            height: Value::resting(0.0),
            phase: 0.0,
            color: Color::TRANSPARENT,
            tint: None,
            drawn: Drawn {
                shown: Rc::new(Cell::new(shown)),
                rev: LiveRev::new(),
            },
        }
    }

    pub(crate) fn drawn(&self) -> Drawn {
        self.drawn.clone()
    }

    pub(crate) fn wear(&mut self, color: Color, tint: Option<Live<Color>>) {
        (self.color, self.tint) = (color, tint);
    }

    /// Whether it is to be there.
    pub(crate) fn aim(&mut self, there: bool) {
        self.height.to = if there { 1.0 } else { 0.0 };
    }

    pub(crate) fn snap(&mut self) {
        self.height.snap();
    }

    /// Whether it lies straight and stays so.
    pub(crate) fn rests(&self) -> bool {
        self.height.rests() && self.height.at <= 0.0
    }

    /// Runs on, by `pace` waves in a second.
    pub(crate) fn step(&mut self, dt: f32, pace: f32) {
        if !self.rests() {
            self.height.step(SWELL, dt, 0.001);
            self.phase = (self.phase + dt * pace).fract();
        }
    }

    /// Has it drawn if anything of it changed. `high` and `long` are those of a whole wave.
    pub(crate) fn publish(&self, [high, long]: [f32; 2], lines: [[f32; 3]; 2]) {
        let shown = Shown {
            crest: Crest {
                height: high * self.height.at,
                long,
                phase: self.phase,
            },
            lines,
            color: self.tint.as_ref().map_or(self.color, Live::get),
        };
        if self.drawn.shown.replace(shown) != shown {
            self.drawn.rev.bump();
        }
    }
}

/// The wave of one slider, across frames.
#[derive(Debug)]
pub(crate) struct Wave {
    key: Rc<str>,
    alive: Weak<()>,
    /// Whether any of it is on screen. Nobody asks for frames for one that is not.
    seen: bool,
    held: bool,
    runs: bool,
    swell: Swell,
}

/// What the view says about the wave of a slider.
#[derive(Debug)]
pub(crate) struct Run {
    /// Whether what it stands for runs.
    pub on: bool,
    /// Whether nothing may travel.
    pub calm: bool,
    pub color: Color,
    pub tint: Option<Live<Color>>,
}

impl Wave {
    pub(crate) fn new(key: &str) -> Self {
        Self {
            key: key.into(),
            alive: Weak::new(),
            seen: false,
            held: false,
            runs: false,
            swell: Swell::new(),
        }
    }

    pub(crate) fn is(&self, key: &str) -> bool {
        &*self.key == key
    }

    pub(crate) fn alive(&self) -> bool {
        self.alive.strong_count() > 0
    }

    /// Takes over what the view says. Returns what an element draws, and what it has to hold for as
    /// long as it is there.
    pub(crate) fn aim(&mut self, run: Run) -> (Drawn, Rc<()>) {
        let known = self.alive.upgrade();
        if known.is_none() {
            (self.seen, self.held) = (false, false);
        }
        self.swell.wear(run.color, run.tint);
        self.runs = run.on && !run.calm;
        self.swell.aim(self.runs && !self.held);
        if known.is_none() || run.calm {
            self.swell.snap();
        }
        self.swell.publish(BAR, [[0.0; 3]; 2]);
        let alive = known.unwrap_or_default();
        self.alive = Rc::downgrade(&alive);
        (self.swell.drawn(), alive)
    }

    pub(crate) fn see(&mut self, seen: bool) {
        self.seen = seen;
    }

    /// The handle is held, or let go. The wave lies down for as long, so that nothing moves beside
    /// the hand but what it moves.
    pub(crate) fn hold(&mut self, held: bool) {
        self.held = held;
        self.swell.aim(self.runs && !held);
    }

    /// Returns whether it will look different in the next frame.
    pub(crate) fn step(&mut self, dt: f32) -> bool {
        let moves = self.seen && !self.swell.rests();
        if moves {
            self.swell.step(dt, STROLL);
        } else {
            // What moves out of sight has arrived when somebody looks.
            self.swell.snap();
        }
        self.swell.publish(BAR, [[0.0; 3]; 2]);
        moves
    }
}

#[cfg(test)]
mod tests;
