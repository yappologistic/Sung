//! What there is to discover, as the catalogue showed it the last time.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sung_model::{Charts, Front};

use crate::{Store, StoreError, library};

/// The name of the note that holds it.
const EXPLORED: &str = "explored";

/// The first page of what there is to discover and the charts of one country.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedExplored {
    /// The page, and when it was fetched, in seconds since 1970.
    pub front: Option<(u64, Arc<Front>)>,
    /// The charts, when they were fetched, and the country they are of.
    pub charts: Option<(u64, Arc<str>, Arc<Charts>)>,
}

impl Store {
    /// Saves what there is to discover, in place of what was saved before.
    pub fn save_explored(&self, explored: &SavedExplored) {
        self.note(EXPLORED, explored);
    }

    /// What was saved of it. It is read when somebody looks, so that the start does not wait for
    /// it. Nothing if it cannot be read.
    pub fn explored(&self) -> Result<SavedExplored, StoreError> {
        let kept = library::passing_note(&self.reader.lock(), EXPLORED)?;
        Ok(kept.unwrap_or_default())
    }
}
