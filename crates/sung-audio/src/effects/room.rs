//! The places music can play in.
//!
//! A hall is a feedback delay network: eight delays whose ends are mixed back into their
//! beginnings by a matrix that loses nothing, each with the loss and the damping that its length
//! asks for, so that all of them fade equally fast (J.-M. Jot, A. Chaigne, *Digital Delay Networks
//! for Designing Artificial Reverberators*, AES 1991). Four all-passes before it make many echoes of
//! each sound (M. Schroeder, *Natural Sounding Artificial Reverberation*, JAES 1962). The wall and
//! the radio are filters, with a small room behind the one and a strained amplifier in the other.

use super::Room as Kind;
use super::biquad::{Coefs, Filter, Pair};
use crate::RATE;

const LINES: usize = 8;
/// The delays of a hall in frames, 30 to 78 ms. No two have a common factor, so their echoes fall
/// between each other.
const LENGTHS: [u16; LINES] = [1_433, 1_697, 1_999, 2_297, 2_663, 2_999, 3_389, 3_739];
/// Those of the all-passes, left and right.
const SMEARS: [[u16; 4]; 2] = [[142, 379, 107, 277], [151, 389, 113, 283]];
const SMEAR: f32 = 0.6;
/// The longest wait before the first echo: 40 ms.
const WAIT: usize = RATE as usize / 25;
/// Keeps numbers out of the range in which processors are slow, and far below what is heard.
const HUM: f32 = 1e-18;
/// The depth is followed in steps of so many frames, and by this much of what is left in each: two
/// thirds of the way in 20 ms.
const STEP: u32 = 32;
const FOLLOWS: f64 = 0.033;

/// How a network sounds.
#[derive(Clone, Copy, Debug)]
struct Space {
    /// Share of [`LENGTHS`].
    size: f32,
    /// Seconds until an echo is down by 60 dB.
    fades: f32,
    /// The share of the high tones that each round loses.
    dull: f32,
    /// Frames before the first echo.
    wait: usize,
}

const HALL: Space = Space {
    size: 0.85,
    fades: 2.0,
    dull: 0.35,
    wait: 960,
};
const WIDE: Space = Space {
    size: 1.0,
    fades: 3.6,
    dull: 0.45,
    wait: 1_680,
};
/// The room behind the wall.
const PARTY: Space = Space {
    size: 0.4,
    fades: 0.7,
    dull: 0.7,
    wait: 240,
};

/// A delay. As long as was asked for at most, whatever is asked for later.
#[derive(Debug)]
struct Delay {
    held: Box<[f32]>,
    length: usize,
    at: usize,
}

impl Delay {
    fn new(most: usize) -> Self {
        let length = most.max(1);
        Self {
            held: vec![0.0; length].into(),
            length,
            at: 0,
        }
    }

    fn set(&mut self, length: usize) {
        self.length = length.clamp(1, self.held.len());
        self.held.fill(0.0);
        self.at = 0;
    }

    /// What went in `length` frames ago.
    #[inline]
    fn end(&self) -> f32 {
        self.held.get(self.at).copied().unwrap_or(0.0)
    }

    #[inline]
    fn put(&mut self, x: f32) {
        if let Some(place) = self.held.get_mut(self.at) {
            *place = x;
        }
        self.at += 1;
        if self.at >= self.length {
            self.at = 0;
        }
    }

    /// A Schroeder all-pass: every pitch as loud as before, and many times.
    #[inline]
    fn smear(&mut self, x: f32) -> f32 {
        let end = self.end();
        let into = x + end * SMEAR;
        self.put(into);
        end - into * SMEAR
    }
}

#[derive(Debug)]
struct Line {
    delay: Delay,
    /// The factor for each round.
    keeps: f32,
    dull: f32,
    /// What the damping holds.
    held: f32,
}

/// The network.
#[derive(Debug)]
struct Network {
    waits: [Delay; 2],
    smears: [[Delay; 4]; 2],
    lines: [Line; LINES],
}

