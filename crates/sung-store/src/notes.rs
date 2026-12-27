//! The small lists that are kept as one text each, and what every such text has to be.

use std::time::Duration;

use rusqlite::Connection;
use sung_model::{Collection, Folder, Track, TrackId};

use crate::follows::{FOLLOWS, SavedFollows};
use crate::library::{self, note};
use crate::mend::{Check, is};
use crate::{SavedFind, SavedListen, SavedPlayer, StoreError};

type Trims = Vec<(TrackId, f32)>;
type Marks = Vec<(TrackId, Duration)>;
type Films = Vec<(TrackId, Option<String>)>;
type Finds = Vec<(TrackId, SavedFind)>;
type Listens = Vec<SavedListen>;

/// Every note that [`note`] reads, so that one that cannot be read is found and taken out.
pub(crate) const CHECKS: [(&str, Check); 13] = [
    (library::TRIMS, is::<Trims>),
    (library::MARKS, is::<Marks>),
    (library::FILMS, is::<Films>),
    (library::FINDS, is::<Finds>),
    (library::LISTENS, is::<Listens>),
    (FOLLOWS, is::<SavedFollows>),
    (library::FOLDERS, is::<Vec<Folder>>),
    (library::RAIL, is::<Vec<Collection>>),
    (library::PLAYER, is::<SavedPlayer>),
    (library::ORDER, is::<Option<Vec<u64>>>),
    (library::CURRENT, is::<Option<u64>>),
    (library::FORGOTTEN, is::<i64>),
    (library::COUNTED, is::<i64>),
];

/// Those that nothing else needs than who keeps them.
pub(crate) struct Notes {
    pub(crate) trims: Trims,
    pub(crate) marks: Marks,
    pub(crate) films: Films,
    pub(crate) finds: Finds,
    pub(crate) listens: Listens,
    pub(crate) follows: SavedFollows,
}

impl Notes {
    pub(crate) fn read(connection: &Connection) -> Result<Self, StoreError> {
        let mut marks: Marks = note(connection, library::MARKS)?.unwrap_or_default();
        marks.retain(|(_, at)| *at <= Track::LONGEST);
        Ok(Self {
            trims: note(connection, library::TRIMS)?.unwrap_or_default(),
            marks,
            films: note(connection, library::FILMS)?.unwrap_or_default(),
            finds: note(connection, library::FINDS)?.unwrap_or_default(),
            listens: note(connection, library::LISTENS)?.unwrap_or_default(),
            follows: note(connection, FOLLOWS)?.unwrap_or_default(),
        })
    }
}
