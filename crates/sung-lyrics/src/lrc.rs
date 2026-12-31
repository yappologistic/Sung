//! LRC, the format lyrics with times are passed around in. There is no standard, only habits;
//! <https://en.wikipedia.org/wiki/LRC_(file_format)> lists the ones handled here.

use std::time::Duration;

use sung_model::{Beat, LyricLine};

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

/// A line with times in milliseconds: its own, and those of its words.
#[derive(Clone)]
struct Timed {
    start: i64,
    words: String,
    beats: Vec<Word>,
}

/// A word with a time in milliseconds.
#[derive(Clone, Copy)]
struct Word {
    start: i64,
    /// When it is over, where a time stands behind it with no word of its own.
    stop: Option<i64>,
    /// Where it ends in the line, in bytes.
    end: usize,
}

impl Word {
    /// The same with every time as `moved` has it.
    fn moved(self, moved: impl Fn(i64) -> i64) -> Self {
        Self {
            start: moved(self.start),
            stop: self.stop.map(moved),
            ..self
        }
    }
}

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
    let mut timed: Vec<Timed> = Vec::new();
    let mut size = 0;
    for line in text.lines() {
        let (starts, words) = stamps(line);
        let first = starts.first().copied().unwrap_or_default();
        let (words, beats) = word_stamps(words, first);
        size += starts.len() * words.len();
        if timed.len() + starts.len() > MOST_LINES || size > MOST_TEXT {
            return Vec::new();
        }
        // A positive offset means the words should come sooner.
        timed.extend(starts.iter().map(|start| {
            // The words have the times of the first time the line is sung.
            let moved = |at: i64| at.saturating_add(start - first).saturating_sub(offset);
            Timed {
                start: start.saturating_sub(offset).max(0),
                words: words.clone(),
                beats: beats.iter().map(|word| word.moved(moved)).collect(),
            }
        }));
    }
    if timed.is_empty() {
        return plain(text);
    }
    if timed.iter().all(|line| line.words.is_empty()) {
        return Vec::new();
    }
    timed.sort_by_key(|line| line.start);
    // Two texts at one time are one line, such as the words and their translation.
    let mut merged: Vec<Timed> = Vec::with_capacity(timed.len());
    for line in timed {
        match merged.last_mut() {
            Some(before) if before.start == line.start && !before.words.is_empty() => {
                if !line.words.is_empty() {
                    before.words.push('\n');
                    before.words.push_str(&line.words);
                }
            }
            Some(before) if before.start == line.start => *before = line,
            _ => merged.push(line),
        }
    }
    let starts: Vec<Duration> = merged.iter().map(|line| millis(line.start)).collect();
    let mut lines = Vec::with_capacity(merged.len());
    for (index, line) in merged.into_iter().enumerate() {
        let start = millis(line.start);
        let end = starts.get(index + 1).copied().unwrap_or_else(|| {
            let least = start + LAST_LINE;
            length.map_or(least, |length| length.max(least))
        });
        lines.push(LyricLine {
            start: Some(start),
            end: Some(end),
            text: line.words.into(),
            beats: line
                .beats
                .iter()
                .map(|word| Beat {
                    start: millis(word.start),
                    stop: word.stop.map(millis),
                    end: word.end,
                })
                .collect(),
            latin: None,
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
        let beats = line.beats.iter().map(|beat| Beat {
            start: moved(beat.start),
            stop: beat.stop.map(moved),
            ..*beat
        });
        line.beats = beats.collect();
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
            text: line.into(),
            ..LyricLine::default()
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

/// Some files also time every word, `<00:12.34>word`, as the format's "enhanced" form has it, and
/// some do so in the brackets that lines have. Returns the line without the stamps, and for each
/// word when it is sung and where it ends. What stands before the first stamp is sung from `start`,
/// and a stamp with no word behind it says when the one before is over. Times that go backwards are
/// of no use, and neither is one for the whole line.
fn word_stamps(words: &str, start: i64) -> (String, Vec<Word>) {
    let mut kept = String::with_capacity(words.len());
    let mut beats: Vec<Word> = Vec::new();
    let (mut rest, mut at) = (words, start);
    let mut is_timed = false;
    while let Some(open) = rest.find(['<', '[']) {
        let (before, tail) = rest.split_at(open);
        let mut inside = tail.chars();
        let opens = inside.next().unwrap_or_default();
        let after = inside.as_str();
        let closes = if opens == '<' { b'>' } else { b']' };
        // Looked for nearby only: a text can have as many of these as it has letters.
        let end = after.bytes().take(LONGEST_STAMP).position(|b| b == closes);
        let inside = end.and_then(|end| Some((stamp(after.get(..end)?)?, after.get(end + 1..)?)));
        push(&mut kept, before);
        if let Some((next, after)) = inside {
            end_beat(&mut beats, at, &kept);
            (rest, at, is_timed) = (after, next, true);
        } else {
            kept.push(opens);
            rest = after;
        }
    }
    push(&mut kept, rest);
    end_beat(&mut beats, at, &kept);
    kept.truncate(kept.trim_end().len());
    if let Some(word) = beats.last_mut() {
        word.end = kept.len();
    }
    let is_forward = beats.is_sorted_by_key(|word| word.start);
    // One word that says when it is over is as good as two.
    let says_little = match &*beats {
        [] => true,
        [word] => word.stop.is_none() || kept.contains(' '),
        _ => false,
    };
    if !is_timed || !is_forward || says_little {
        beats.clear();
    }
    (kept, beats)
}

/// Adds words with one space where there were several. Taking a stamp out from between two leaves
/// both.
fn push(kept: &mut String, words: &str) {
    for letter in words.chars() {
        if !letter.is_whitespace() {
            kept.push(letter);
        } else if !kept.is_empty() && !kept.ends_with(' ') {
            kept.push(' ');
        }
    }
}

/// Notes what was added since the last word as one, if that is anything. If it is not, the last
/// word was over `at` that time.
fn end_beat(beats: &mut Vec<Word>, at: i64, kept: &str) {
    let from = beats.last().map_or(0, |word| word.end);
    let is_word = kept
        .get(from..)
        .is_some_and(|words| !words.trim().is_empty());
    if is_word {
        beats.push(Word {
            start: at,
            stop: None,
            end: kept.len(),
        });
    } else if let Some(word) = beats.last_mut().filter(|word| word.start < at) {
        word.stop.get_or_insert(at);
    }
}
