//! Reading what a server says. Whatever is missing or strange in a row costs that row or that
//! field and nothing else.

use std::fmt::Write as _;
use std::sync::Arc;

use serde_json::Value;
use sung_model::{Album, Collection, More, PageBody, SearchResults, Track};

use crate::Answer;

/// Rows that a server is asked for at once.
pub(crate) const PAGE: usize = 100;
/// The most rows of an album or a playlist that are read.
pub(crate) const MOST: usize = 20_000;

/// A text that is not empty. Some servers send ids as numbers.
pub(crate) fn text(row: &Value, name: &str) -> Option<Arc<str>> {
    match row.get(name)? {
        Value::String(text) if !text.trim().is_empty() => Some(text.as_str().into()),
        Value::Number(number) => Some(number.to_string().into()),
        _ => None,
    }
}

pub(crate) fn number(row: &Value, name: &str) -> Option<u64> {
    let value = row.get(name)?;
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
}

/// The rows under a name. A server that knows only one may send it without a list around it.
pub(crate) fn list<'a>(from: &'a Value, name: &str) -> &'a [Value] {
    match from.get(name) {
        Some(Value::Array(rows)) => rows,
        Some(row @ Value::Object(_)) => std::slice::from_ref(row),
        _ => &[],
    }
}

/// The songs of an album, and the disc each is on, which is in the field `disc` of its row.
pub(crate) fn on_discs(
    rows: &[Value],
    disc: &str,
    track: impl Fn(&Value) -> Option<Arc<Track>>,
) -> (Arc<[Arc<Track>]>, Arc<[u16]>) {
    let songs = rows.iter().filter_map(|row| {
        let disc = number(row, disc).and_then(|disc| u16::try_from(disc).ok());
        Some((track(row)?, disc))
    });
    let (tracks, discs): (Vec<_>, Vec<_>) = songs.unzip();
    (tracks.into(), Album::on_discs(discs.into_iter()))
}

/// "1 song", "12 songs".
pub(crate) fn songs(count: Option<u64>) -> Arc<str> {
    match count {
        None => "".into(),
        Some(1) => "1 song".into(),
        Some(count) => format!("{count} songs").into(),
    }
}

/// Where a list goes on after these `rows`, which began at `from`, if there is `more`.
pub(crate) fn after(from: usize, rows: usize, more: bool) -> Option<Arc<str>> {
    (more && rows > 0).then(|| (from + rows).to_string().into())
}

/// The row that a list goes on from, as [`after`] wrote it.
pub(crate) fn start(next: Option<&str>) -> usize {
    next.and_then(|next| next.parse().ok()).unwrap_or(0)
}

pub(crate) fn search(mut found: SearchResults, next: Option<Arc<str>>) -> Answer {
    found.more = if next.is_some() {
        More::There
    } else {
        More::End
    };
    Answer {
        body: PageBody::Search(found),
        next,
    }
}

pub(crate) fn of_tracks(tracks: Vec<Arc<Track>>) -> SearchResults {
    SearchResults {
        tracks: tracks.into(),
        ..SearchResults::default()
    }
}

pub(crate) fn of_playlists(lists: Vec<Collection>) -> SearchResults {
    SearchResults {
        playlists: lists.into(),
        ..SearchResults::default()
    }
}

/// Lines with times in the usual form, or without if none has one. `None` if there are no words.
pub(crate) fn lyrics(lines: impl Iterator<Item = (Option<i64>, String)>) -> Option<String> {
    let mut out = String::new();
    for (start, line) in lines {
        if let Some(start) = start {
            let start = start.max(0);
            let (minutes, seconds) = (start / 60_000, start / 1_000 % 60);
            let millis = start % 1_000;
            // Writing into a text cannot fail.
            let _ = write!(out, "[{minutes:02}:{seconds:02}.{millis:03}]");
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    (!out.trim().is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn strange_rows_are_read_as_far_as_they_make_sense() {
        let row = json!({"id": 7, "name": " ", "size": "12", "one": {"a": 1}, "none": null});
        assert_eq!(text(&row, "id").as_deref(), Some("7"));
        assert_eq!(text(&row, "name"), None);
        assert_eq!(number(&row, "size"), Some(12));
        assert_eq!(list(&row, "one").len(), 1);
        assert!(list(&row, "none").is_empty() && list(&row, "id").is_empty());
        assert_eq!(
            (start(None), start(Some("x")), start(Some("200"))),
            (0, 0, 200)
        );
        assert_eq!(after(100, 0, true), None, "it would never end");
    }

    #[test]
    fn times_are_written_as_everybody_reads_them() {
        let line = |at: i64, words: &str| (Some(at), words.to_owned());
        let lines = [line(-5, "a"), line(61_234, "b")];
        let wanted = "[00:00.000]a\n[01:01.234]b\n";
        assert_eq!(lyrics(lines.into_iter()).as_deref(), Some(wanted));
        assert_eq!(lyrics([(None, " ".to_owned())].into_iter()), None);
    }
}
