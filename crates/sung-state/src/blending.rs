//! Joining two songs by ear: from how the one ends and the other begins follows how long both
//! sound and where they change places.
//!
//! The two meet where the song that goes has faded to a good [`MEETS`] of its way from loud to
//! nothing, and the one that comes has as much of its own way before it. Each is about 14 dB under
//! its level there, so neither covers the other. A song that ends or begins at full level has no
//! such way, and gets [`LEAST`] instead: two songs that are both loud share less than a second.
//! There the bass changes hands, for two of them on top of each other are what makes a join muddy.
//! The silence at an end is no part of a song and lies under the other one.
//!
//! What this needs is measured once for each song and remembered, only while it is asked for.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::Duration;

use sung_audio::{Blend, Look};
use sung_model::TrackId;
use sung_store::{Edges, Store};

use crate::bench::Bench;
use crate::core::Message;

/// The part of a fade that lies before the meeting, or after it: from 8 dB under a song's level
/// to 14, where the whole way goes to 40.
const MEETS: f32 = 0.8;
/// What each song has at least on its side of the meeting: half of [`EASE`].
const LEAST: Duration = Duration::from_millis(400);
/// How long a song is brought in and taken away, whatever it does by itself.
const EASE: Duration = Duration::from_millis(800);
/// How long the bass takes to change hands, from its first to its last part.
const SWAP: Duration = Duration::from_millis(500);
/// The longest overlap, which is what the mixer keeps of an ending.
pub(crate) const LONGEST: Duration = Duration::from_secs(12);

/// How one song leads to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Join {
    /// For how long both sound. Zero is a join without a gap.
    pub(crate) overlap: Duration,
    pub(crate) blend: Blend,
}

/// Joins a song that ends like `old` to one that begins like `new`, sharing `most` at most. All
/// times are as heard.
pub(crate) fn join(old: Edges, new: Edges, most: Duration) -> Join {
    let Some(spare) = most.min(LONGEST).checked_sub(EASE) else {
        return Join::default();
    };
    // Silence is given up last, for it is what would be heard as a gap.
    let after = old.after.min(spare);
    let before = new.before.min(spare.saturating_sub(after));
    let spare = spare.saturating_sub(after + before);
    let side = |way: Duration| way.mul_f32(MEETS).max(LEAST);
    let (mut comes, mut goes) = (side(new.rises), side(old.fades));
    let more = (comes + goes).saturating_sub(EASE);
    if more > spare {
        // Both keep their least, and share the rest as they would have.
        let part = spare.as_secs_f32() / more.as_secs_f32();
        let less = |side: Duration| LEAST + side.saturating_sub(LEAST).mul_f32(part);
        (comes, goes) = (less(comes), less(goes));
    }
    let overlap = before + comes + goes + after;
    let part = |at: Duration| at.as_secs_f32() / overlap.as_secs_f32();
    let meeting = before + comes;
    let gone = meeting + goes;
    Join {
        overlap,
        blend: Blend {
            comes: (part(before), part(before + EASE)),
            goes: (part(gone.saturating_sub(EASE)), part(gone)),
            bass: Some((
                part(meeting.saturating_sub(SWAP / 2)),
                part(meeting + SWAP / 2),
            )),
        },
    }
}

/// Knows or finds out how songs begin and end.
#[derive(Debug)]
pub(crate) struct Blends {
    store: Arc<Store>,
    inbox: Sender<Message>,
    /// Whether songs are joined by ear.
    wanted: bool,
    bench: Bench<Look>,
}

impl Blends {
    pub(crate) fn new(store: Arc<Store>, inbox: Sender<Message>) -> Self {
        Self {
            store,
            inbox,
            wanted: false,
            bench: Bench::default(),
        }
    }

    /// Whether that is a change.
    pub(crate) fn set_wanted(&mut self, wanted: bool) -> bool {
        if !wanted {
            self.bench.clear();
        }
        std::mem::replace(&mut self.wanted, wanted) != wanted
    }

    /// How a song begins and ends. One that is not known is taken to be loud at both ends.
    pub(crate) fn edges(&self, id: &TrackId) -> Edges {
        self.known(id).unwrap_or_default()
    }

    fn known(&self, id: &TrackId) -> Option<Edges> {
        // A library that cannot be read has said so elsewhere.
        self.store.edges(id).ok().flatten()
    }

    /// Looks at a song that is on this computer, unless that was done. [`Message::Looked`]
    /// follows.
    pub(crate) fn measure(&mut self, id: &TrackId, path: PathBuf) {
        if self.wanted && !self.bench.has(id) && self.known(id).is_none() {
            self.bench.add(id, path, starter(&self.inbox));
        }
    }