impl Network {
    fn new() -> Self {
        Self {
            waits: [WAIT; 2].map(Delay::new),
            smears: SMEARS.map(|side| side.map(|length| Delay::new(length.into()))),
            lines: LENGTHS.map(|length| Line {
                delay: Delay::new(length.into()),
                keeps: 0.0,
                dull: 0.0,
                held: 0.0,
            }),
        }
    }

    /// Becomes another place, in which nothing was heard yet.
    fn set(&mut self, space: Space) {
        for wait in &mut self.waits {
            wait.set(space.wait);
        }
        for (smear, length) in self
            .smears
            .iter_mut()
            .flatten()
            .zip(SMEARS.iter().flatten())
        {
            smear.set((*length).into());
        }
        for (line, length) in self.lines.iter_mut().zip(LENGTHS) {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a share of at most 3739"
            )]
            let frames = (f32::from(length) * space.size).round() as u16;
            line.delay.set(frames.into());
            #[expect(clippy::cast_precision_loss, reason = "48000")]
            let time = f32::from(frames) / RATE as f32;
            line.keeps = 10_f32.powf(-3.0 * time / space.fades);
            line.dull = space.dull;
            line.held = 0.0;
        }
    }

    /// The echoes of a frame, without the frame itself.
    #[inline]
    fn next(&mut self, x: [f32; 2]) -> [f32; 2] {
        let mut into = [0.0; 2];
        let ways = self.waits.iter_mut().zip(&mut self.smears).zip(x);
        for (into, ((wait, smears), x)) in into.iter_mut().zip(ways) {
            let waited = wait.end();
            wait.put(x + HUM);
            *into = smears.iter_mut().fold(waited, |x, smear| smear.smear(x));
        }
        let mut ends = [0.0; LINES];
        for (end, line) in ends.iter_mut().zip(&mut self.lines) {
            let x = line.delay.end();
            line.held += (x - line.held) * (1.0 - line.dull);
            *end = line.held * line.keeps;
        }
        // Householder's reflection: every line hears every other, and nothing is lost.
        let all = ends.iter().sum::<f32>() * (2.0 / 8.0);
        let mut heard = [0.0; 2];
        let lines = self.lines.as_chunks_mut::<2>().0.iter_mut();
        for (at, (lines, ends)) in lines.zip(ends.as_chunks::<2>().0).enumerate() {
            // The signs keep the echoes of the two sides apart.
            let sign = if at % 2 == 0 { 1.0 } else { -1.0 };
            let sides = lines.iter_mut().zip(ends).zip(into).zip(&mut heard);
            for (((line, end), into), heard) in sides {
                *heard += end * sign;
                line.delay.put(into * sign + end - all);
            }
        }
        heard.map(|side| side * 0.5)
    }
}

/// One of the places at work.
#[derive(Debug)]
pub(super) struct Room {
    kind: Kind,
    /// How much of it there is, and how much is asked for.
    depth: f64,
    wanted: f64,
    /// Frames until the next step to that.
    step: u32,
    network: Network,
    /// The wall, or the ends of what a radio plays: two in a row each.
    low: [Filter; 2],
    high: [Filter; 2],
    body: Filter,
}

impl Room {
    pub(super) fn new() -> Self {
        let filter = Filter::new(Coefs::below(1_000.0));
        Self {
            kind: Kind::None,
            depth: 0.0,
            wanted: 0.0,
            step: 0,
            network: Network::new(),
            low: [filter; 2],
            high: [filter; 2],
            body: filter,
        }
    }

    pub(super) fn kind(&self) -> Kind {
        self.kind
    }

    /// Moves elsewhere, at once. For when nothing of it is heard.
    pub(super) fn set(&mut self, kind: Kind, depth: f64) {
        self.kind = kind;
        (self.depth, self.wanted) = (depth, depth);
        self.clear();
        self.tune();
    }

    pub(super) fn go(&mut self, depth: f64) {
        self.wanted = depth;
    }

