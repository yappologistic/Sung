//! What the columns of a list of songs say beyond the songs.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use rusqlite::types::ValueRef;
use rusqlite::{Connection, Row};
use sung_model::{Known, Table, TrackId};

use crate::StoreError;

/// Every song in the library and what is known about it. A file that was there before arrivals were
/// noted came when it was last changed, which its stamp begins with in seconds.
const KNOWN: &str = "SELECT own.id, fact.year, coalesce(file.genre, fact.tags ->> '$.genre'),
        min(coalesce(arrived.at, CAST(file.stamp AS INTEGER) * 1000, liked.at),
            coalesce(liked.at, arrived.at)),
        CAST(file.stamp AS INTEGER) * 1000, coalesce(stars.stars, 0)
    FROM (SELECT track_id AS id FROM liked UNION SELECT track_id FROM file WHERE NOT hidden
          UNION SELECT track_id FROM playlist_item UNION SELECT track_id FROM play
          UNION SELECT track_id FROM stars) AS own
    LEFT JOIN fact ON fact.track_id = own.id
    LEFT JOIN file ON file.track_id = own.id
    LEFT JOIN liked ON liked.track_id = own.id
    LEFT JOIN arrived ON arrived.track_id = own.id
    LEFT JOIN stars ON stars.track_id = own.id";

/// Likes that were copied from elsewhere without their time are numbered from 0. No song came
/// before the year 2000.
const FIRST: i64 = 946_684_800_000;

pub(crate) fn read(connection: &Connection) -> Result<Table, StoreError> {
    let mut known: HashMap<TrackId, Known> = HashMap::new();
    let mut genres: HashSet<Arc<str>> = HashSet::new();
    let mut statement = connection.prepare_cached(KNOWN)?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let time = |at: usize| -> Result<Option<i64>, StoreError> {
            let at: Option<i64> = row.get(at)?;
            Ok(at.filter(|at| *at >= FIRST))
        };
        let added = time(3)?.or(time(4)?);
        known.insert(
            id(row)?,
            Known {
                year: row.get(1)?,
                genre: genre(row, &mut genres)?,
                added: added.map(i64::cast_unsigned),
                stars: row.get(5)?,
                ..Known::default()
            },
        );
    }
    let mut statement = connection
        .prepare_cached("SELECT track_id, count(*), max(at) FROM play GROUP BY track_id")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let song = known.entry(id(row)?).or_default();
        song.plays = row.get(1)?;
        song.heard = Some(row.get::<_, i64>(2)?.max(0).cast_unsigned());
    }
    Ok(Table::new(known))
}

fn id(row: &Row<'_>) -> Result<TrackId, StoreError> {
    let id = row.get_ref(0)?.as_str().map_err(rusqlite::Error::from)?;
    Ok(TrackId(id.into()))
}

/// The genre in a row. A hundred thousand songs have a few hundred between them, so each is there
/// once.
fn genre(row: &Row<'_>, all: &mut HashSet<Arc<str>>) -> Result<Option<Arc<str>>, StoreError> {
    let name = match row.get_ref(2)? {
        ValueRef::Null => return Ok(None),
        name => name.as_str().map_err(rusqlite::Error::from)?,
    };
    if let Some(known) = all.get(name) {
        return Ok(Some(Arc::clone(known)));
    }
    let name: Arc<str> = name.into();
    all.insert(Arc::clone(&name));
    Ok(Some(name))
}