    /// Takes what was found out and keeps it.
    pub(crate) fn measured(
        &mut self,
        id: &TrackId,
        answer: &Result<sung_audio::Edges, sung_audio::Error>,
    ) {
        self.bench.done(id, starter(&self.inbox));
        // One that cannot be decoded cannot be played either, and the player says so.
        if let Ok(edges) = answer {
            let sung_audio::Edges {
                before,
                rises,
                fades,
                after,
            } = *edges;
            let edges = Edges {
                before,
                rises,
                fades,
                after,
            };
            self.store.keep_edges(id.clone(), edges);
        }
    }
}

fn starter(inbox: &Sender<Message>) -> impl Fn(&TrackId, &Path) -> io::Result<Look> {
    |id, path| {
        let (inbox, id) = (inbox.clone(), id.clone());
        Look::start(path, move |answer| {
            let _ = inbox.send(Message::Looked(id, answer));
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edges(times: [f32; 4]) -> Edges {
        let [before, rises, fades, after] = times.map(Duration::from_secs_f32);
        Edges {
            before,
            rises,
            fades,
            after,
        }
    }

    fn seconds(join: &Join, part: f32) -> f32 {
        join.overlap.as_secs_f32() * part
    }

    fn near(value: f32, wanted: f32) {
        assert!((value - wanted).abs() < 0.01, "{value} and not {wanted}");
    }

    #[test]
    fn two_loud_songs_share_less_than_a_second() {
        let join = join(Edges::default(), Edges::default(), LONGEST);
        assert_eq!(join.overlap, EASE);
        assert_eq!(
            (join.blend.comes, join.blend.goes),
            ((0.0, 1.0), (0.0, 1.0))
        );
    }

    #[test]
    fn a_long_fade_has_the_next_song_over_its_end() {
        // Eight seconds of fading, then one of nothing. The next begins after half a second.
        let join = join(
            edges([0.0, 0.0, 8.0, 1.0]),
            edges([0.5, 0.0, 0.0, 0.0]),
            LONGEST,
        );
        near(join.overlap.as_secs_f32(), 0.5 + 0.4 + 6.4 + 1.0);
        // It is heard from its first sound on, and the other to its last.
        near(seconds(&join, join.blend.comes.0), 0.5);
        near(seconds(&join, join.blend.goes.1), 7.3);
        let (from, to) = join.blend.bass.unwrap();
        near(seconds(&join, from.midpoint(to)), 0.9);
    }

    /// Endings and beginnings nobody has heard yet.
    fn invented() -> impl Iterator<Item = (Edges, Edges, Duration)> {
        let mut state = 11_u32;
        let mut any = move |to: f32| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            to * f32::from(u16::try_from(state >> 16).unwrap()) / 65_536.0
        };
        (0..4_000).map(move |n| {
            let to = [0.5, 4.0, 20.0][n % 3];
            let mut four = || edges([any(to), any(to), any(to), any(to)]);
            (four(), four(), Duration::from_secs_f32(any(16.0)))
        })
    }

    #[test]
    fn whatever_the_songs_do_no_join_is_too_long_and_none_jumps() {
        for (old, new, most) in invented() {
            let join = join(old, new, most);
            assert!(join.overlap <= most.min(LONGEST) + Duration::from_micros(1));
            let Blend { comes, goes, bass } = join.blend;
            let Some(bass) = bass else {
                // There was no room for one.
                assert!(join == Join::default() && most < EASE);
                continue;
            };
            assert!(join.overlap + Duration::from_micros(1) >= EASE);
            for (from, to) in [comes, goes, bass] {
                assert!(from >= 0.0 && to <= 1.0 + 1e-6, "{join:?}");
                assert!(seconds(&join, to - from) >= SWAP.as_secs_f32() - 1e-3);
            }
            // Neither the first sound of the one nor the last of the other is lost: the next is
            // brought in where it begins, and the other taken away where it is over.
            let least = |time: Duration| time.as_secs_f32() + 1e-3;
            assert!(seconds(&join, comes.0) <= least(new.before));
            assert!(seconds(&join, 1.0 - goes.1) <= least(old.after));
            // The bass changes hands while both are there.
            assert!(bass.0 >= comes.0 && bass.1 <= goes.1 + 1e-6, "{join:?}");
        }
    }

    /// The longer a song fades, the longer the two are together.
    #[test]
    fn more_fading_is_never_a_shorter_join() {
        for (old, new, _) in invented() {
            let longer = Edges {
                fades: old.fades + Duration::from_secs(1),
                ..old
            };
            let of = |old| join(old, new, LONGEST).overlap;
            assert!(of(longer) + Duration::from_micros(2) >= of(old));
        }
    }
}
