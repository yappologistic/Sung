//! The motion of a progress indicator.
//!
//! Of work whose length nobody knows two lines run along the bar, or an arc grows and shrinks on its
//! way round. Of work whose length is known a line reaches as far as it has come. One goes over into
//! the other: both are the same lines, at places on the way from the one to the other, so nothing
//! jumps when a download learns how large it is.
//!
//! The times and curves are those of Compose
//! (<https://github.com/androidx/androidx/blob/androidx-main/compose/material3/material3/src/commonMain/kotlin/androidx/compose/material3/ProgressIndicator.kt>).

use std::f32::consts::TAU;
use std::rc::{Rc, Weak};

use rune::{Color, Easing, Live};

use crate::env::Env;
use crate::motion::{Spring, Value};
use crate::wave::{self, Drawn, Swell};

/// `ProgressAnimationSpec`: no bounce, `StiffnessVeryLow`.
const PACE: Spring = Spring {
    damping: 1.0,
    stiffness: 50.0,
};
/// From unknown to known work and back. Material has no such change. The cycle waits for it.
const TURN: Spring = Spring {
    damping: 1.0,
    stiffness: 200.0,
};
/// `LinearAnimationDuration`, and the time in which each end of the two lines starts and how long
/// it is on its way: head and tail of the first, head and tail of the second. In seconds.
const LINE_CYCLE: f32 = 1.75;
const LINES: [[[f32; 2]; 2]; 2] = [[[0.0, 1.0], [0.25, 1.0]], [[0.65, 0.85], [0.9, 0.85]]];
/// `LinearIndeterminateProgressEasing`, which is `EasingEmphasizedAccelerateCubicBezier`.
const LINE_EASING: Easing = Easing::cubic(0.3, 0.0, 0.8, 0.15);
/// `CircularAnimationProgressDuration`. In this time the arc goes round three times
/// (`CircularGlobalRotationDegreesTarget`), and a quarter further four times over, each of them in
/// the first 0.3 of 1.5 seconds.
const RING_CYCLE: f32 = 6.0;
const ROUNDS: f32 = 3.0;
const QUARTER: [f32; 2] = [1.5, 0.3];
/// `EasingEmphasizedDecelerateCubicBezier`.
const QUARTER_EASING: Easing = Easing::cubic(0.05, 0.7, 0.1, 1.0);
/// `CircularIndeterminateMinProgress` and `CircularIndeterminateMaxProgress`: the arc grows in the
/// first half of the time and shrinks in the second, both on `EasingStandardCubicBezier`.
const ARC: [f32; 2] = [0.1, 0.87];
const ARC_EASING: Easing = Easing::cubic(0.2, 0.0, 0.0, 1.0);

/// Where nothing may travel the whole indicator gets fainter and stronger, down to this and once in
/// so many seconds. Material has nothing for this case. It is slow enough to be no blinking, and a
/// ring that stands still would say that the work does.
const FAINT: f32 = 0.4;
const BREATH: f32 = 2.0 * LINE_CYCLE;

/// The wave of known work is there between these (`WavyProgressIndicatorDefaults`,
/// `indicatorAmplitude`): what has only begun and what is nearly done is a straight line.
const WAVY: [f32; 2] = [0.1, 0.95];

/// The places of a bar: before, between and behind its two lines, and the lines.
pub(crate) const PARTS: usize = 5;

/// How large an indicator is, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Form {
    /// Length of a bar, or of the way round a ring along the middle of its stroke.
    pub length: f32,
    /// Thickness of its stroke.
    pub thick: f32,
    /// What is left free between a line and the track.
    pub gap: f32,
    pub ring: bool,
    /// Height and length of the wave that its lines are, if they are one.
    pub wave: Option<[f32; 2]>,
}

impl Form {
    /// How far a wave goes beside the middle of the stroke.
    pub(crate) fn high(&self) -> f32 {
        self.wave.map_or(0.0, |[high, _]| high)
    }
}

/// Values that Rune reads.
#[derive(Clone, Debug)]
pub(crate) struct ProgressLives {
    /// The rectangles of a bar that runs to the right, and of one that runs to the left.
    pub bars: [[Live<[f32; 4]>; PARTS]; 2],
    /// Start and end of the arc, and of its track, as shares of the way round.
    pub arc: Live<[f32; 2]>,
    pub track: Live<[f32; 2]>,
    /// How far the ring is turned, in radians.
    pub turn: Live<f32>,
    /// Opacity of the lines, and of what only known work has: the dot at the end of a bar and the
    /// track of a ring.
    pub strength: Live<f32>,
    pub known: Live<f32>,
    /// The lines, where they are a wave.
    pub wave: Drawn,
}

