//! Small things that are remembered of some songs.

use std::collections::VecDeque;

use sung_model::TrackId;

/// One value for each of at most so many songs, the one changed longest ago first. It is searched
/// from end to end, which for the few thousand it may hold takes some microseconds.
#[derive(Debug)]
pub(crate) struct Kept<T> {
    rows: VecDeque<(TrackId, T)>,
    most: usize,
}

impl<T: Clone> Kept<T> {
    /// Takes over what was saved. The oldest are left out if there are too many.
    pub(crate) fn new(rows: Vec<(TrackId, T)>, most: usize) -> Self {
        let mut kept = Self {
            rows: rows.into(),
            most,
        };
        kept.shrink();
        kept
    }

    pub(crate) fn get(&self, id: &TrackId) -> Option<&T> {
        let row = self.rows.iter().find(|(other, _)| other == id);
        row.map(|(_, value)| value)
    }

    /// Remembers a value, or forgets the song. Returns whether anything changed.
    pub(crate) fn put(&mut self, id: &TrackId, value: Option<T>) -> bool {
        let before = self.rows.len();
        self.rows.retain(|(other, _)| other != id);
        let had = self.rows.len() != before;
        let has = value.is_some();
        if let Some(value) = value {
            self.rows.push_back((id.clone(), value));
            self.shrink();
        }
        had || has
    }

    fn shrink(&mut self) {
        let extra = self.rows.len().saturating_sub(self.most);
        self.rows.drain(..extra);
    }

    /// All of it, to be saved.
    pub(crate) fn rows(&self) -> Vec<(TrackId, T)> {
        self.rows.iter().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::random::Random;

    /// Random changes, compared with a map that forgets nothing: what is kept is right, never
    /// more than allowed, and the song changed last is always among it.
    #[test]
    fn it_keeps_the_latest_and_no_more() {
        for seed in 0..200 {
            let mut dice = Random::seeded(seed);
            let most = 1 + dice.below(6);
            let mut kept = Kept::new(Vec::new(), most);
            let mut all = HashMap::new();
            for step in 0..60 {
                let id = TrackId(format!("{}", dice.below(10)).into());
                let value = (dice.below(4) > 0).then_some(step);
                kept.put(&id, value);
                all.insert(id.clone(), value);
                assert_eq!(kept.get(&id).copied(), value);
                assert!(kept.rows().len() <= most);
                for (id, value) in kept.rows() {
                    assert_eq!(all.get(&id), Some(&Some(value)));
                }
                let again = Kept::new(kept.rows(), most);
                assert_eq!(again.rows(), kept.rows());
            }
        }
    }
}
