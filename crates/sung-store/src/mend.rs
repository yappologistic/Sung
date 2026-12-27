//! Taking out what cannot be read, so that one bad value does not close the whole library.
//!
//! Nothing here runs at a normal start: looking at every row would cost time each time for what
//! hardly ever happens. It runs when reading the library failed.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use rusqlite::types::Value;
use rusqlite::{Connection, ErrorCode, OptionalExtension as _};
use serde::de::DeserializeOwned;
use sung_model::{Collection, Origin, Rules, Tags, Track, Unwanted};

use crate::{StoreError, notes, schema, sessions};

/// Whether a text can be read as what it should be.
pub(crate) type Check = fn(&str) -> bool;

/// The columns that hold JSON, by table, and what it has to be.
const JSON: [(&str, &str, Check); 9] = [
    ("avoided", "body", is::<Unwanted>),
    ("track", "body", is::<Track>),
    ("recent", "body", is::<Collection>),
    ("pin", "body", is::<Collection>),
    ("smart", "rules", is::<Rules>),
    ("queue_item", "origin", is::<Origin>),
    ("session", "body", is::<sessions::Body>),
    ("version", "tracks", is::<Vec<String>>),
    ("fact", "tags", is::<Tags>),
];

pub(crate) fn is<T: DeserializeOwned>(text: &str) -> bool {
    serde_json::from_str::<T>(text).is_ok()
}

/// Keeps a copy of the library as it is and takes out every row with a value that is not what its
/// column holds. Returns where the copy is and how many rows went.
pub(crate) fn mend(connection: &Connection, path: &Path) -> Result<(PathBuf, usize), StoreError> {
    let copy = schema::beside(path);
    // A copy of the file alone would be without what is still in the log.
    let done = connection
        .execute("VACUUM INTO ?1", [copy.to_string_lossy()])
        .map_err(StoreError::from)
        .and_then(|_| take_out(connection));
    match done {
        Ok(gone) => Ok((copy, gone)),
        Err(error) => {
            // The library is still as it was. Half a copy would pass for a whole one.
            let _ = std::fs::remove_file(&copy);
            Err(error)
        }
    }
}

/// Deletes the rows with a value that is not what its column holds, and says how many.
fn take_out(connection: &Connection) -> Result<usize, StoreError> {
    let change = connection.unchecked_transaction()?;
    let mut gone = 0;
    let columns: Vec<(String, String, String, bool)> = change
        .prepare(
            "SELECT m.name, c.name, lower(c.type), NOT (c.\"notnull\" OR c.pk) FROM sqlite_master m, pragma_table_info(m.name) c
             WHERE m.type = 'table' AND m.name NOT LIKE 'sqlite_%'",
        )?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))?
        .collect::<Result<_, _>>()?;
    for (table, column, kind, may_miss) in columns {
        let bad = format!("WHERE typeof({column}) NOT IN (?1, 'null')");
        if may_miss {
            // The row is good without it, such as a playlist without its picture.
            change.execute(&format!("UPDATE {table} SET {column} = NULL {bad}"), [kind])?;
        } else {
            gone += change.execute(&format!("DELETE FROM {table} {bad}"), [kind])?;
        }
    }
    for (table, column, is_good) in JSON {
        // Only the bad ones are kept while it looks, not the whole table.
        let mut bad = HashSet::new();
        let mut all = change.prepare(&format!("SELECT {column} FROM {table}"))?;
        let mut rows = all.query([])?;
        while let Some(row) = rows.next()? {
            let value: String = row.get(0)?;
            if !is_good(&value) {
                bad.insert(value);
            }
        }
        let mut delete = change.prepare(&format!("DELETE FROM {table} WHERE {column} = ?1"))?;
        for value in bad {
            gone += delete.execute([value])?;
        }
    }
    for (name, is_good) in notes::CHECKS {
        let kept = change
            .query_row("SELECT value FROM note WHERE name = ?1", [name], |row| {
                row.get::<_, String>(0)
            })
            .optional()?;
        if kept.is_some_and(|text| !is_good(&text)) {
            gone += change.execute("DELETE FROM note WHERE name = ?1", [name])?;
        }
    }
    change.commit()?;
    Ok(gone)
}

