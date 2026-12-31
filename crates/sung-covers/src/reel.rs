//! The pictures of a song's video, and how to fetch only those that are about to be seen.
//!
//! The site keeps them in one file without the sound: an MP4 whose beginning says how it is made,
//! then an index, then pieces of some five seconds that can each be read on their own
//! (ISO/IEC 14496-12, 8.16.3, "Segment Index Box"). So the way to a place in the middle is the
//! beginning, the index, and the piece it is in, and nothing between them is asked for.

use std::ops::RangeInclusive;
use std::sync::Arc;
use std::time::Duration;

use sung_language::tr;
use sung_net::{Cancel, Client, Error, Limits, Method, Question};

/// The most pictures a second. A film of sixty is shown with every second one.
const FASTEST: u32 = 30;
/// The longest side.
const LONGEST: u32 = 4096;
/// The most bytes of the beginning and the index together, and of a piece: five seconds of
/// 1080 lines have 4 MB.
const ABOUT: u64 = 1 << 20;
const PIECE: u64 = 24 << 20;
/// The most pieces. A film of two hours has 1500.
const PIECES: usize = 10_000;
const LIMITS: Limits = Limits {
    bytes: PIECE,
    time: Duration::from_secs(30),
};
/// Waits before the second try of a request, the third and the fourth.
const PAUSES: [Duration; 3] = [
    Duration::from_millis(300),
    Duration::from_secs(1),
    Duration::from_secs(3),
];

/// Where the pictures of a video are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reel {
    /// The address of the file.
    pub url: String,
    /// Headers to send with it.
    pub headers: Vec<(String, String)>,
    /// The bytes that say how it is made.
    pub head: RangeInclusive<u64>,
    /// Those of the index.
    pub index: RangeInclusive<u64>,
    /// In pixels.
    pub width: u32,
    /// In pixels.
    pub height: u32,
    /// Pictures a second.
    pub rate: u32,
}

/// Why a video is not shown.
#[derive(Debug, thiserror::Error)]
pub(crate) enum Trouble {
    #[error(transparent)]
    Net(#[from] Error),
    /// It is not made as those of the site are.
    #[error("{}", tr!("the video cannot be read"))]
    Shape,
}

/// One piece.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Piece {
    from: Duration,
    bytes: RangeInclusive<u64>,
}

/// What is known of a reel once its beginning was fetched.
#[derive(Debug)]
pub(crate) struct Index {
    /// How it is made, as `ffmpeg` has to be told first.
    pub(crate) head: Vec<u8>,
    /// The time that its first picture has in the file, which is the beginning of the film.
    pub(crate) zero: Duration,
    pieces: Vec<Piece>,
}

impl Reel {
    /// Whether it makes sense.
    fn is_sound(&self) -> bool {
        let long = |bytes: &RangeInclusive<u64>| bytes.end().saturating_sub(*bytes.start());
        let side = |side: u32| (1..=LONGEST).contains(&side);
        side(self.width)
            && side(self.height)
            && !self.head.is_empty()
            && !self.index.is_empty()
            && long(&self.head).saturating_add(long(&self.index)) < ABOUT
    }

    /// The pictures of it that are shown, a second.
    pub(crate) fn pace(&self) -> u32 {
        self.rate.clamp(1, FASTEST)
    }

    /// From one picture to the next.
    pub(crate) fn step(&self) -> Duration {
        Duration::from_secs(1) / self.pace()
    }

    /// Fetches what one has to know before any of its pictures. Blocks.
    pub(crate) fn open(&self, client: &Client, cancel: &Cancel) -> Result<Index, Trouble> {
        if !self.is_sound() {
            return Err(Trouble::Shape);
        }
        // They lie one after the other, so it is one request.
        let (head, index) = (&self.head, &self.index);
        if head.end().checked_add(1) == Some(*index.start()) {
            let mut both = self.fetch(client, &(*head.start()..=*index.end()), cancel)?;
            let at = usize::try_from(head.end() - head.start() + 1).map_err(|_| Trouble::Shape)?;
            if at > both.len() {
                return Err(Trouble::Shape);
            }
            let after = both.split_off(at);
            return Index::read(both, &after, index.end() + 1);
        }
        let start = self.fetch(client, head, cancel)?;
        Index::read(start, &self.fetch(client, index, cancel)?, index.end() + 1)
    }

    /// Fetches a piece. Blocks. `None` after the last.
    pub(crate) fn piece(
        &self,
        index: &Index,
        number: usize,
        client: &Client,
        cancel: &Cancel,
    ) -> Result<Option<Arc<[u8]>>, Trouble> {
        let Some(piece) = index.pieces.get(number) else {
            return Ok(None);
        };
        let bytes = self.fetch(client, &piece.bytes, cancel)?;
        Ok(Some(bytes.into()))
    }

    /// Fetches some of the file, and tries again when that may help.
    fn fetch(
        &self,
        client: &Client,
        bytes: &RangeInclusive<u64>,
        cancel: &Cancel,
    ) -> Result<Vec<u8>, Trouble> {
        let range = format!("bytes={}-{}", bytes.start(), bytes.end());
        let mut headers: Vec<(&str, &str)> = vec![("Range", &range)];
        headers.extend(self.headers.iter().map(|(name, value)| (&**name, &**value)));
        let question = Question {
            url: &self.url,
            headers: &headers,
            method: Method::Get,
        };
        let wanted = bytes.end() - bytes.start() + 1;
        // Whoever sends the whole file instead is stopped after as much as was asked for.
        let limits = Limits {
            bytes: wanted.min(LIMITS.bytes),
            ..LIMITS
        };
        let mut pauses = PAUSES.iter();
        loop {
            match client.ask(&question, limits, cancel) {
                Ok(body) if u64::try_from(body.len()) == Ok(wanted) => return Ok(body),
                Ok(_) => return Err(Trouble::Shape),
                Err(error) => match pauses.next().filter(|_| error.is_temporary()) {
                    Some(pause) if !cancel.wait(*pause) => {}
                    _ => return Err(error.into()),
                },
            }
        }
    }
}

