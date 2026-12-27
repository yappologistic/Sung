//! The main words of a line, and those of a second voice behind them, which lyrics write in round
//! brackets.

use crate::LyricLine;

/// A piece of a line. All pieces one after the other are the line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    /// Whether it stands in brackets, which are a part of it.
    pub is_second: bool,
    /// Where it begins, in bytes.
    pub from: usize,
    /// Where it ends.
    pub to: usize,
}

/// What each voice of a line sings, and how much of that was sung already, in bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Voices {
    /// The main words. Empty if the whole line stands in brackets.
    pub main: (String, usize),
    /// The words in brackets, with them.
    pub second: (String, usize),
}

/// Parts a line where round brackets open and close. One that is never closed is a letter like any
/// other, and so are brackets with no word in them. Square ones are not touched: lyrics write
/// "\[Chorus\]" in them.
pub fn pieces(line: &str) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut add = |is_second, from, to| {
        if from < to {
            pieces.push(Piece {
                is_second,
                from,
                to,
            });
        }
    };
    let mut done = 0;
    for (from, to) in brackets(line) {
        if line.get(from..to).is_some_and(has_letters) {
            add(false, done, from);
            add(true, from, to);
            done = to;
        }
    }
    add(false, done, line.len());
    pieces
}

/// The ones of East Asian fonts are as wide as their letters.
const OPENS: [char; 2] = ['(', '\u{ff08}'];
const CLOSES: [char; 2] = [')', '\u{ff09}'];

fn has_letters(text: &str) -> bool {
    text.contains(char::is_alphanumeric)
}

/// Where brackets open, and where the one that belongs to it has closed. Those within others are
/// left out. Goes over the line once, however many are never closed.
fn brackets(line: &str) -> Vec<(usize, usize)> {
    let mut open = Vec::new();
    let mut found: Vec<(usize, usize)> = Vec::new();
    for (at, letter) in line.char_indices() {
        if OPENS.contains(&letter) {
            open.push(at);
        } else if CLOSES.contains(&letter)
            && let Some(from) = open.pop()
        {
            while found.pop_if(|(inner, _)| *inner > from).is_some() {}
            found.push((from, at + letter.len_utf8()));
        }
    }
    found
}

impl LyricLine {
    /// Its two voices when `sung` bytes of it were sung. `None` if there is only the main one.
    pub fn voices(&self, sung: usize) -> Option<Voices> {
        if !self.text.contains(OPENS) {
            return None;
        }
        let pieces = pieces(&self.text);
        pieces.iter().any(|piece| piece.is_second).then(|| {
            let of = |is_second| {
                let pieces = pieces.iter().filter(|piece| piece.is_second == is_second);
                joined(&self.text, pieces, sung)
            };
            Voices {
                main: of(false),
                second: of(true),
            }
        })
    }
}

/// The pieces as one text. Where another one was taken out between two words stays a space.
fn joined<'a>(line: &str, pieces: impl Iterator<Item = &'a Piece>, sung: usize) -> (String, usize) {
    let mut text = String::new();
    let mut lit = 0;
    for piece in pieces {
        let whole = line.get(piece.from..piece.to).unwrap_or_default();
        let words = whole.trim();
        if words.is_empty() {
            continue;
        }
        let from = piece.from + whole.len() - whole.trim_start().len();
        // "love (love), yes" is "love, yes".
        let apart = whole.len() > whole.trim_start().len()
            || words.starts_with(|first: char| first.is_alphanumeric() || OPENS.contains(&first));
        if apart && !text.is_empty() {
            text.push(' ');
        }
        if sung > from {
            lit = text.len() + (sung - from).min(words.len());
        }
        text.push_str(words);
    }
    (text, lit)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voices(text: &str, sung: usize) -> Option<(String, String, usize, usize)> {
        let line = LyricLine {
            text: text.into(),
            ..LyricLine::default()
        };
        let voices = line.voices(sung)?;
        let (main, second) = (voices.main, voices.second);
        Some((main.0, second.0, main.1, second.1))
    }

    #[test]
    fn what_stands_in_round_brackets_is_a_second_voice() {
        for (line, main, second) in [
            ("Hold on (hold on)", "Hold on", "(hold on)"),
            (
                "I want (I want) to go (oh)",
                "I want to go",
                "(I want) (oh)",
            ),
            ("love (love), yes", "love, yes", "(love)"),
            ("wait(oh)now", "wait now", "(oh)"),
            ("(ooh, ooh)", "", "(ooh, ooh)"),
            ("a (b (c) d) e", "a e", "(b (c) d)"),
            ("노래（노래）", "노래", "（노래）"),
            ("one (two (three)", "one (two", "(three)"),
        ] {
            let said = voices(line, 0).unwrap();
            assert_eq!((&*said.0, &*said.1), (main, second), "{line}");
        }
        for line in [
            "one (two",
            "one) two",
            "[Chorus] one",
            "one () two",
            "one (?!)",
            "",
        ] {
            assert_eq!(voices(line, 0), None, "{line}");
        }
        // Each of them looked for its end in all that follows would take minutes.
        assert_eq!(voices(&"(".repeat(1_000_000), 0), None);
    }

    #[test]
    fn both_voices_are_lit_as_the_line_is() {
        // Hold on (hold on) now
        let lit = |sung| {
            let said = voices("Hold on (hold on) now", sung).unwrap();
            (said.0[..said.2].to_owned(), said.1[..said.3].to_owned())
        };
        let of = |main: &str, second: &str| (main.to_owned(), second.to_owned());
        assert_eq!(lit(0), of("", ""));
        assert_eq!(lit(5), of("Hold ", ""));
        assert_eq!(lit(8), of("Hold on", ""));
        assert_eq!(lit(14), of("Hold on", "(hold "));
        assert_eq!(lit(18), of("Hold on", "(hold on)"));
        assert_eq!(lit(21), of("Hold on now", "(hold on)"));
    }

    /// Whatever stands in a line, all of it is in its pieces and in its order.
    #[test]
    fn nothing_is_lost_or_moved() {
        const ALL: [&str; 9] = ["(", ")", " ", "a", "é", "，", "（", "）", "["];
        let letters = |text: &str| -> Vec<char> {
            text.chars()
                .filter(|letter| !letter.is_whitespace())
                .collect()
        };
        for number in 0..ALL.len().pow(6) {
            let picked = (0..6).map(|place| ALL[number / ALL.len().pow(place) % ALL.len()]);
            let line: String = picked.collect();
            let pieces = pieces(&line);
            let mut at = 0;
            for piece in &pieces {
                assert_eq!(piece.from, at, "{line}");
                assert!(
                    piece.from < piece.to && line.is_char_boundary(piece.to),
                    "{line}"
                );
                at = piece.to;
            }
            assert_eq!(at, line.len(), "{line}");
            let of = |second: bool| -> String {
                let pieces = pieces.iter().filter(|piece| piece.is_second == second);
                pieces.map(|piece| &line[piece.from..piece.to]).collect()
            };
            let Some(said) = voices(&line, line.len()) else {
                assert_eq!(of(false), line);
                continue;
            };
            // Each voice has all of its letters in their order, and is lit to its end.
            assert_eq!(letters(&said.0), letters(&of(false)), "{line}");
            assert_eq!(letters(&said.1), letters(&of(true)), "{line}");
            assert_eq!((said.2, said.3), (said.0.len(), said.1.len()), "{line}");
        }
    }
}
