//! What a person can have done to the sound: ten bands of tone, rooms, a crossfeed for headphones, a
//! quieter singer, and a guard against peaks.
//!
//! All of it is one [`Rack`] behind the mixer. It is made when the first of them is asked for and
//! goes back to the control thread when the last has faded out, so without them the samples are not
//! touched at all. Whatever is changed glides there in 20 ms, for a jump in the sound is a click.
//!
//! | Module | What | After |
//! |---|---|---|
//! | `biquad` | Second order filters | R. Bristow-Johnson, *Audio EQ Cookbook* |
//! | `curve` | Ten bands that meet the values asked for | V. Välimäki, J. Liski, *Accurate Cascade Graphic Equalizer*, 2017 |
//! | `crossfeed` | Each ear hears both loudspeakers | S. Linkwitz 1971, B. Bauer 1961, with the values of bs2b |
//! | `singer` | The middle of the picture | S. Linkwitz, R. Riley 1976, for the bands |
//! | `room` | Halls, a wall, an old radio | J.-M. Jot, A. Chaigne 1991, for the network |
//! | `limiter` | True peaks | ITU-R BS.1770-5, annex 2 |

mod biquad;
mod crossfeed;
mod curve;
mod limiter;
mod rack;
mod room;
mod singer;

pub(crate) use biquad::{Coefs, Filter};
pub(crate) use rack::Rack;

pub use curve::Curve;

/// How many bands the tone has.
pub const TONES: usize = 10;
/// The middle of each band in hertz: the octaves of ISO 266 around 1 kHz.
pub const PITCHES: [f32; TONES] = [
    31.5, 63.0, 125.0, 250.0, 500.0, 1_000.0, 2_000.0, 4_000.0, 8_000.0, 16_000.0,
];
/// The farthest a band goes, in decibels each way.
pub const FARTHEST: f32 = 12.0;

/// Where the music plays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Room {
    /// Nowhere else.
    #[default]
    None,
    /// A concert hall.
    Hall,
    /// So large that it is an effect, as slowed songs have it.
    Wide,
    /// On the other side of a wall.
    NextDoor,
    /// Out of a small old radio.
    Radio,
}

/// How much of each loudspeaker the other ear hears in headphones.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Crossfeed {
    /// Nothing, as headphones are.
    #[default]
    Off,
    /// 9.5 dB less than its own ear.
    Light,
    /// 4.5 dB less, which is a pair of loudspeakers at 30° (bs2b's own values).
    Wide,
}

/// What is done to the sound. By itself nothing is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shape {
    /// The level of each band in decibels, within [`FARTHEST`].
    pub tone: [f32; TONES],
    /// The room it plays in.
    pub room: Room,
    /// How much of a room it is, 0 to 1. At 0 there is none.
    pub depth: f32,
    /// For headphones.
    pub crossfeed: Crossfeed,
    /// How much quieter what is in the middle gets, 0 to 1.
    pub singer: f32,
    /// Keeps true peaks under -1 dB, for songs that are raised past what their peaks allow. Any
    /// other effect does that too.
    pub limit: bool,
}

impl Shape {
    /// Whether the sound stays as it is.
    pub fn is_none(&self) -> bool {
        !self.limit && !self.is_heard()
    }

    /// Whether it sounds different on purpose.
    pub(crate) fn is_heard(&self) -> bool {
        self.tone.iter().any(|band| *band != 0.0)
            || (self.room != Room::None && self.depth > 0.0)
            || self.crossfeed != Crossfeed::Off
            || self.singer > 0.0
    }

    /// The same with every number in its limits.
    #[must_use]
    pub(crate) fn bounded(mut self) -> Self {
        let within = |value: f32, least: f32, most: f32| {
            if value.is_finite() {
                value.clamp(least, most)
            } else {
                0.0
            }
        };
        self.tone = self.tone.map(|band| within(band, -FARTHEST, FARTHEST));
        self.depth = within(self.depth, 0.0, 1.0);
        self.singer = within(self.singer, 0.0, 1.0);
        self
    }
}
