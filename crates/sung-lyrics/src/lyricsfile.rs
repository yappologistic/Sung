//! The form in which lrclib.net has words with a time for each of them, the "Lyricsfile" of
//! <https://lrclib.net/docs>. A small part of YAML is all it uses: names with numbers and with
//! texts in one line.
//!
//! It is written anew as LRC here, so that everything that reads or keeps words needs one form
//! only.

use std::fmt::Write as _;

/// A pause as long as this has an empty line of its own, in milliseconds, as such a file has it.
const PAUSE: i64 = 5_000;
/// The largest file that is read, in bytes, and the most lines and the most words in one: far more
/// than any song has.
const LARGEST: usize = 1 << 20;
const MOST_LINES: usize = 4_000;
const MOST_WORDS: usize = 1_000;
/// The latest time an LRC file can name.
const LATEST: i64 = 1_000 * 60_000 - 1;

/// Something with a time: a line or a word.
#[derive(Default)]
struct Sung {
    text: String,
    start: Option<i64>,
    end: Option<i64>,
}

/// A line and its words.
#[derive(Default)]
struct Line {
    whole: Sung,
    words: Vec<Sung>,
}

/// The words with their times as LRC. `None` if there are none, or if this cannot be read.
pub(crate) fn as_lrc(file: &str) -> Option<String> {
    if file.len() > LARGEST {
        return None;
    }
    let lines = read(file)?;
    if lines.iter().all(|line| line.words.is_empty()) {
        return None;
    }
    let mut lrc = String::with_capacity(file.len());
    let mut over: Option<i64> = None;
    for line in &lines {
        let start = line.whole.start?;
        if let Some(over) = over.filter(|over| start.saturating_sub(*over) >= PAUSE) {
            stamp(&mut lrc, '[', over);
            lrc.push('\n');
        }
        stamp(&mut lrc, '[', start);
        // Times for words that are not those of the line are of no use.
        if is_same(line) {
            let mut end = None;
            for word in &line.words {
                let start = word.start?;
                // Without a word behind it a time says when the one before is over.
                if let Some(end) = end.filter(|end| *end < start) {
                    stamp(&mut lrc, '<', end);
                }
                stamp(&mut lrc, '<', start);
                push(&mut lrc, &word.text);
                end = word.end;
            }
            if let Some(end) = end.or(line.whole.end) {
                stamp(&mut lrc, '<', end);
            }
        } else {
            push(&mut lrc, &line.whole.text);
        }
        lrc.push('\n');
        over = line.whole.end;
    }
    if let Some(over) = over {
        stamp(&mut lrc, '[', over);
        lrc.push('\n');
    }
    Some(lrc)
}

/// Whether the words of a line together are what it says.
fn is_same(line: &Line) -> bool {
    let letters = |text: &str| -> String { text.split_whitespace().collect() };
    let words: String = line.words.iter().map(|word| letters(&word.text)).collect();
    !words.is_empty() && words == letters(&line.whole.text)
}

fn stamp(lrc: &mut String, opens: char, at: i64) {
    let at = at.clamp(0, LATEST);
    let (minutes, seconds, rest) = (at / 60_000, at / 1000 % 60, at % 1000);
    let closes = if opens == '<' { '>' } else { ']' };
    let _ = write!(lrc, "{opens}{minutes:02}:{seconds:02}.{rest:03}{closes}");
}

/// Adds a text, which stays in its line.
fn push(lrc: &mut String, text: &str) {
    lrc.extend(text.chars().map(|letter| match letter {
        '\n' | '\r' => ' ',
        other => other,
    }));
}

/// The lines of such a file. `None` if something in them is not what is known of the form.
fn read(file: &str) -> Option<Vec<Line>> {
    let mut lines: Vec<Line> = Vec::new();
    let mut rows = file.lines();
    rows.find(|row| row.trim_end() == "lines:")?;
    // How far in the lines stand. What stands farther in belongs to a word.
    let mut edge = None;
    for row in rows {
        let inside = row.trim_start();
        if inside.is_empty() || inside.starts_with('#') {
            continue;
        }
        let mut far = row.len() - inside.len();
        let (is_new, field) = match inside.strip_prefix("- ") {
            Some(field) => (true, field),
            None => (false, inside),
        };
        if far == 0 && !is_new {
            // What comes after the lines.
            break;
        }
        far += if is_new { 2 } else { 0 };
        let edge = *edge.get_or_insert(far);
        let is_word = far > edge;
        if is_new && is_word {
            lines.last_mut()?.words.push(Sung::default());
        } else if is_new {
            lines.push(Line::default());
        }
        if lines.len() > MOST_LINES {
            return None;
        }
        let line = lines.last_mut()?;
        if line.words.len() > MOST_WORDS {
            return None;
        }
        let at = if is_word {
            line.words.last_mut()?
        } else {
            &mut line.whole
        };
        let (name, value) = field.split_once(':')?;
        match name {
            "text" => at.text = text(value.trim())?,
            "start_ms" => at.start = Some(value.trim().parse().ok()?),
            "end_ms" => at.end = value.trim().parse().ok(),
            // Later versions may say more.
            _ => {}
        }
    }
    Some(lines)
}