/// One indicator, across frames.
#[derive(Debug)]
pub(crate) struct Progress {
    key: Rc<str>,
    alive: Weak<()>,
    form: Form,
    /// Whether any of it is on screen. Nobody asks for frames for one that is not.
    seen: bool,
    calm: bool,
    /// Seconds since the beginning of the cycle.
    time: f32,
    /// How far the work has come, and how much of that is shown: 0 while nobody knows.
    value: Value,
    known: Value,
    swell: Swell,
    lives: ProgressLives,
}

impl Progress {
    pub(crate) fn new(key: &str) -> Self {
        let swell = Swell::new();
        let bar = || std::array::from_fn(|_| Live::new([0.0; 4]));
        Self {
            key: key.into(),
            alive: Weak::new(),
            form: Form {
                length: 0.0,
                thick: 0.0,
                gap: 0.0,
                ring: false,
                wave: None,
            },
            seen: false,
            calm: false,
            time: 0.0,
            value: Value::resting(0.0),
            known: Value::resting(0.0),
            lives: ProgressLives {
                bars: [bar(), bar()],
                arc: Live::new([0.0; 2]),
                track: Live::new([0.0; 2]),
                turn: Live::new(0.0),
                strength: Live::new(1.0),
                known: Live::new(0.0),
                wave: swell.drawn(),
            },
            swell,
        }
    }

    pub(crate) fn is(&self, key: &str) -> bool {
        &*self.key == key
    }

    pub(crate) fn alive(&self) -> bool {
        self.alive.strong_count() > 0
    }

    /// The colour of a wave, and the same on its way while the glass below changes.
    pub(crate) fn wear(&mut self, color: Color, tint: Option<Live<Color>>) {
        self.swell.wear(color, tint);
    }

    /// Takes over what the view says. `value` is between 0 and 1, or nothing where nobody knows.
    pub(crate) fn aim(
        &mut self,
        form: Form,
        value: Option<f32>,
        env: &Env,
    ) -> (ProgressLives, Rc<()>) {
        let first = !self.alive();
        let alive = self.alive.upgrade().unwrap_or_default();
        self.alive = Rc::downgrade(&alive);
        self.form = form;
        self.calm = env.reduced_motion;
        if let Some(value) = value {
            self.value.to = value;
        }
        // While nothing of it is shown it can as well be there.
        if first || self.calm || self.known.at <= 0.0 {
            self.value.snap();
        }
        self.known.to = if value.is_some() { 1.0 } else { 0.0 };
        let [least, most] = WAVY;
        let wavy = value.is_none_or(|value| value > least && value < most);
        self.swell.aim(form.wave.is_some() && wavy && !self.calm);
        if first || self.calm {
            self.known.snap();
            self.swell.snap();
        }
        if first {
            (self.seen, self.time) = (false, 0.0);
        }
        self.publish();
        (self.lives.clone(), alive)
    }

    pub(crate) fn see(&mut self, seen: bool) {
        self.seen = seen;
    }

    /// Returns whether it will look different in the next frame.
    pub(crate) fn step(&mut self, dt: f32) -> bool {
        let rests = self.known.rests() && self.value.rests() && self.swell.rests();
        if rests && self.known.at >= 1.0 {
            // The glass below it may still change.
            self.publish();
            return false;
        }
        if !self.seen {
            // What moves out of sight has arrived when somebody looks.
            self.known.snap();
            self.value.snap();
            self.swell.snap();
            self.publish();
            return false;
        }
        self.swell.step(dt, wave::PACE);
        self.known.step(TURN, dt, 0.001);
        self.value.step(PACE, dt, 0.001);
        if self.known.at >= 1.0 {
            // The next time that nobody knows begins at the beginning.
            self.time = 0.0;
        } else if self.known.at <= 0.0 {
            let cycle = match (self.calm, self.form.ring) {
                (true, _) => BREATH,
                (false, true) => RING_CYCLE,
                (false, false) => LINE_CYCLE,
            };
            self.time = (self.time + dt) % cycle;
        }
        self.publish();
        true
    }

