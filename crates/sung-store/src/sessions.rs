//! Queues that were put away.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sung_language::tr;
use sung_model::{Origin, Queue, QueueItem, Session, Track, TrackId};

use crate::playlists::{short, time};
use crate::{SavedPlayer, SavedSession, StoreError, millis, tracks};

/// What is kept of a session, beside its name.
#[derive(Serialize, Deserialize)]
pub(crate) struct Body {
    rows: Vec<Row>,
    /// The index of the current one.
    current: Option<usize>,
    player: SavedPlayer,
    speed: u16,
    autoplay: bool,
}

#[derive(Serialize, Deserialize)]
struct Row {
    track: TrackId,
    key: u64,
    origin: Origin,
}

/// Puts a queue away, as a new session or in place of the one with this id.
pub(crate) fn save(
    connection: &Connection,
    replaces: Option<u64>,
    name: Option<&str>,
    session: &SavedSession,
) -> Result<(), StoreError> {
    let queue = around_current(&session.queue);
    for item in &*queue.items {
        tracks::put(connection, &item.track)?;
    }
    let body = serde_json::to_string(&Body {
        rows: queue
            .items
            .iter()
            .map(|item| Row {
                track: item.track.id.clone(),
                key: item.key,
                origin: item.origin,
            })
            .collect(),
        current: queue.current,
        player: session.player.clone(),
        speed: session.speed,
        autoplay: session.autoplay,
    })?;
    // The one saved last is the first in the list, also after the clock was set back.
    let now = "max(?1, coalesce((SELECT max(at) + 1 FROM session), 0))";
    let at = millis(SystemTime::now());
    if let Some(id) = replaces {
        connection.execute(
            &format!("UPDATE session SET at = {now}, body = ?2 WHERE id = ?3"),
            params![at, body, id.cast_signed()],
        )?;
        return Ok(());
    }
    let Some(name) = name.and_then(|name| short(name, Session::NAME)) else {
        return Ok(());
    };
    if all(connection)?.len() >= Session::MOST {
        return Err(StoreError::Full(tr!(
            "There can be at most 20 saved queues."
        )));
    }
    connection.execute(
        &format!("INSERT INTO session (at, body, name) VALUES ({now}, ?2, ?3)"),
        params![at, body, name],
    )?;
    Ok(())
}

/// The part of a queue that is kept: all of it, or [`Session::SONGS`] around the current song,
/// a tenth of them before it.
fn around_current(queue: &Queue) -> Queue {
    let current = queue.current.unwrap_or(0);
    let last_start = queue.items.len().saturating_sub(Session::SONGS);
    let start = current.saturating_sub(Session::SONGS / 10).min(last_start);
    Queue {
        items: queue
            .items
            .iter()
            .skip(start)
            .take(Session::SONGS)
            .cloned()
            .collect(),
        current: queue.current.map(|current| current - start),
    }
}

pub(crate) fn rename(connection: &Connection, id: u64, name: &str) -> Result<(), StoreError> {
    if let Some(name) = short(name, Session::NAME) {
        connection.execute(
            "UPDATE session SET name = ?2 WHERE id = ?1",
            params![id.cast_signed(), name],
        )?;
    }
    Ok(())
}

pub(crate) fn delete(connection: &Connection, id: u64) -> Result<(), StoreError> {
    connection.execute("DELETE FROM session WHERE id = ?1", [id.cast_signed()])?;
    Ok(())
}

/// Takes a session out again. It stays there.
pub(crate) fn read(connection: &Connection, id: u64) -> Result<Option<SavedSession>, StoreError> {
    let body: Option<String> = connection
        .query_row(
            "SELECT body FROM session WHERE id = ?1",
            [id.cast_signed()],
            |row| row.get(0),
        )
        .optional()?;
    let Some(body) = body else {
        return Ok(None);
    };
    let body: Body = serde_json::from_str(&body)?;
    let current = body
        .current
        .and_then(|index| body.rows.get(index)?.key.into());
    let mut items = Vec::with_capacity(body.rows.len());
    for row in body.rows {
        if let Some(track) = tracks::get(connection, &row.track.0)? {
            items.push(QueueItem {
                key: row.key,
                track,
                origin: row.origin,
            });
        }
    }
    Ok(Some(SavedSession {
        queue: Queue {
            current: current.and_then(|key: u64| items.iter().position(|item| item.key == key)),
            items: items.into(),
        },
        player: body.player,
        speed: body.speed,
        autoplay: body.autoplay,
    }))
}

/// All of them, the one saved last first.
pub(crate) fn all(connection: &Connection) -> Result<Vec<Session>, StoreError> {
    type Row = (i64, String, i64, u32, Option<String>, Option<String>);
    // Only the current song is read, not the whole queue.
    let rows = connection
        .prepare_cached(
            "SELECT session.id, name, at, json_array_length(session.body, '$.rows'), track.body,
                 json_extract(session.body, '$.player.position')
             FROM session LEFT JOIN track ON track.id =
                 json_extract(session.body, '$.rows[' ||
                     json_extract(session.body, '$.current') || '].track')
             ORDER BY at DESC",
        )?
        .query_map([], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
            ))
        })?
        .collect::<Result<Vec<Row>, _>>()?;
    rows.into_iter()
        .map(|(id, name, at, songs, track, position)| {
            let track: Option<Track> = track.map(|body| serde_json::from_str(&body)).transpose()?;
            let position: Option<Duration> =
                position.map(|at| serde_json::from_str(&at)).transpose()?;
            Ok(Session {
                id: id.cast_unsigned(),
                name: name.into(),
                songs: usize::try_from(songs).unwrap_or_default(),
                track: track.map(Arc::new),
                at: position.unwrap_or_default(),
                saved: time(at),
            })
        })
        .collect()
}
