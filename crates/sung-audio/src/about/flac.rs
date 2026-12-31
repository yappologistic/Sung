//! FLAC files (RFC 9639): blocks that say something about the sound, then the sound.

use std::io::{Read, Seek};

use super::bytes::{Part, Reader, big};
use super::{About, Told, length_of};

/// The most blocks that are looked at. A song has three to six.
const BLOCKS: usize = 256;
/// The comment with a picture, in files that have no other place for one.
pub(super) const PICTURE: &str = "metadata_block_picture";

pub(super) fn read<F: Read + Seek>(file: &mut Reader<F>) -> Option<About> {
    file.skip(4)?;
    let (mut told, mut sound) = (Told::default(), None);
    for _ in 0..BLOCKS {
        let [kind, size @ ..] = file.few::<4>()?;
        let next = file.at() + u64::from(big(&size));
        match kind & 0x7f {
            0 => sound = Some(file.few::<18>()?),
            4 => {
                comments(&file.bytes(u64::from(big(&size)))?, &mut told)?;
                // Here a picture has a block of its own, and one in the words is a mistake.
                if told.holds(PICTURE) {
                    return None;
                }
            }
            6 => {
                is_picture(file, next)?;
                told.has_picture = true;
            }
            _ => {}
        }
        file.go(next)?;
        if kind & 0x80 != 0 {
            // It has to begin here, or the file is damaged.
            let [0xff, 0xf8 | 0xf9] = file.few::<2>()? else {
                return None;
            };
            let sound = u64::from_be_bytes(*sound?.last_chunk()?);
            // 20 bits for the rate, 3 for the channels, 5 for the depth and 36 for the length.
            let rate = u32::try_from(sound >> 44).ok()?;
            let length = length_of(sound & 0xf_ffff_ffff, rate)?;
            return Some(About {
                length: Some(length),
                codec: Some("FLAC".to_owned()),
                bit_rate: super::rate_of(file.size(), length),
                sample_rate: Some(rate),
                depth: Some((sound >> 36 & 0x1f) as u8 + 1),
                channels: Some((sound >> 41 & 0x7) as u8 + 1),
                ..told.about()
            });
        }
    }
    None
}

/// Something if what follows is a picture that can be drawn.
fn is_picture<F: Read + Seek>(file: &mut Reader<F>, end: u64) -> Option<()> {
    file.skip(4)?;
    let kind = u64::from(big(&file.few::<4>()?));
    if file.at() + kind >= end {
        return None;
    }
    super::is_drawn(&file.bytes(kind)?).then_some(())
}

/// The comments of Vorbis, which Opus and FLAC have as well.
/// <https://xiph.org/vorbis/doc/v-comment.html>
pub(super) fn comments(bytes: &[u8], told: &mut Told) -> Option<()> {
    let mut left = Part(bytes);
    let program = left.le()?;
    left.take(usize::try_from(program).ok()?)?;
    for _ in 0..left.le()? {
        let size = left.le()?;
        let comment = left.take(usize::try_from(size).ok()?)?;
        let comment = std::str::from_utf8(comment).ok()?;
        if let Some((name, value)) = comment.split_once('=') {
            told.also(name, value);
        }
    }
    Some(())
}
