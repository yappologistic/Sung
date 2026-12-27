//! What of the library in memory is not what is in the database any more.
//!
//! The database notes it itself, in the transaction that writes it, so no change can forget to and
//! one that is taken back leaves nothing behind. To note too much costs a look at a few rows.
//! <https://www.sqlite.org/lang_createtrigger.html#temp_triggers_on_non_temp_tables>

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;

use rusqlite::Connection;

use crate::StoreError;

/// What a noted id is out of date in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Part {
    /// What is known about this song.
    Song,
    /// Whether this song is in the library.
    Member,
    /// Whether and when this song was liked.
    Liked,
    /// When this song was heard.
    Heard,
    /// The songs, the title or the picture of this playlist.
    List,
    /// The playlists that fill themselves. For this and what follows, no id is said.
    Smart,
    /// The queues that were put away.
    Sessions,
    /// The years of songs.
    Facts,
    /// The note of this name.
    Note,
    /// The stars of songs. No id is said.
    Stars,
    /// What is not to play by itself. No id is said.
    Avoided,
}

impl Part {
    const ALL: [Self; 11] = [
        Self::Song,
        Self::Member,
        Self::Liked,
        Self::Heard,
        Self::List,
        Self::Smart,
        Self::Sessions,
        Self::Facts,
        Self::Note,
        Self::Stars,
        Self::Avoided,
    ];

    /// The number it has in the database.
    fn number(self) -> u8 {
        self as u8
    }
}

/// Which tables say something about which part, and the column with the id. `''` is for all.
const NOTED: [(&str, &str, Part); 14] = [
    ("track", "id", Part::Song),
    ("liked", "track_id", Part::Liked),
    ("liked", "track_id", Part::Member),
    ("file", "track_id", Part::Member),
    ("playlist_item", "track_id", Part::Member),
    ("playlist_item", "playlist_id", Part::List),
    ("playlist", "id", Part::List),
    ("play", "track_id", Part::Heard),
    ("smart", "", Part::Smart),
    ("session", "", Part::Sessions),
    ("fact", "", Part::Facts),
    ("note", "name", Part::Note),
    ("stars", "", Part::Stars),
    ("avoided", "", Part::Avoided),
];

/// Lets a connection note what is written with it from now on. Each is noted once. That cannot be
/// left to `OR IGNORE`: inside a trigger the policy of the statement that fired it counts.
///
/// A row that `OR REPLACE` takes away fires nothing. In all of these tables the one that comes in its
/// place has the same id, and that is noted.
pub(crate) fn watch(connection: &Connection) -> Result<(), StoreError> {
    connection.pragma_update(None, "temp_store", "MEMORY")?;
    let mut sql = "CREATE TEMP TABLE stale (
        part INTEGER NOT NULL, id TEXT NOT NULL, PRIMARY KEY (part, id)) WITHOUT ROWID;"
        .to_owned();
    for (table, column, part) in NOTED {
        let part = part.number();
        for (event, rows) in [
            ("INSERT", &["new"][..]),
            ("UPDATE", &["old", "new"]),
            ("DELETE", &["old"]),
        ] {
            let _ = write!(
                sql,
                "CREATE TEMP TRIGGER stale_{table}_{part}_{event} AFTER {event} ON {table} BEGIN "
            );
            for row in rows {
                let id = if column.is_empty() {
                    "''".to_owned()
                } else {
                    format!("{row}.{column}")
                };
                let _ = write!(
                    sql,
                    "INSERT INTO stale SELECT {part}, {id} WHERE NOT EXISTS (
                         SELECT 1 FROM stale WHERE part = {part} AND id = {id}); "
                );
            }
            sql.push_str("END;");
        }
    }
    // The songs of a playlist go and come back with it.
    let member = Part::Member.number();
    let _ = write!(
        sql,
        "CREATE TEMP TRIGGER stale_deleted AFTER UPDATE OF deleted ON playlist
         WHEN old.deleted != new.deleted BEGIN
             INSERT INTO stale SELECT DISTINCT {member}, track_id FROM playlist_item
                 WHERE playlist_id = new.id AND NOT EXISTS (
                     SELECT 1 FROM stale WHERE part = {member} AND id = track_id);
         END;"
    );
    connection.execute_batch(&sql)?;
    Ok(())
}

/// What was noted since it was brought up to date the last time.
#[derive(Debug, Default)]
pub(crate) struct Stale {
    /// Nothing is known yet.
    is_all: bool,
    ids: HashMap<Part, BTreeSet<String>>,
    /// Of the noted members those that are in the library now.
    pub(crate) members: BTreeSet<String>,
}

impl Stale {
    /// For a library that was not read yet.
    pub(crate) fn all() -> Self {
        Self {
            is_all: true,
            ..Self::default()
        }
    }

    /// Reads what was noted. It stays noted until [`forget`].
    pub(crate) fn read(connection: &Connection) -> Result<Self, StoreError> {
        let mut found = Self::default();
        let mut statement = connection.prepare_cached("SELECT part, id FROM stale")?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let number: u8 = row.get(0)?;
            if let Some(part) = Part::ALL.get(usize::from(number)) {
                found.ids.entry(*part).or_default().insert(row.get(1)?);
            }
        }
        if found.is(Part::Member) {
            // There is no index of the songs in playlists by song, so all rows of all playlists
            // are looked at once, but only if neither of the others settles it.
            found.members = connection
                .prepare_cached(
                    "SELECT id FROM stale WHERE part = ?1 AND (
                         EXISTS (SELECT 1 FROM liked WHERE track_id = id)
                         OR EXISTS (SELECT 1 FROM file WHERE track_id = id AND NOT hidden)
                         OR id IN (SELECT track_id FROM playlist_item
                             JOIN playlist ON playlist.id = playlist_id
                             WHERE NOT deleted AND track_id IN (
                                 SELECT id FROM stale WHERE part = ?1)))",
                )?
                .query_map([Part::Member.number()], |row| row.get(0))?
                .collect::<Result<_, _>>()?;
        }
        Ok(found)
    }

    /// Whether anything of a part is out of date.
    pub(crate) fn is(&self, part: Part) -> bool {
        self.is_all || self.ids.contains_key(&part)
    }

    /// Whether everything is.
    pub(crate) fn is_all(&self) -> bool {
        self.is_all
    }

    /// The ids of a part that are out of date.
    pub(crate) fn ids(&self, part: Part) -> impl Iterator<Item = &str> {
        self.ids.get(&part).into_iter().flatten().map(|id| &**id)
    }

    /// Whether this id is among them.
    pub(crate) fn has(&self, part: Part, id: &str) -> bool {
        self.ids.get(&part).is_some_and(|ids| ids.contains(id))
    }
}

/// Everything is up to date.
pub(crate) fn forget(connection: &Connection) -> Result<(), StoreError> {
    connection
        .prepare_cached("DELETE FROM stale")?
        .execute([])?;
    Ok(())
}