/// A text as YAML writes it in one line.
fn text(value: &str) -> Option<String> {
    let quoted = |mark: char| value.strip_prefix(mark)?.strip_suffix(mark);
    match value.chars().next() {
        None | Some('~') => Some(String::new()),
        Some('\'') => Some(quoted('\'')?.replace("''", "'")),
        // The letters that need it are written as JSON has them.
        Some('"') => serde_json::from_str(value).ok(),
        // A text of several lines, or something of which nobody here has heard.
        Some('|' | '>' | '&' | '*' | '!') => None,
        Some(_) => Some(value.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    const FILE: &str = r#"version: '1.0'
metadata:
  title: 'lines:'
  duration_ms: 200000
lines:
- text: Don't let go
  start_ms: 4680
  end_ms: 9160
  words:
  - text: 'Don''t '
    start_ms: 4680
  - text: 'let '
    start_ms: 5554
    end_ms: 5700
  - text: "go"
    start_ms: 6083
- text: '- a: b'
  start_ms: 20000
  end_ms: 21000
plain: |-
  Don't let go
"#;

    #[test]
    fn words_with_times_are_written_as_lrc() {
        let lrc = as_lrc(FILE).unwrap();
        let all = "[00:04.680]<00:04.680>Don't <00:05.554>let <00:05.700><00:06.083>go<00:09.160>\n\
                   [00:09.160]\n[00:20.000]- a: b\n[00:21.000]\n";
        assert_eq!(lrc, all);
        let lines = crate::parse(&lrc, None);
        assert_eq!(&*lines[0].text, "Don't let go");
        let ms = |ms| Some(Duration::from_millis(ms));
        let beats: Vec<_> = lines[0]
            .beats
            .iter()
            .map(|beat| (Some(beat.start), beat.stop))
            .collect();
        assert_eq!(
            beats,
            [(ms(4680), None), (ms(5554), ms(5700)), (ms(6083), ms(9160))]
                .map(|(start, stop)| (start, stop))
        );
        assert!(lines[1].text.is_empty());
        assert_eq!(&*lines[2].text, "- a: b");
    }

    #[test]
    fn what_has_no_times_for_words_or_cannot_be_read_is_none() {
        for file in [
            "",
            "lines:\n",
            "lines:\n- text: a\n  start_ms: 1\n",
            "lines:\n- text: |-\n    a\n  start_ms: 1\n  words:\n  - text: a\n    start_ms: 1\n",
            "lines:\n- text: a\n  words:\n  - text: a\n    start_ms: x\n",
            "lines:\n- text: a\n  words:\n  - text: a\n    start_ms: 1\n",
        ] {
            assert_eq!(as_lrc(file), None, "{file}");
        }
        // Nor is one with more than any song has.
        let word = "  - text: a\n    start_ms: 1\n";
        let line = "- text: a\n  start_ms: 1\n";
        let head = "lines:\n- text: a\n  start_ms: 1\n  words:\n  - text: a\n    start_ms: 1\n";
        assert!(as_lrc(head).is_some());
        for more in [
            word.repeat(MOST_WORDS),
            line.repeat(MOST_LINES),
            "#".repeat(LARGEST),
        ] {
            assert_eq!(as_lrc(&format!("{head}{more}")), None);
        }
        // Words that are not those of the line leave it its own.
        let file = "lines:\n- text: one\n  start_ms: 1\n  words:\n  - text: two\n    start_ms: 1\n";
        assert_eq!(as_lrc(file).unwrap(), "[00:00.001]one\n");
    }

    #[test]
    fn absurd_times_are_brought_into_what_can_be_written() {
        let (least, most) = (i64::MIN, i64::MAX);
        for (over, start) in [(least, most), (most, least), (least, least), (most, most)] {
            let word =
                format!("  words:\n  - text: a\n    start_ms: {start}\n    end_ms: {over}\n");
            let line = format!("- text: a\n  start_ms: {start}\n  end_ms: {over}\n{word}");
            let lrc = as_lrc(&format!("lines:\n{line}{line}")).unwrap();
            assert!(!crate::parse(&lrc, None).is_empty(), "{lrc}");
        }
    }

    /// Cut off or with anything changed it never does harm.
    #[test]
    fn a_broken_file_is_read_or_not() {
        let mut dice = 1_u64;
        for _ in 0..20_000 {
            let mut file: Vec<u8> = FILE.bytes().collect();
            for _ in 0..4 {
                dice = dice.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(11);
                let at = usize::try_from(dice >> 33).unwrap();
                match at % 3 {
                    0 => file.truncate(at % (file.len() + 1)),
                    1 if !file.is_empty() => {
                        let place = at % file.len();
                        file.remove(place);
                    }
                    _ => file.insert(at % (file.len() + 1), b" -:'\"\n9"[at % 7]),
                }
            }
            if let Some(lrc) = String::from_utf8(file).ok().and_then(|file| as_lrc(&file)) {
                crate::parse(&lrc, None);
            }
        }
    }
}
