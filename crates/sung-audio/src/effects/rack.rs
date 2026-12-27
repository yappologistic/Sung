//! All effects in a row, behind the mixer.

use super::biquad::Pair;
use super::crossfeed::Crossfeed;
use super::curve::{Curve, Tone};
use super::limiter::Limiter;
use super::room::Room;
use super::singer::Singer;
use super::{Crossfeed as Much, Room as Kind, Shape};
use crate::mixer::Ramp;
use crate::{CHANNELS, RATE};

/// How long a change takes, in frames: 20 ms.
const GLIDE: u32 = RATE / 50;
/// How long the last echo takes to go when nothing plays any more: 200 ms, for the stream rests
/// 300 ms after the last sound.
const CLOSES: u32 = RATE / 5;

/// How much of an effect there is.
#[derive(Debug)]
struct Mix(Ramp);

impl Mix {
    fn go(&mut self, to: f32, frames: u32) {
        if frames == 0 {
            self.0 = Ramp::at(to);
        } else if self.0.goal().to_bits() != to.to_bits() {
            self.0.go_in(to, frames.into());
        }
    }

    /// Whether there is none and is going to be none.
    fn is_off(&self) -> bool {
        self.0.is_silent()
    }

    #[inline]
    fn next(&mut self, dry: Pair, wet: Pair) -> Pair {
        let part = f64::from(self.0.next());
        [
            dry[0] + (wet[0] - dry[0]) * part,
            dry[1] + (wet[1] - dry[1]) * part,
        ]
    }
}

/// The effects, and the way from one shape to another.
#[derive(Debug)]
pub(crate) struct Rack {
    shape: Shape,
    tone: Tone,
    singer: Singer,
    /// How much of the singer stays.
    leaves: Ramp,
    sings: Mix,
    room: Room,
    lives: Mix,
    crossfeed: Crossfeed,
    much: Much,
    feeds: Mix,
    limiter: Limiter,
    /// The person does not compare with the original right now.
    heard: Mix,
    /// All of this instead of the sound as it is.
    there: Mix,
    /// Closes when nothing plays, so that a hall is not cut off.
    door: Ramp,
    /// The last frames were nothing at all.
    is_idle: bool,
    was_mono: bool,
}

/// How much of the singer stays, as a factor.
#[expect(clippy::cast_possible_truncation, reason = "a factor")]
fn leaves(singer: f32) -> f32 {
    // All the way is 26 dB down, which is a singer in the next room; more would leave holes.
    10_f64.powf(f64::from(singer) * -26.0 / 20.0) as f32
}

impl Rack {
    /// One that does nothing. It takes 450 KB, so it is made by the control thread.
    pub(crate) fn new() -> Self {
        let off = || Mix(Ramp::at(0.0));
        Self {
            shape: Shape::default(),
            tone: Tone::new(),
            singer: Singer::new(),
            leaves: Ramp::at(1.0),
            sings: off(),
            room: Room::new(),
            lives: off(),
            crossfeed: Crossfeed::new(Much::Light),
            much: Much::Off,
            feeds: off(),
            limiter: Limiter::new(),
            heard: Mix(Ramp::at(1.0)),
            there: off(),
            door: Ramp::at(1.0),
            is_idle: true,
            was_mono: false,
        }
    }

    /// Goes to another shape: gradually, or at once when nobody hears it.
    pub(crate) fn set(&mut self, shape: &Shape, curve: &Curve, heard: bool) {
        let glide = if heard { GLIDE } else { 0 };
        if shape.tone.map(f32::to_bits) != self.shape.tone.map(f32::to_bits) {
            self.tone.go(&shape.tone, curve, glide);
        }
        if shape.singer > 0.0 {
            if self.sings.is_off() {
                self.singer.clear();
                self.leaves = Ramp::at(leaves(shape.singer));
            } else {
                self.leaves.go_in(leaves(shape.singer), glide.into());
            }
        }
        self.shape = *shape;
        self.follow(glide);
    }

