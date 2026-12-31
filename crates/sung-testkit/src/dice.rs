//! Numbers by chance for tests that try anything.

#![expect(
    clippy::indexing_slicing,
    reason = "only tests call this, with places that are there"
)]

/// Numbers that look like chance and are the same every time for one start, so that a failure can
/// be repeated (Guy Steele and others, "Fast splittable pseudorandom number generators").
#[derive(Clone, Debug)]
pub struct Dice(pub u64);

impl Dice {
    /// The next number, of all there are.
    pub fn any(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mixed = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }

    /// One of the numbers from zero to below `end`, which is not zero.
    pub fn below(&mut self, end: usize) -> usize {
        let end = u64::try_from(end.max(1)).unwrap_or(u64::MAX);
        usize::try_from(self.any() % end).unwrap_or_default()
    }

    /// One of some things, of which there is at least one.
    pub fn one<'a, T>(&mut self, of: &'a [T]) -> &'a T {
        &of[self.below(of.len())]
    }

    /// Bytes as a careless or a hostile program would leave them: a few are others, some are gone,
    /// some are there twice, or the end is missing.
    pub fn damage(&mut self, bytes: &[u8]) -> Vec<u8> {
        let mut bytes = bytes.to_vec();
        for _ in 0..=self.below(4) {
            let from = self.below(bytes.len());
            let to = from + self.below((bytes.len() - from).min(64) + 1);
            match self.below(8) {
                0 => bytes.truncate(from),
                1 => drop(bytes.drain(from..to)),
                2 => {
                    let twice = bytes[from..to].to_vec();
                    bytes.splice(to..to, twice);
                }
                _ if from < bytes.len() => {
                    let odd = [0, 1, 0x7f, 0x80, 0xff, self.any().to_le_bytes()[0]];
                    let odd = *self.one(&odd);
                    let most = bytes.len().min(from + 1 + self.below(4));
                    bytes[from..most].fill(odd);
                }
                _ => {}
            }
        }
        bytes
    }
}
