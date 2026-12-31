//! Times for each word, out of other words of the same song.
//!
//! One place has a song's words with a time for each line, and another has the same ones with a time
//! for each word. The lines stay what they are, and only the times come over: whoever reads them
//! sees no line move.

use std::sync::Arc;
use std::time::Duration;

use sung_model::{Beat, LyricLine};

/// Lines begin at about the same time in both, or it is another recording. Half of them may be
/// farther off than this and no more.
const APART: Duration = Duration::from_millis(1_000);

/// A letter of some words: folded, in which line it is, and where it begins there.
struct Letter {
    folded: char,
    line: usize,
    at: usize,
}

/// The letters and digits of some lines. Everything between them is written in many ways.
fn letters(lines: &[LyricLine]) -> Vec<Letter> {
    let of_line = |(line, words): (usize, &LyricLine)| {
        let sung = words.text.split('\n').next().unwrap_or_default().to_owned();
        let letters: Vec<Letter> = sung
            .char_indices()
            .filter(|(_, letter)| letter.is_alphanumeric())
            .flat_map(|(at, letter)| {
                let folded = letter.to_lowercase();
                folded.map(move |folded| Letter { folded, line, at })
            })
            .collect();
        letters
    };
    lines.iter().enumerate().flat_map(of_line).collect()
}

/// `lines` with the times that the words of `others` have. `None` if those are other words, belong
/// to another recording, or have no times for words themselves.
pub fn finer(lines: &[LyricLine], others: &[LyricLine]) -> Option<Vec<LyricLine>> {
    let (own, found) = (letters(lines), letters(others));
    let is_same =
        own.len() == found.len() && own.iter().zip(&found).all(|(a, b)| a.folded == b.folded);
    if own.is_empty() || !is_same {
        return None;
    }
    let mut beats: Vec<Vec<Beat>> = vec![Vec::new(); lines.len()];
    let mut off: Vec<Duration> = Vec::new();
    // The word that the last letter was in: its line there, and which one of that.
    let mut last = None;
    for (own, found) in own.iter().zip(&found) {
        let line = others.get(found.line)?;
        let word = line.beats.partition_point(|beat| beat.end <= found.at);
        let begins = last.is_none_or(|(line, _)| line != own.line);
        let is_new = last != Some((own.line, (found.line, word)));
        last = Some((own.line, (found.line, word)));
        let Some(beat) = line.beats.get(word).filter(|_| is_new) else {
            continue;
        };
        let there = beats.get_mut(own.line)?;
        // The word before ends where this one begins.
        if let Some(before) = there.last_mut() {
            before.end = own.at;
        }
        if begins && let Some(start) = lines.get(own.line)?.start {
            off.push(start.abs_diff(beat.start));
        }
        there.push(Beat {
            end: 0,
            ..beat.clone()
        });
    }
    off.sort_unstable();
    if off.get(off.len() / 2).is_none_or(|off| *off > APART) {
        return None;
    }
    let finer = lines.iter().zip(beats).map(|(line, mut beats)| {
        if let Some(word) = beats.last_mut() {
            word.end = line.text.split('\n').next().unwrap_or_default().len();
        }
        let is_forward = beats.is_sorted_by_key(|beat| beat.start);
        LyricLine {
            beats: if is_forward {
                beats.into()
            } else {
                Arc::default()
            },
            ..line.clone()
        }
    });
    Some(finer.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<LyricLine> {
        crate::parse(text, None)
    }

    /// The words of a line with the milliseconds at which each begins.
    fn beats(line: &LyricLine) -> Vec<(u128, &str)> {
        let mut from = 0;
        let word = |beat: &Beat| {
            let word = line.text.get(from..beat.end).unwrap();
            from = beat.end;
            (beat.start.as_millis(), word)
        };
        line.beats.iter().map(word).collect()
    }

    #[test]
    fn the_times_come_over_and_the_lines_stay() {
        let own =
            lines("[00:01.00]Hold on, (hold on)\n[00:03.00]don\u{2019}t let go\n[00:06.00]Oh");
        // Written in another way and with other lines.
        let others = lines(
            "[00:01.10]<00:01.10>hold <00:01.50>on <00:02.00>Hold <00:02.40>On <00:03.10>Don't\n\
             [00:03.60]<00:03.60>let <00:04.00>go<00:04.50>\n[00:06.20]<00:06.20>oh!<00:07.00>",
        );
        let found = finer(&own, &others).unwrap();
        assert_eq!(found.len(), own.len());
        for (found, own) in found.iter().zip(&own) {
            assert_eq!(
                (&found.text, found.start, found.end),
                (&own.text, own.start, own.end)
            );
        }
        let first = [
            (1100, "Hold "),
            (1500, "on, ("),
            (2000, "hold "),
            (2400, "on)"),
        ];
        assert_eq!(beats(&found[0]), first);
        let second = [(3100, "don\u{2019}t "), (3600, "let "), (4000, "go")];
        assert_eq!(beats(&found[1]), second);
        assert_eq!(found[1].beats[2].stop, Some(Duration::from_millis(4500)));
        assert_eq!(beats(&found[2]), [(6200, "Oh")]);
    }

    #[test]
    fn other_words_and_other_recordings_change_nothing() {
        let own = lines("[00:01.00]one two\n[00:03.00]three four");
        for others in [
            // Another word, one too few, no times for words, and two seconds later.
            "[00:01.00]<00:01.00>one <00:01.50>too\n[00:03.00]<00:03.00>three <00:03.50>four",
            "[00:01.00]<00:01.00>one <00:01.50>two\n[00:03.00]three",
            "[00:01.00]one two\n[00:03.00]three four",
            "[00:03.00]<00:03.00>one <00:03.50>two\n[00:05.00]<00:05.00>three <00:05.50>four",
        ] {
            assert_eq!(finer(&own, &lines(others)), None, "{others}");
        }
        assert_eq!(finer(&[], &[]), None);
    }
}