    /// Forgets what was heard in it.
    pub(super) fn clear(&mut self) {
        match self.kind {
            Kind::Hall => self.network.set(HALL),
            Kind::Wide => self.network.set(WIDE),
            Kind::NextDoor => self.network.set(PARTY),
            Kind::None | Kind::Radio => {}
        }
        let filters = self.low.iter_mut().chain(&mut self.high);
        filters.chain([&mut self.body]).for_each(Filter::clear);
    }

    /// Sets the filters for the depth.
    fn tune(&mut self) {
        let (low, high, body) = match self.kind {
            // A thicker wall lets less through: 1100 to 220 Hz. What is left of a party is the
            // bass, which the wall itself rings with.
            Kind::NextDoor => (
                1_100.0 * 0.2_f64.powf(self.depth),
                25.0,
                Coefs::peak(85.0, 4.0 * self.depth, 1.5),
            ),
            // A smaller loudspeaker: from 6 kHz and 120 Hz to 2.4 kHz and 480 Hz.
            Kind::Radio => (
                6_000.0 * 0.4_f64.powf(self.depth),
                120.0 * 4_f64.powf(self.depth),
                Coefs::peak(1_300.0, 6.0 * self.depth, 1.5),
            ),
            Kind::None | Kind::Hall | Kind::Wide => return,
        };
        for filter in &mut self.low {
            filter.coefs = Coefs::below(low);
        }
        for filter in &mut self.high {
            filter.coefs = Coefs::above(high);
        }
        self.body.coefs = body;
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "the network is in single precision"
    )]
    #[inline]
    fn echo(&mut self, x: Pair) -> Pair {
        self.network.next(x.map(|x| x as f32)).map(f64::from)
    }

    #[inline]
    pub(super) fn next(&mut self, x: Pair) -> Pair {
        if self.step == 0 {
            self.step = STEP;
            let left = self.wanted - self.depth;
            if left != 0.0 {
                self.depth = if left.abs() < 1e-3 {
                    self.wanted
                } else {
                    self.depth + left * FOLLOWS
                };
                self.tune();
            }
        }
        self.step -= 1;
        let depth = self.depth;
        match self.kind {
            Kind::None => x,
            Kind::Hall | Kind::Wide => {
                let wet = self.echo(x);
                let much = if self.kind == Kind::Wide { 0.4 } else { 0.5 };
                // As loud as before: what the echoes add the sound itself gives up.
                let (dry, wet_by) = (1.0 - 0.45 * depth, depth * much);
                [x[0] * dry + wet[0] * wet_by, x[1] * dry + wet[1] * wet_by]
            }
            Kind::NextDoor => {
                // Nobody hears through a wall what is left and what is right.
                let middle = f64::midpoint(x[0], x[1]);
                let near = [
                    middle + (x[0] - middle) * 0.2,
                    middle + (x[1] - middle) * 0.2,
                ];
                let through = self.low.iter_mut().fold(near, |x, filter| filter.next(x));
                let through = self.body.next(self.high[0].next(through));
                let wet = self.echo(through);
                [through[0] + wet[0] * 0.5, through[1] + wet[1] * 0.5]
            }
            Kind::Radio => {
                let middle = f64::midpoint(x[0], x[1]);
                let filters = self.high.iter_mut().chain(&mut self.low);
                let narrow = filters.fold([middle; 2], |x, filter| filter.next(x));
                let [narrow, _] = self.body.next(narrow);
                // The amplifier bends what is loud, more on one side than on the other.
                let drive = 1.0 + 2.5 * depth;
                let bent = (narrow * drive + 0.12 * depth).tanh() - (0.12 * depth).tanh();
                [bent / drive.sqrt(); 2]
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "small numbers, and a wrong one fails the test"
    )]

    use std::f64::consts::TAU;

    use super::super::biquad::tests::gain_of;
    use super::*;

    fn in_a(kind: Kind, depth: f64) -> Room {
        let mut room = Room::new();
        room.set(kind, depth);
        room
    }

    /// The power of what comes out of a click between two moments, in decibels.
    fn echo(room: &mut Room, from: f64, to: f64, seconds: f64) -> Vec<f64> {
        let frames = |time: f64| (time * 48_000.0) as usize;
        let mut heard = Vec::new();
        for n in 0..frames(seconds) {
            let x = if n == 0 { 1.0 } else { 0.0 };
            let [left, _] = room.next([x, x]);
            heard.push(left);
        }
        let part = frames(to - from);
        let heard = heard.get(frames(from)..).unwrap();
        heard
            .chunks_exact(part)
            .map(|part| 10.0 * part.iter().map(|x| x * x).sum::<f64>().log10())
            .collect()
    }

    /// It fades as fast as it is said to, evenly, and then is gone.
    #[test]
    fn a_hall_fades_in_its_time() {
        for (kind, fades) in [(Kind::Hall, HALL.fades), (Kind::Wide, WIDE.fades)] {
            let parts = echo(&mut in_a(kind, 1.0), 0.3, 0.5, 2.5);
            let fall = (parts[0] - parts[5]) / 1.0;
            let said = 60.0 / f64::from(fades);
            // The high tones go faster, so all together it is a little more.
            assert!(
                (said * 0.9..said * 1.5).contains(&fall),
                "{kind:?}: {fall}, {said}"
            );
            for pair in parts.windows(2) {
                assert!(pair[1] < pair[0] + 1.0, "{kind:?}: {parts:?}");
            }
        }
    }

    /// Nothing in there may ever build up, whatever is played.
    #[test]
    fn no_room_grows_louder_by_itself() {
        for kind in [Kind::Hall, Kind::Wide, Kind::NextDoor, Kind::Radio] {
            for pitch in [45.0, 97.0, 440.0, 1_301.0, 6_000.0] {
                let mut room = in_a(kind, 1.0);
                let mut most = [0.0_f64; 2];
                for n in 0..192_000_u32 {
                    let x = (TAU * pitch * f64::from(n) / 48_000.0).sin();
                    let y = room.next([x, x * 0.5]).map(f64::abs);
                    let half = usize::from(n >= 96_000);
                    most[half] = most[half].max(y[0]).max(y[1]);
                }
                assert!(
                    most[0] < 4.0 && most[1] < most[0] * 1.1,
                    "{kind:?} {pitch}: {most:?}"
                );
            }
        }
    }

    #[test]
    fn a_wall_and_a_radio_leave_what_goes_through_them() {
        let through = |kind, depth, pitch| {
            let mut room = in_a(kind, depth);
            gain_of(pitch, |x| room.next(x.map(|x| x * 0.01)).map(|x| x * 100.0))
        };
        assert!(through(Kind::NextDoor, 0.5, 80.0) > -3.0);
        assert!(through(Kind::NextDoor, 0.5, 4_000.0) < -50.0);
        assert!(through(Kind::NextDoor, 1.0, 800.0) < through(Kind::NextDoor, 0.0, 800.0) - 20.0);
        assert!(through(Kind::Radio, 0.5, 1_200.0) > -3.0);
        assert!(through(Kind::Radio, 0.5, 60.0) < -30.0);
        assert!(through(Kind::Radio, 0.5, 12_000.0) < -30.0);
    }

    /// Music, here noise with less of the high tones, is about as loud in a hall as before.
    #[test]
    fn a_hall_is_as_loud_as_the_song() {
        for kind in [Kind::Hall, Kind::Wide] {
            for depth in [0.5, 1.0] {
                let mut room = in_a(kind, depth);
                let (mut seed, mut brown) = (1_u32, 0.0);
                let mut power = [0.0; 2];
                for n in 0..480_000 {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    let white = f64::from(seed) / f64::from(u32::MAX) - 0.5;
                    brown = brown * 0.95 + white * 0.1;
                    let y = room.next([brown, brown]);
                    if n > 240_000 {
                        power[0] += brown * brown;
                        power[1] += y[0] * y[0];
                    }
                }
                let louder = 10.0 * (power[1] / power[0]).log10();
                assert!(louder.abs() < 2.5, "{kind:?} {depth}: {louder}");
            }
        }
    }
}