/// Copies the rows of a damaged library into an empty one, as far as they can be read. Returns how
/// many there were. A bad page of the file ends the way through a table, so it is gone through from
/// both ends: only what is on that page is missing. It is an error if the empty one cannot be
/// written, such as for want of room.
pub(crate) fn rescue(connection: &Connection, from: &Path) -> Result<usize, StoreError> {
    let Ok(old) = schema::reader(from) else {
        return Ok(0);
    };
    // SQLite reads nothing at all if one line of what is in the file makes no sense, unless it is
    // told that somebody is about to repair that. https://www.sqlite.org/pragma.html#pragma_writable_schema
    let _ = old.pragma_update(None, "writable_schema", true);
    let change = connection.unchecked_transaction()?;
    let tables: Vec<String> = change
        .prepare(
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
        )?
        .query_map([], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    let mut saved = 0;
    for table in tables {
        // Whatever cannot be read of the names of its columns is what was damaged. A name may also
        // be another one now, which is no reason to give up the rest.
        let there = columns(&old, &table).unwrap_or_default();
        let mut columns = columns(&change, &table)?;
        columns.retain(|(name, _)| {
            there
                .iter()
                .any(|(other, _)| other.eq_ignore_ascii_case(name))
        });
        if columns.iter().any(|(_, is_key)| *is_key) {
            for way in ["", "DESC"] {
                saved += copy(&old, &change, &table, &columns, way)?;
            }
        }
    }
    change.commit()?;
    Ok(saved)
}

/// The columns a table has, and whether each is part of its key.
fn columns(of: &Connection, table: &str) -> Result<Vec<(String, bool)>, rusqlite::Error> {
    // The old one may be from before a column or a table was added.
    of.prepare("SELECT name, pk FROM pragma_table_info(?1)")?
        .query_map([table], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect()
}

/// Copies the rows of a table from one end until one cannot be read, and says how many are new.
fn copy(
    old: &Connection,
    new: &Connection,
    table: &str,
    columns: &[(String, bool)],
    way: &str,
) -> Result<usize, StoreError> {
    let list = |all: Vec<&str>, by: &str| all.join(by);
    let names = list(columns.iter().map(|(name, _)| &**name).collect(), ", ");
    let places = list(columns.iter().map(|_| "?").collect(), ", ");
    let order: Vec<String> = columns
        .iter()
        .filter(|(_, is_key)| *is_key)
        .map(|(name, _)| format!("{name} {way}"))
        .collect();
    let read = old.prepare(&format!(
        "SELECT {names} FROM {table} ORDER BY {}",
        order.join(", ")
    ));
    let Ok(mut read) = read else {
        return Ok(0);
    };
    let mut write = new.prepare(&format!(
        "INSERT OR IGNORE INTO {table} ({names}) VALUES ({places})"
    ))?;
    let Ok(mut rows) = read.query([]) else {
        return Ok(0);
    };
    let mut saved = 0;
    while let Ok(Some(row)) = rows.next() {
        let values = (0..columns.len()).map(|at| row.get(at));
        let Ok(values) = values.collect::<Result<Vec<Value>, _>>() else {
            break;
        };
        match write.execute(rusqlite::params_from_iter(values)) {
            Ok(rows) => saved += rows,
            // A value its column cannot have costs its own row.
            Err(error) if is_value(&error) => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(saved)
}

/// Whether a row was refused for what is in it, and not because nothing can be written.
fn is_value(error: &rusqlite::Error) -> bool {
    matches!(
        error.sqlite_error_code(),
        Some(ErrorCode::ConstraintViolation | ErrorCode::TypeMismatch)
    )
}