impl Index {
    /// Reads the index, which ends before the byte `end` of the file.
    fn read(head: Vec<u8>, index: &[u8], end: u64) -> Result<Self, Trouble> {
        let mut pieces = pieces(index, end).ok_or(Trouble::Shape)?;
        let zero = pieces.first().map_or(Duration::ZERO, |piece| piece.from);
        for piece in &mut pieces {
            piece.from = piece.from.saturating_sub(zero);
        }
        Ok(Self { head, zero, pieces })
    }

    /// The piece that has this moment.
    pub(crate) fn at(&self, time: Duration) -> usize {
        let after = self.pieces.partition_point(|piece| piece.from <= time);
        after.saturating_sub(1)
    }
}

/// The pieces that a segment index box lists, or `None` if it makes no sense.
fn pieces(index: &[u8], end: u64) -> Option<Vec<Piece>> {
    let mut rest = Reader(index);
    let size = rest.four()?;
    if rest.take(4)? != b"sidx" || usize::try_from(size).ok()? != index.len() {
        return None;
    }
    let version = rest.four()? >> 24;
    let _id = rest.four()?;
    let scale = u64::from(rest.four()?);
    let (mut time, gap) = if version == 0 {
        (u64::from(rest.four()?), u64::from(rest.four()?))
    } else {
        (rest.eight()?, rest.eight()?)
    };
    let count = usize::try_from(rest.four()? & 0xffff).ok()?;
    let mut start = end.checked_add(gap)?;
    if scale == 0 || count == 0 || count > PIECES {
        return None;
    }
    let mut pieces = Vec::with_capacity(count);
    for _ in 0..count {
        let size = rest.four()?;
        let long = rest.four()?;
        let _points = rest.four()?;
        // One that leads to another index is not what the site makes.
        if size >> 31 != 0 || size == 0 || u64::from(size) > PIECE {
            return None;
        }
        let from = Duration::try_from_secs_f64(whole(time) / whole(scale)).ok()?;
        let next = start.checked_add(u64::from(size))?;
        pieces.push(Piece {
            from,
            bytes: start..=next - 1,
        });
        start = next;
        time = time.checked_add(u64::from(long))?;
    }
    Some(pieces)
}

#[expect(clippy::cast_precision_loss, reason = "exact up to 2^53")]
fn whole(number: u64) -> f64 {
    number as f64
}

/// Reads numbers off the front of some bytes.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(taken)
    }

    fn four(&mut self) -> Option<u32> {
        self.take(4)?.try_into().ok().map(u32::from_be_bytes)
    }

    fn eight(&mut self) -> Option<u64> {
        self.take(8)?.try_into().ok().map(u64::from_be_bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An index as the site writes it: a thousand counts a second.
    fn index(of: &[(u32, u32)]) -> Vec<u8> {
        let mut bytes = Vec::new();
        let count = u32::try_from(of.len()).unwrap();
        let words = [0, 1, 1000, 0, 0, count];
        bytes.extend(words.iter().flat_map(|word: &u32| word.to_be_bytes()));
        for (size, long) in of {
            let words = [*size, *long, 0x9000_0000];
            bytes.extend(words.iter().flat_map(|word| word.to_be_bytes()));
        }
        let mut whole = u32::try_from(bytes.len() + 8)
            .unwrap()
            .to_be_bytes()
            .to_vec();
        whole.extend(b"sidx");
        whole.extend(bytes);
        whole
    }

    #[test]
    fn the_piece_of_a_moment_is_found() {
        let bytes = index(&[(100, 5000), (50, 4960), (70, 3000)]);
        let index = Index::read(Vec::new(), &bytes, 1000).unwrap();
        for (ms, piece, range) in [
            (0, 0, 1000..=1099),
            (4999, 0, 1000..=1099),
            (5000, 1, 1100..=1149),
            (9959, 1, 1100..=1149),
            (9960, 2, 1150..=1219),
            (90_000, 2, 1150..=1219),
        ] {
            let at = index.at(Duration::from_millis(ms));
            assert_eq!((at, &index.pieces[at].bytes), (piece, &range), "{ms}");
        }
    }

    #[test]
    fn an_index_that_makes_no_sense_is_none() {
        let good = index(&[(100, 5000), (50, 4960)]);
        assert!(pieces(&good, 0).is_some());
        for end in 0..good.len() {
            assert!(pieces(&good[..end], 0).is_none(), "{end}");
        }
        assert!(pieces(&good, u64::MAX - 20).is_none(), "past every file");
        assert!(pieces(&index(&[]), 0).is_none());
        assert!(pieces(&index(&[(0, 5000)]), 0).is_none());
        assert!(
            pieces(&index(&[(1 << 31 | 9, 5000)]), 0).is_none(),
            "leads on"
        );
        assert!(
            pieces(&index(&[(u32::MAX >> 1, 5000)]), 0).is_none(),
            "too large"
        );
        let mut other = good.clone();
        other[4] = b'S';
        assert!(pieces(&other, 0).is_none());
        let mut still = good;
        still[16..20].fill(0);
        assert!(pieces(&still, 0).is_none(), "no time in it");
    }
}
