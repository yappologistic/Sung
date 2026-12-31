//! Reading a file piece by piece. What is not there, or would be too much, is `None`.

use std::io::{BufReader, Read, Seek};

/// The most bytes of a file that are read at once. Longer than any words in a song; pictures, which
/// may be longer, are passed over.
const MOST: usize = 4 << 20;
/// Enough for the tags of most songs without their picture.
const PIECE: usize = 8 << 10;

/// A file and the place in it.
pub(super) struct Reader<F> {
    file: BufReader<F>,
    at: u64,
    size: u64,
}

impl<F: Read + Seek> Reader<F> {
    pub(super) fn new(file: F, size: u64) -> Self {
        Self {
            file: BufReader::with_capacity(PIECE, file),
            at: 0,
            size,
        }
    }

    pub(super) fn at(&self) -> u64 {
        self.at
    }

    /// How long the file is.
    pub(super) fn size(&self) -> u64 {
        self.size
    }

    /// The next bytes, all of them.
    pub(super) fn bytes(&mut self, count: u64) -> Option<Vec<u8>> {
        let end = self.at.checked_add(count).filter(|end| *end <= self.size)?;
        let count = usize::try_from(count).ok().filter(|count| *count <= MOST)?;
        let mut bytes = vec![0; count];
        self.file.read_exact(&mut bytes).ok()?;
        self.at = end;
        Some(bytes)
    }

    /// The same for a few.
    pub(super) fn few<const N: usize>(&mut self) -> Option<[u8; N]> {
        let end = self
            .at
            .checked_add(N as u64)
            .filter(|end| *end <= self.size)?;
        let mut bytes = [0; N];
        self.file.read_exact(&mut bytes).ok()?;
        self.at = end;
        Some(bytes)
    }

    pub(super) fn go(&mut self, to: u64) -> Option<()> {
        if to > self.size {
            return None;
        }
        // What was read ahead is kept if the place is within it.
        let by = i64::try_from(i128::from(to) - i128::from(self.at)).ok()?;
        self.file.seek_relative(by).ok()?;
        self.at = to;
        Some(())
    }

    pub(super) fn skip(&mut self, count: u64) -> Option<()> {
        self.go(self.at.checked_add(count)?)
    }
}

/// Bytes that are taken from the front.
pub(super) struct Part<'a>(pub(super) &'a [u8]);

impl<'a> Part<'a> {
    pub(super) fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, left) = self.0.split_at_checked(count)?;
        self.0 = left;
        Some(taken)
    }

    /// A number whose first byte counts most.
    pub(super) fn be(&mut self, bytes: usize) -> Option<u32> {
        self.take(bytes).map(big)
    }

    /// A number of four bytes, the last of which counts most.
    pub(super) fn le(&mut self) -> Option<u32> {
        self.take(4)?.try_into().ok().map(u32::from_le_bytes)
    }
}

/// Up to four bytes as a number whose first byte counts most.
pub(super) fn big(bytes: &[u8]) -> u32 {
    bytes
        .iter()
        .fold(0, |number, byte| number << 8 | u32::from(*byte))
}