    /// Brings every effect to what is asked for. One that has to become another first goes, and
    /// comes back when it is gone.
    fn follow(&mut self, glide: u32) {
        let shape = self.shape;
        // From one song to the next it stays as it is until something is known of that one.
        let before = self.sings.0.goal() > 0.0;
        let sings = shape.singer > 0.0 && self.singer.has_middle().unwrap_or(before);
        self.sings.go(f32::from(u8::from(sings)), glide);
        let kind = if shape.depth > 0.0 {
            shape.room
        } else {
            Kind::None
        };
        if glide == 0 {
            self.lives.go(0.0, 0);
            self.feeds.go(0.0, 0);
        }
        if kind == self.room.kind() {
            self.room.go(shape.depth.into());
        } else if self.lives.is_off() {
            self.room.set(kind, shape.depth.into());
        }
        let lives = kind != Kind::None && kind == self.room.kind();
        self.lives.go(f32::from(u8::from(lives)), glide);
        if shape.crossfeed != self.much && self.feeds.is_off() {
            self.much = shape.crossfeed;
            self.crossfeed = Crossfeed::new(self.much);
        }
        let feeds = self.much != Much::Off && self.much == shape.crossfeed;
        self.feeds.go(f32::from(u8::from(feeds)), glide);
        let over = shape.is_none() && self.is_plain();
        self.there.go(f32::from(u8::from(!over)), glide);
    }

    /// Whether every effect has faded out.
    fn is_plain(&self) -> bool {
        self.tone.is_flat() && self.sings.is_off() && self.lives.is_off() && self.feeds.is_off()
    }

    /// Whether it can be taken away: nothing is asked for and nothing is heard of it.
    pub(crate) fn is_over(&self) -> bool {
        self.shape.is_none() && self.there.is_off()
    }

    /// Whether it is about to go, so that peaks are somebody else's matter.
    pub(crate) fn is_leaving(&self) -> bool {
        self.there.0.goal() <= 0.0
    }

    /// Lets the sound be heard as it is, but for its peaks, or with the effects again.
    pub(crate) fn original(&mut self, on: bool) {
        self.heard.go(f32::from(u8::from(!on)), GLIDE);
    }

    /// Another song begins.
    pub(crate) fn begin(&mut self) {
        self.singer.begin();
    }

    /// Whether the song has turned out to be in mono, or not to be, since this was last asked.
    pub(crate) fn mono(&mut self) -> Option<bool> {
        let mono = self.shape.singer > 0.0 && self.singer.is_mono();
        (std::mem::replace(&mut self.was_mono, mono) != mono).then_some(mono)
    }

    /// Forgets what was heard, while no stream runs.
    pub(crate) fn clear(&mut self) {
        self.tone.clear();
        self.singer.clear();
        self.room.clear();
        self.crossfeed = Crossfeed::new(self.much);
        self.limiter.clear();
        self.follow(0);
        self.door = Ramp::at(1.0);
        self.is_idle = true;
    }

    /// Works on a buffer. `plays` is whether there is a song in it.
    pub(crate) fn work(&mut self, out: &mut [f32], plays: bool) {
        if plays {
            self.is_idle = false;
            if self.door.goal() < 1.0 {
                self.door.go_in(1.0, (GLIDE / 4).into());
            }
        } else if self.is_idle {
            return;
        } else if self.door.goal() > 0.0 {
            self.door.go_in(0.0, CLOSES.into());
        }
        self.follow(GLIDE);
        for frame in out.as_chunks_mut::<CHANNELS>().0 {
            let dry = frame.map(f64::from);
            // Far below what is heard, so that no filter gets into the range where processors
            // are slow when the music stops.
            let x = dry.map(|x| x + 1e-20);
            let shaped = self.shaped(x);
            let limited = self.limiter.next(shaped);
            let there = f64::from(self.there.0.next());
            let door = f64::from(self.door.next());
            for ((sample, dry), wet) in frame.iter_mut().zip(dry).zip(limited) {
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "sound is in single precision"
                )]
                let mixed = (dry + (f64::from(wet) * door - dry) * there) as f32;
                *sample = mixed;
            }
        }
        if !plays && self.door.is_silent() {
            self.clear();
        }
    }

    #[inline]
    fn shaped(&mut self, x: Pair) -> Pair {
        // They go on while nobody hears them, or coming back would be a click.
        let shaped = self.effects(x);
        self.heard.next(x, shaped)
    }

    #[inline]
    fn effects(&mut self, x: Pair) -> Pair {
        let mut y = x;
        if self.shape.singer > 0.0 || !self.sings.is_off() {
            let leaves = f64::from(self.leaves.next());
            let without = self.singer.next(y, leaves);
            y = self.sings.next(y, without);
        }
        y = self.tone.next(y);
        if !self.lives.is_off() {
            let in_there = self.room.next(y);
            y = self.lives.next(y, in_there);
        }
        if !self.feeds.is_off() {
            let crossed = self.crossfeed.next(y);
            y = self.feeds.next(y, crossed);
        }
        y
    }
}
