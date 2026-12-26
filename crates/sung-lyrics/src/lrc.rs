//! LRC, the format lyrics with times are passed around in. There is no standard, only habits;
//! <https://en.wikipedia.org/wiki/LRC_(file_format)> lists the ones handled here.

use std::time::Duration;

use sung_model::LyricLine;

/// More than any song has. A file with more is not lyrics.
const MOST_LINES: usize = 4000;
/// The same in bytes.
const MOST_BYTES: usize = 256 * 1024;
/// The most text there is in the end, in bytes. A chorus is written once with a time for each time
/// it is sung, so it may be more than the file has, but not by thousands.
const MOST_TEXT: usize = 4 * MOST_BYTES;
/// The longest that is read as a time stamp, with room for a few spaces.
const LONGEST_STAMP: usize = 16;
/// How long the last line lasts when the song's length is not known.
const LAST_LINE: Duration = Duration::from_secs(5);

/// Reads lyrics. Text with time stamps gives timed lines, sorted, and leaves out lines without
/// one. Text without any gives plain lines. Empty when there are no words at all.
///
/// `length` is the song's, for the end of the last line.
pub fn parse(text: &str, length: Option<Duration>) -> Vec<LyricLine> {
    if text.len() > MOST_BYTES {
        return Vec::new();
    }
    let text = text.trim_start_matches('\u{feff}');
    let offset = text.lines().find_map(offset).unwrap_or(0);
    let mut timed: Vec<(i64, String)> = Vec::new();
    let mut size = 0;
    for line in text.lines() {
        let (starts, words) = stamps(line);
        let words = without_word_stamps(words);
        size += starts.len() * words.len();
        if timed.len() + starts.len() > MOST_LINES || size > MOST_TEXT {
            return Vec::new();
        }
        // A positive offset means the words should come sooner.
        let starts = starts.iter().map(|start| start.saturating_sub(offset));
        timed.extend(starts.map(|start| (start.max(0), words.clone())));
    }
    if timed.is_empty() {
        return plain(text);
    }
    if timed.iter().all(|(_, words)| words.is_empty()) {
        return Vec::new();
    }
    timed.sort_by_key(|(start, _)| *start);
    // Two texts at one time are one line, such as the words and their translation.
    let mut merged: Vec<(i64, String)> = Vec::with_capacity(timed.len());
    for (start, words) in timed {
        match merged.last_mut() {
            Some((same, before)) if *same == start => {
                if !before.is_empty() && !words.is_empty() {
                    before.push('\n');
                }
                before.push_str(&words);
            }
            _ => merged.push((start, words)),
        }
    }
    let starts: Vec<Duration> = merged.iter().map(|(start, _)| millis(*start)).collect();
    let mut lines = Vec::with_capacity(merged.len());
    for (index, (start, words)) in merged.into_iter().enumerate() {
        let start = millis(start);
        let end = starts.get(index + 1).copied().unwrap_or_else(|| {
            let least = start + LAST_LINE;
            length.map_or(least, |length| length.max(least))
        });
        lines.push(LyricLine {
            start: Some(start),
            end: Some(end),
            text: words.into(),
        });
    }
    lines
}

/// Moves timed lines later by `by` milliseconds, or sooner when it is negative.
pub fn shift(lines: &mut [LyricLine], by: i64) {
    let moved = |at: Duration| {
        let at = i64::try_from(at.as_millis()).unwrap_or(i64::MAX);
        millis(at.saturating_add(by))
    };
    for line in lines {
        line.start = line.start.map(moved);
        line.end = line.end.map(moved);
    }
}

fn millis(at: i64) -> Duration {
    Duration::from_millis(u64::try_from(at).unwrap_or(0))
}

/// Plain words, one line each, with tags such as `[ar:Name]` and blank edges left out.
fn plain(text: &str) -> Vec<LyricLine> {
    let mut lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| !is_tag(line))
        .skip_while(|line| line.is_empty())
        .take(MOST_LINES)
        .collect();
    while lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }
    lines
        .into_iter()
        .map(|line| LyricLine {
            start: None,
            end: None,
            text: line.into(),
        })
        .collect()
}

/// `[key:value]` with a short lower-case key. `[Chorus]` is words.
fn is_tag(line: &str) -> bool {
    let inside = line
        .strip_prefix('[')
        .and_then(|line| line.strip_suffix(']'));
    inside
        .and_then(|inside| inside.split_once(':'))
        .is_some_and(|(key, _)| {
            (1..=6).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_lowercase() || b == b'#')
        })
}

/// The value of an `[offset:+250]` line in milliseconds.
fn offset(line: &str) -> Option<i64> {
    let inside = line.trim().strip_prefix('[')?.strip_suffix(']')?;
    let (key, value) = inside.split_once(':')?;
    let value = value.trim();
    key.trim()
        .eq_ignore_ascii_case("offset")
        .then(|| value.parse().ok())
        .flatten()
}

/// The time stamps a line begins with, in milliseconds, and the words after them.
fn stamps(line: &str) -> (Vec<i64>, &str) {
    let mut rest = line.trim();
    let mut starts = Vec::new();
    while let Some((inside, after)) = rest.strip_prefix('[').and_then(|rest| rest.split_once(']'))
        && let Some(start) = stamp(inside)
    {
        starts.push(start);
        rest = after.trim_start();
    }
    (starts, rest)
}

/// `mm:ss`, `mm:ss.x`, `mm:ss.xx` or `mm:ss.xxx`, also with a colon before the fraction.
fn stamp(text: &str) -> Option<i64> {
    let (minutes, rest) = text.trim().split_once(':')?;
    let (seconds, fraction) = rest.split_once(['.', ':']).unwrap_or((rest, ""));
    let digits = |text: &str, most: usize| -> Option<i64> {
        let fits = (1..=most).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit());
        fits.then(|| text.parse().ok()).flatten()
    };
    let seconds = digits(seconds, 2).filter(|seconds| *seconds < 60)?;
    let fraction = match fraction.len() {
        0 => 0,
        1 => digits(fraction, 1)? * 100,
        2 => digits(fraction, 2)? * 10,
        _ => digits(fraction, 3)?,
    };
    Some((digits(minutes, 3)? * 60 + seconds) * 1000 + fraction)
}

/// Some files also time every word, `<00:12.34>word`. The line is all that is shown.
fn without_word_stamps(words: &str) -> String {
    let mut kept = String::with_capacity(words.len());
    let mut rest = words;
    while let Some((before, after)) = rest.split_once('<') {
        kept.push_str(before);
        // Looked for nearby only: a text can have as many of these as it has letters.
        let end = after.bytes().take(LONGEST_STAMP).position(|b| b == b'>');
        match end.and_then(|end| Some((after.get(..end)?, after.get(end + 1..)?))) {
            Some((inside, after)) if stamp(inside).is_some() => rest = after,
            _ => {
                kept.push('<');
                rest = after;
            }
        }
    }
    kept.push_str(rest);
    // Taking a stamp out from between two spaces leaves both.
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}
