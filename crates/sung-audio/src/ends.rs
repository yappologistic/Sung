//! Where the sound in an MP4 file ends.
//!
//! AAC comes in packets of 1024 frames, and the last one is filled up. The file says how long the
//! sound is without that. `FFmpeg` 6.1 plays the filling too, which is a gap of up to 21 ms before
//! the next song, so it is told where to stop. Newer versions stop there by themselves.
//!
//! Read here are, in the first track of sound, the length of the track (`mdhd`)
//! and how much of its beginning is left out (`elst`).

use std::fs::File;
use std::io::{Read, Seek};
use std::ops::Range;
use std::path::Path;
use std::time::Duration;

use crate::about::Boxes;

/// How long the sound in this file is, if it is an MP4 file that says so.
pub(crate) fn length(path: &Path) -> Option<Duration> {
    let file = File::open(path).ok()?;
    let whole = 0..file.metadata().ok()?.len();
    let mut boxes = Boxes::new(file, whole.end);
    let start: [u8; 8] = boxes.read(0)?;
    if !start.ends_with(b"ftyp") {
        return None;
    }
    let movie = boxes.find(whole, *b"moov")?;
    let mut tracks = movie;
    loop {
        let track = boxes.find(tracks.clone(), *b"trak")?;
        tracks.start = track.end;
        if boxes.is_sound(track.clone())? {
            return boxes.told(track);
        }
    }
}

impl<F: Read + Seek> Boxes<F> {
    /// Whether a track is one of sound, and not a picture or a list of chapters.
    pub(crate) fn is_sound(&mut self, track: Range<u64>) -> Option<bool> {
        let media = self.find(track, *b"mdia")?;
        let kind = self.find(media, *b"hdlr")?.start + 8;
        Some(self.read(kind)? == *b"soun")
    }

    /// The length that a track says it has.
    pub(crate) fn told(&mut self, track: Range<u64>) -> Option<Duration> {
        let media = self.find(track.clone(), *b"mdia")?;
        let edits = self.find(track, *b"edts")?;
        let edits = self.find(edits, *b"elst")?.start;
        let head = self.find(media, *b"mdhd")?.start;
        // Version 0 and one edit, or it is no plain song.
        let plain = self.number(edits)? == 0 && self.number(edits + 4)? == 1;
        if !plain || self.number(head)? != 0 {
            return None;
        }
        // A beginning below zero is a pause before the sound.
        let skipped = i32::try_from(self.number(edits + 12)?).ok()?;
        let rate = self.number(head + 12).filter(|rate| *rate > 0)?;
        let units = self
            .number(head + 16)?
            .checked_sub(skipped.unsigned_abs())?;
        (units > 0).then(|| Duration::from_secs_f64(f64::from(units) / f64::from(rate)))
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    fn boxed(name: [u8; 4], inside: &[u8]) -> Vec<u8> {
        let length = u32::try_from(inside.len() + 8).unwrap();
        [&length.to_be_bytes()[..], &name, inside].concat()
    }

    fn numbers(numbers: &[u32]) -> Vec<u8> {
        numbers.iter().copied().flat_map(u32::to_be_bytes).collect()
    }

    fn track(kind: [u8; 4], units: u32, skipped: u32) -> Vec<u8> {
        let media = [
            boxed(*b"mdhd", &numbers(&[0, 0, 0, 44_100, units, 0])),
            boxed(*b"hdlr", &[&numbers(&[0, 0])[..], &kind].concat()),
        ];
        let edits = boxed(*b"elst", &numbers(&[0, 1, 2_000, skipped, 1 << 16]));
        let inside = [boxed(*b"edts", &edits), boxed(*b"mdia", &media.concat())];
        boxed(*b"trak", &inside.concat())
    }

    /// Whether it is a track of sound, and how long it says it is.
    fn told(track: &[u8]) -> (Option<bool>, Option<Duration>) {
        let mut boxes = Boxes::new(Cursor::new(track), track.len() as u64);
        let Some(inside) = boxes.find(0..track.len() as u64, *b"trak") else {
            return (None, None);
        };
        (boxes.is_sound(inside.clone()), boxes.told(inside))
    }

    #[test]
    fn the_length_leaves_out_what_is_skipped() {
        let two = Some(Duration::from_secs(2));
        assert_eq!(told(&track(*b"soun", 89_224, 1_024)), (Some(true), two));
        assert_eq!(told(&track(*b"vide", 89_224, 1_024)).0, Some(false));
        // Nothing, less than is skipped, and a pause before it.
        assert_eq!(told(&track(*b"soun", 0, 0)).1, None);
        assert_eq!(told(&track(*b"soun", 1_000, 1_024)).1, None);
        assert_eq!(told(&track(*b"soun", 89_224, u32::MAX)).1, None);
    }

    /// Whatever a damaged file says, looking ends.
    #[test]
    fn a_damaged_file_ends_the_search() {
        let whole = track(*b"soun", 89_224, 1_024);
        for at in 0..whole.len() {
            for wrong in [0, 1, 7, 0x7f, 0xff] {
                let mut broken = whole.clone();
                broken[at] = wrong;
                told(&broken);
            }
            told(&whole[..at]);
        }
        // A box of no length goes on for ever.
        assert_eq!(told(&[0; 64]), (None, None));
    }
}
