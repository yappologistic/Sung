//! Ogg files with Vorbis or Opus (RFC 3533, RFC 7845): pages with pieces of packets, of which the
//! first two say everything.

use std::io::{Cursor, Read, Seek};

use super::bytes::{Part, Reader};
use super::{About, Told, flac, length_of, rate_of};

/// The largest page there can be. The last one begins somewhere in so much.
const PAGE: u64 = 27 + 255 + 255 * 255;
/// Opus counts at this rate, whatever the sound was made from.
const OPUS: u32 = 48_000;
/// A first page of sound that ends later than this is out of the middle of something.
const FIRST: u64 = 60;

/// What stands before the content of a page.
struct Head {
    /// The page begins the stream.
    is_first: bool,
    /// When its last sound ends, in samples. `u64::MAX` is "none ends here".
    end: u64,
    stream: u32,
    /// The lengths of the pieces in it.
    pieces: Vec<u8>,
}

impl Head {
    fn read<F: Read + Seek>(file: &mut Reader<F>) -> Option<Self> {
        let head = file.few::<27>()?;
        let mut head = Part(&head);
        if head.take(5)? != b"OggS\0" {
            return None;
        }
        let kind = head.be(1)?;
        let end = u64::from_le_bytes(head.take(8)?.try_into().ok()?);
        let stream = head.le()?;
        head.take(8)?;
        Some(Self {
            is_first: kind & 2 != 0,
            end,
            stream,
            pieces: file.bytes(u64::from(head.be(1)?))?,
        })
    }
}

pub(super) fn read<F: Read + Seek>(file: &mut Reader<F>) -> Option<About> {
    let first = Head::read(file)?;
    let [size] = *first.pieces else { return None };
    let begin = file.bytes(size.into())?;
    let (codec, channels, rate, usual) = sound(&begin)?;

    // The comments may go over many pages, and those hold nothing else.
    let mut comments = Vec::new();
    let mut next = Head::read(file)?;
    loop {
        // Another stream beside this one is a film or the like.
        if next.is_first || next.stream != first.stream {
            return None;
        }
        let packet = next.pieces.iter().position(|size| *size < 255);
        let pieces = next
            .pieces
            .iter()
            .take(packet.map_or(usize::MAX, |at| at + 1));
        let here = pieces.map(|size| u64::from(*size)).sum();
        comments.extend(file.bytes(here)?);
        if comments.len() > 4 << 20 {
            return None;
        }
        let whole: u64 = next.pieces.iter().map(|size| u64::from(*size)).sum();
        file.skip(whole - here)?;
        next = Head::read(file)?;
        if packet.is_some() {
            break;
        }
    }
    let mut told = Told::default();
    let mark: &[u8] = if codec == "OPUS" {
        b"OpusTags"
    } else {
        b"\x03vorbis"
    };
    flac::comments(comments.strip_prefix(mark)?, &mut told)?;
    if let Some(picture) = told.take(flac::PICTURE) {
        super::is_drawn(&kind_of(&picture)?).then_some(())?;
        told.has_picture = true;
    }

    // Past what else has to be known to decode it, to the first page of sound.
    let mut pages = 0;
    while next.end == 0 || next.end == u64::MAX {
        let whole = next.pieces.iter().map(|size| u64::from(*size)).sum();
        file.skip(whole)?;
        next = Head::read(file)?;
        pages += 1;
        if pages > 64 {
            return None;
        }
    }
    if next.end > FIRST * u64::from(rate) {
        return None;
    }
    let end = last(file, first.stream)?;
    let length = length_of(end, rate)?;
    Some(About {
        length: Some(length),
        codec: Some(codec.to_owned()),
        bit_rate: usual.or_else(|| rate_of(file.size(), length)),
        sample_rate: Some(rate),
        depth: None,
        channels: Some(channels),
        ..told.about()
    })
}

/// The codec, how many channels there are, the samples in a second, and the bits in one if it says
/// so.
fn sound(packet: &[u8]) -> Option<(&'static str, u8, u32, Option<u32>)> {
    if let Some(about) = packet.strip_prefix(b"OpusHead") {
        return Some(("OPUS", *about.get(1)?, OPUS, None));
    }
    let mut about = Part(packet.strip_prefix(b"\x01vorbis\0\0\0\0")?);
    let channels = u8::try_from(about.be(1)?).ok()?;
    let rate = about.le()?;
    about.le()?;
    let usual = about.le()?;
    // Below zero is "unknown", and so is zero.
    let usual = (1..=i32::MAX.cast_unsigned())
        .contains(&usual)
        .then_some(usual);
    (channels > 0).then_some(("VORBIS", channels, rate, usual))
}

/// What kind of picture is in a comment, which is a block of FLAC in letters (RFC 4648).
fn kind_of(picture: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    // Enough for the kind of picture and the length of the name of the format, and that itself.
    for four in picture.as_bytes().get(..64)?.as_chunks::<4>().0 {
        let mut bits = 0;
        for letter in four {
            let value = match letter {
                b'A'..=b'Z' => letter - b'A',
                b'a'..=b'z' => letter - b'a' + 26,
                b'0'..=b'9' => letter - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                _ => return None,
            };
            bits = bits << 6 | u32::from(value);
        }
        bytes.extend(bits.to_be_bytes().into_iter().skip(1));
    }
    let mut block = Part(&bytes);
    block.take(4)?;
    let size = usize::try_from(block.be(4)?).ok()?;
    block.take(size).map(<[u8]>::to_vec)
}

/// When the last page of the file ends, if that is of this stream too.
fn last<F: Read + Seek>(file: &mut Reader<F>, stream: u32) -> Option<u64> {
    let from = file.size().saturating_sub(PAGE);
    file.go(from)?;
    let end = file.bytes(file.size() - from)?;
    let page = (0..end.len()).rev().find_map(|at| {
        let page = end.get(at..).filter(|page| page.starts_with(b"OggS\0"))?;
        let page = Head::read(&mut Reader::new(Cursor::new(page), page.len() as u64))?;
        (page.end != u64::MAX || page.stream != stream).then_some(page)
    })?;
    (page.stream == stream).then_some(page.end)
}
