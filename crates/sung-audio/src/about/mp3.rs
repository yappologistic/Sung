//! MP3 files: a tag, and then small pieces that each say how they were made (ISO/IEC 11172-3).

use std::io::{Read, Seek};

use super::bytes::{Part, Reader, big};
use super::{About, Told, id3, length_of, rate_of};

/// In thousands of bits per second, for the first edition and for the later one with its lower
/// rates.
const RATES: [[u32; 15]; 2] = [
    [
        0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
    ],
    [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160],
];
/// How many pieces have to be of one kind to believe that all are.
const ALIKE: usize = 24;

/// How one piece was made.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Piece {
    /// Of the first edition.
    is_first: bool,
    bit_rate: u32,
    rate: u32,
    channels: u8,
    /// In bytes.
    size: u32,
}

impl Piece {
    fn of(head: [u8; 4]) -> Option<Self> {
        let bits = big(&head);
        // Eleven bits by which it is found, and it is of the third layer, or no MP3.
        if bits >> 21 != 0x7ff || bits >> 17 & 3 != 1 {
            return None;
        }
        let half = match bits >> 19 & 3 {
            3 => 0,
            2 => 1,
            0 => 2,
            _ => return None,
        };
        let is_first = half == 0;
        let rate = [44_100, 48_000, 32_000].get((bits >> 10 & 3) as usize)? >> half;
        let rates = RATES.get(usize::from(!is_first))?;
        let bit_rate = rates.get((bits >> 12 & 15) as usize)? * 1_000;
        let slots = if is_first { 144 } else { 72 };
        (bit_rate > 0).then_some(Self {
            is_first,
            bit_rate,
            rate,
            channels: if bits >> 6 & 3 == 3 { 1 } else { 2 },
            size: slots * bit_rate / rate + (bits >> 9 & 1),
        })
    }

    /// How many samples are in one.
    fn samples(self) -> u64 {
        if self.is_first { 1_152 } else { 576 }
    }

    /// Whether another one can be of the same song.
    fn goes_with(self, other: Self) -> bool {
        (self.is_first, self.rate) == (other.is_first, other.rate)
    }
}

pub(super) fn read<F: Read + Seek>(file: &mut Reader<F>) -> Option<About> {
    let mut told = Told::default();
    if file.few::<3>()? == *b"ID3" {
        file.go(0)?;
        id3::read(file, &mut told)?;
    } else {
        file.go(0)?;
    }
    let begin = file.at();
    let first = Piece::of(file.few()?)?;
    let inside = file.bytes(u64::from(first.size).checked_sub(4)?)?;
    let second = Piece::of(file.few()?).filter(|second| first.goes_with(*second))?;
    let sound = file.size() - begin;
    let (length, bit_rate) = match counted(&inside, first) {
        Some((is_even, pieces, bytes)) => {
            // Two songs in one file, or half of one: the count is not of what is here.
            if u64::from(bytes).abs_diff(sound) > sound / 16 {
                return None;
            }
            let length = length_of(u64::from(pieces) * first.samples(), first.rate)?;
            let rate = rate_of(bytes.into(), length);
            (length, if is_even { Some(second.bit_rate) } else { rate })
        }
        // It is counted in another way, or in none that can be told here.
        None if [b"Xing", b"Info", b"VBRI"]
            .iter()
            .any(|word| holds(&inside, &word[..])) =>
        {
            return None;
        }
        None => {
            file.go(begin)?;
            for _ in 0..ALIKE {
                let piece = Piece::of(file.few()?).filter(|piece| first.goes_with(*piece))?;
                if piece.bit_rate != first.bit_rate {
                    return None;
                }
                file.skip(u64::from(piece.size).checked_sub(4)?)?;
            }
            let bytes = u32::try_from(sound).ok()?;
            let length = length_of(u64::from(bytes) * 8, first.bit_rate)?;
            (length, Some(first.bit_rate))
        }
    };
    if told.is_empty() {
        // The old tag counts when there is no other.
        file.go(file.size().checked_sub(128)?)?;
        if file.few::<3>()? == *b"TAG" {
            id3::old(file, &mut told)?;
        }
    }
    Some(About {
        length: Some(length),
        codec: Some("MP3".to_owned()),
        bit_rate,
        sample_rate: Some(first.rate),
        depth: None,
        channels: Some(first.channels),
        ..told.about()
    })
}

fn holds(bytes: &[u8], word: &[u8]) -> bool {
    bytes.windows(word.len()).any(|part| part == word)
}

/// What many programs write into a first piece without sound: whether all are of one bit rate, how
/// many there are, and how many bytes they are.
fn counted(inside: &[u8], piece: Piece) -> Option<(bool, u32, u32)> {
    let side = match (piece.is_first, piece.channels) {
        (true, 2) => 32,
        (true, _) | (false, 2) => 17,
        (false, _) => 9,
    };
    let mut left = Part(inside);
    left.take(side)?;
    let is_even = match left.take(4)? {
        b"Info" => true,
        b"Xing" => false,
        _ => return None,
    };
    if left.be(4)? & 3 != 3 {
        return None;
    }
    Some((is_even, left.be(4)?, left.be(4)?))
}