    fn publish(&self) {
        let (known, value) = (self.known.at, self.value.at);
        let mix = |from: f32, to: f32| from + (to - from) * known;
        let calm = self.calm && known <= 0.0;
        let breath = 0.5 - 0.5 * (self.time / BREATH * TAU).cos();
        let strength = if calm {
            1.0 - (1.0 - FAINT) * breath
        } else {
            1.0
        };
        self.lives.known.set(known);
        if self.form.ring {
            let [turn, sweep] = if calm { [0.0, 1.0] } else { ring(self.time) };
            // On to the top, and never back.
            let turn = mix(turn, turn.ceil());
            let sweep = mix(sweep, value);
            let around = self.form.length.max(1.0);
            // Round ends would make a dot of nothing. It gains strength while the gap opens.
            let there = (sweep * around / self.form.thick.max(0.1)).min(1.0);
            let gap = (self.form.gap + self.form.thick) / around * there;
            self.lives.turn.set(turn.fract() * TAU);
            self.lives.arc.set([0.0, sweep]);
            self.lives.track.set([sweep + gap, 1.0 - gap]);
            self.lives.strength.set(strength * there);
            if let Some(wave) = self.form.wave {
                let end = self.form.thick * 0.5;
                let arc = [-end, sweep * around + end, self.form.thick];
                self.swell.publish(wave, [arc, [0.0; 3]]);
            }
            return;
        }
        let lines = if calm {
            [[1.0, 0.0], [0.0, 0.0]]
        } else {
            lines(self.time)
        };
        let mut lines = lines.map(|[head, tail]| [mix(head, value), mix(tail, 0.0)]);
        if known >= 1.0 {
            // Both have come to one place, and one is enough.
            lines[1] = [0.0; 2];
        }
        let parts = parts(lines, &self.form);
        let [forward, backward] = &self.lives.bars;
        for ((part, forward), backward) in parts.into_iter().zip(forward).zip(backward) {
            let [x, y, w, h] = part;
            forward.set(part);
            backward.set([self.form.length - x - w, y, w, h]);
        }
        self.lives.strength.set(strength);
        if let Some([high, long]) = self.form.wave {
            let [.., ahead, after] = parts;
            let lines = [ahead, after].map(|[x, _, w, h]| [x, x + w, h]);
            // Unknown work has shorter waves. On the way from one to the other they lie down and get
            // up again: a wave that is drawn out would run through the whole bar.
            let long = if known < 0.5 {
                long * wave::UNKNOWN / wave::BAR[1]
            } else {
                long
            };
            let high = high * (1.0 - 2.0 * known).abs();
            self.swell.publish([high, long], lines);
        }
    }
}

/// How far an end is on its way that starts at `delay` and takes `long`.
fn way(time: f32, [delay, long]: [f32; 2], easing: Easing) -> f32 {
    easing.eval(((time - delay) / long).clamp(0.0, 1.0))
}

/// Head and tail of both lines, as shares of the bar.
fn lines(time: f32) -> [[f32; 2]; 2] {
    LINES.map(|ends| ends.map(|end| way(time, end, LINE_EASING)))
}

/// How often the arc has gone round, and how much of the ring it is.
fn ring(time: f32) -> [f32; 2] {
    let [every, long] = QUARTER;
    let quarters = (time / every).floor();
    let quarter = quarters + way(time - quarters * every, [0.0, long], QUARTER_EASING);
    let half = RING_CYCLE * 0.5;
    let [least, most] = ARC;
    let share = if time < half {
        way(time, [0.0, half], ARC_EASING)
    } else {
        1.0 - way(time, [half, half], ARC_EASING)
    };
    let turn = time / RING_CYCLE * ROUNDS + quarter * 0.25;
    [turn, least + (most - least) * share]
}

/// The rectangles of a bar with these lines, the first of which is ahead: the track before, between
/// and behind them, and the lines.
///
/// A line is written as the way of a round pen, as in Compose. So the gap between two of them is
/// larger by the thickness of the pen, and it opens as the line gets longer.
fn parts([ahead, after]: [[f32; 2]; 2], form: &Form) -> [[f32; 4]; PARTS] {
    let length = form.length.max(form.thick);
    let gap = (form.gap + form.thick) / length.max(1.0);
    let gap = |[head, tail]: [f32; 2]| gap.min((head - tail).max(0.0));
    let from = |line: [f32; 2]| line[1] - gap(line);
    let to = |line: [f32; 2]| line[0] + gap(line);
    let middle = form.thick * 0.5 + form.high();
    let pen = |[from, to]: [f32; 2]| {
        let (half, long) = (form.thick * 0.5, (to - from) * length);
        if long <= 0.0 || form.thick <= 0.0 {
            return [0.0; 4];
        }
        let [from, to] = [from, to].map(|at| (at * length).clamp(half, length - half));
        // One that begins grows as a dot. It would be there at once with its two round ends.
        let part = (long / form.thick).min(1.0);
        let wide = (to - from + form.thick) * part;
        let high = form.thick * part;
        [(from + to - wide) * 0.5, middle - high * 0.5, wide, high]
    };
    [
        [0.0, from(ahead).min(from(after))],
        [to(after), from(ahead)],
        [to(ahead).max(to(after)), 1.0],
        [ahead[1], ahead[0]],
        [after[1], after[0]],
    ]
    .map(pen)
}

#[cfg(test)]
mod tests;
