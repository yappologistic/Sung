//! The tree of boxes that an MP4 file is: each is a length, a name of four letters and what it holds
//! (ISO/IEC 14496-12).

use std::io::{Read, Seek};
use std::ops::Range;

use super::bytes::Reader;

/// The most boxes that are looked at. A song has some fifty.
const BOXES: usize = 1024;

pub(crate) struct Boxes<F> {
    file: Reader<F>,
    /// Boxes that may still be looked at.
    left: usize,
}

impl<F: Read + Seek> Boxes<F> {
    pub(crate) fn new(file: F, size: u64) -> Self {
        Self {
            file: Reader::new(file, size),
            left: BOXES,
        }
    }

    pub(crate) fn read<const N: usize>(&mut self, at: u64) -> Option<[u8; N]> {
        self.file.go(at)?;
        self.file.few()
    }

    /// All that is in a place, if it is not too much.
    pub(super) fn bytes(&mut self, place: Range<u64>) -> Option<Vec<u8>> {
        self.file.go(place.start)?;
        self.file.bytes(place.end.checked_sub(place.start)?)
    }

    pub(crate) fn number(&mut self, at: u64) -> Option<u32> {
        self.read(at).map(u32::from_be_bytes)
    }

    /// The first box in `within`, which is what follows it from then on.
    pub(super) fn next(&mut self, within: &mut Range<u64>) -> Option<([u8; 4], Range<u64>)> {
        if within.is_empty() {
            return None;
        }
        self.left = self.left.checked_sub(1)?;
        let at = within.start;
        let mut length = u64::from(self.number(at)?);
        let name = self.read(at + 4)?;
        let mut head = 8;
        if length == 1 {
            // It did not fit, and follows the name.
            length = self.read(at + 8).map(u64::from_be_bytes)?;
            head = 16;
        }
        let end = at.checked_add(length).filter(|_| length >= head)?;
        within.start = end;
        let end = end.min(within.end);
        (at + head <= end).then_some((name, at + head..end))
    }

    /// What the first box with this name in `within` holds.
    pub(crate) fn find(&mut self, mut within: Range<u64>, name: [u8; 4]) -> Option<Range<u64>> {
        loop {
            let (other, inside) = self.next(&mut within)?;
            if other == name {
                return Some(inside);
            }
        }
    }
}
