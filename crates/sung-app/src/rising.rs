//! The word that is sung lifts a little and settles again, for who chose that and where words have
//! times of their own.
//!
//! A line is set in one piece otherwise. Here each of its words is a piece, in every line that has
//! times and not only in the one that is sung, so that nothing is set anew when that changes. A
//! word is only drawn higher: no line is laid out and no view built for it.
//!
//! It goes by whole pixels, the first with the word and each other one when the theme's spring
//! leaves the one before it. So letters are as sharp on the way as at rest, and a word costs two
//! pictures on a usual screen where the spring would have asked for one on every frame until it
//! lies still.

use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use rune::{El, Live, Tx, WakeKey};
use sung_model::{Loadable, LyricLine, Lyrics};
use sung_theme::motion;

use crate::App;

/// How far a word lifts, in points: less than the room over the letters of its line.
const LIFT: f32 = 2.0;
/// So many words of a line lift. Those of a longer one stay down from there on.
const MOST: usize = 96;
/// What may not begin a line of Chinese or Japanese goes with the letter before it.
const CLINGS: &str = "、。，．！？：；」』）】〉》ー々…‥・ぁぃぅぇぉっゃゅょァィゥェォッャュョ";

/// Which words are up: those that have some of these bytes of the main words, or else of the
/// second voice.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Up {
    is_second: bool,
    bytes: Range<usize>,
}

/// A word that may lift, in pixels from where it stands: 0 at rest, and less higher up.
#[derive(Debug)]
struct Word {
    at: i16,
    to: i16,
    live: Live<[f32; 2]>,
}

/// The words of one line.
#[derive(Debug, Default)]
struct Words {
    line: Option<usize>,
    words: Vec<Word>,
}

/// The words that are up or on their way.
#[derive(Debug, Default)]
pub(crate) struct Rising {
    /// The line that is sung and the one before it, whose last word still comes down. They take
    /// turns.
    lines: [Words; 2],
    turn: usize,
    up: Option<Up>,
    /// When words set out the last time and how many pixels they went since, while one of them is
    /// on its way.
    way: Option<(f64, i16)>,
    /// What the words were parted from.
    from: Option<Source>,
}

/// Lyrics, and whether there are two voices or a poster.
type Source = (Arc<Loadable<Option<Lyrics>>>, [bool; 2]);

/// How long the spring takes for this share of its way, in seconds.
fn passes(share: f32) -> f64 {
    const STEP: f32 = 0.002;
    let mut steps = (0..200_u8).map(|step| f32::from(step) * STEP);
    let passed = steps.find(|time| {
        let (at, _) = motion::FAST_SPATIAL.sample(0.0, 0.0, 1.0, *time);
        at >= share
    });
    f64::from(passed.unwrap_or(0.0))
}

/// Whether a letter stands for itself, in writing that has no spaces between words.
fn stands_alone(letter: char) -> bool {
    matches!(letter, '\u{2e80}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}'
        | '\u{ff00}'..='\u{ffef}' | '\u{20000}'..='\u{3ffff}')
}

/// Whether letters have to be set together: they run from right to left, or nobody here can say
/// where one of their words ends. So do lines with another beneath them.
fn is_whole(letter: char) -> bool {
    matches!(letter, '\n' | '\u{590}'..='\u{8ff}' | '\u{e00}'..='\u{eff}' | '\u{1000}'..='\u{109f}'
        | '\u{1780}'..='\u{17ff}' | '\u{200f}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}')
}

/// The words of a text and whether a space follows each. `None` where they cannot be set one by
/// one.
pub(crate) fn pieces(text: &str) -> Option<Vec<(Range<usize>, bool)>> {
    if text.chars().any(is_whole) {
        return None;
    }
    let mut pieces: Vec<(Range<usize>, bool)> = Vec::new();
    // Whether the next letter goes on with the last piece.
    let mut goes_on = false;
    for (at, letter) in text.char_indices() {
        if letter.is_whitespace() {
            if let Some((_, spaced)) = pieces.last_mut() {
                *spaced = true;
            }
            goes_on = false;
            continue;
        }
        let end = at + letter.len_utf8();
        let alone = stands_alone(letter);
        let clings = CLINGS.contains(letter) && pieces.last().is_some_and(|(_, spaced)| !spaced);
        match pieces.last_mut() {
            Some((piece, _)) if clings || (goes_on && !alone) => piece.end = end,
            _ => pieces.push((at..end, false)),
        }
        goes_on = !alone;
    }
    if let Some((_, spaced)) = pieces.last_mut() {
        *spaced = false;
    }
    Some(pieces)
}

/// The words that are sung with the last of `count` beats.
fn up(line: &LyricLine, count: usize, voices: bool) -> Option<Up> {
    let before = count.checked_sub(1)?;
    let (from, to) = (line.sung(before), line.sung(count));
    let from = if before == 0 { 0 } else { from };
    let both = voices.then(|| line.voices(from).zip(line.voices(to)));
    let Some((was, now)) = both.flatten() else {
        return Some(Up {
            is_second: false,
            bytes: from..to,
        });
    };
    let bytes = |was: usize, now: usize| (now > was).then_some(was..now);
    let main = bytes(was.main.1, now.main.1).map(|bytes| (false, bytes));
    let up = main.or_else(|| bytes(was.second.1, now.second.1).map(|bytes| (true, bytes)));
    up.map(|(is_second, bytes)| Up { is_second, bytes })
}

/// The words of a text as they are set. A poster only parts them where there is a space.
pub(crate) fn parts(text: &str, poster: bool) -> Vec<Range<usize>> {
    if poster {
        let words = text.split_whitespace().map(|word| {
            let from = word.as_ptr().addr() - text.as_ptr().addr();
            from..from + word.len()
        });
        words.collect()
    } else {
        let pieces = pieces(text).unwrap_or_default().into_iter();
        pieces.map(|(piece, _)| piece).collect()
    }
}

/// The words of a line in the order they are drawn in, those of a second voice last, and whether
/// they are of one.
fn of_line(line: &LyricLine, voices: bool, poster: bool) -> Vec<(bool, Range<usize>)> {
    let said = voices.then(|| line.voices(0)).flatten();
    let main = said.as_ref().map_or(&*line.text, |said| &said.main.0);
    let second = said.as_ref().map_or("", |said| &said.second.0);
    let main = parts(main, poster).into_iter().map(|word| (false, word));
    let second = parts(second, false).into_iter().map(|word| (true, word));
    main.chain(second).collect()
}

impl Rising {
    /// Another line is sung. What was up comes down.
    fn turn_to(&mut self, line: Option<usize>, count: usize) {
        self.lift(&[], None, 0);
        self.turn = 1 - self.turn;
        if let Some(words) = self.lines.get_mut(self.turn) {
            let word = |_| Word {
                at: 0,
                to: 0,
                live: Live::new([0.0; 2]),
            };
            words.line = line;
            words.words = (0..count.min(MOST)).map(word).collect();
        }
    }

    /// Has the words that are to be up lift by `far` pixels, and all others come down.
    fn lift(&mut self, words: &[(bool, Range<usize>)], up: Option<Up>, far: i16) {
        let is_up = |(is_second, piece): &(bool, Range<usize>)| {
            up.as_ref().is_some_and(|up| {
                up.is_second == *is_second
                    && piece.start < up.bytes.end
                    && piece.end > up.bytes.start
            })
        };
        if let Some(line) = self.lines.get_mut(self.turn) {
            for (at, word) in line.words.iter_mut().enumerate() {
                let lifts = words.get(at).is_some_and(is_up);
                word.to = if lifts { -far } else { 0 };
            }
        }
        self.up = up;
    }

    /// Goes on by a pixel. Returns whether some word still has some way to go.
    fn step(&mut self, scale: f32) -> bool {
        let mut goes_on = false;
        for word in self.lines.iter_mut().flat_map(|line| &mut line.words) {
            if word.at != word.to {
                word.at += (word.to - word.at).signum();
                word.live.set([0.0, f32::from(word.at) / scale]);
                goes_on |= word.at != word.to;
            }
        }
        goes_on
    }

    fn line(&self) -> Option<usize> {
        self.lines.get(self.turn).and_then(|words| words.line)
    }
}

impl App {
    /// Whether the word that is sung lifts, where words are seen.
    pub(crate) fn rises(&self) -> bool {
        self.now.settings.finds.looks.rise && !self.rests() && !self.is_worded()
    }

    /// Lifts the word that is sung now, where the song is at `at`, and moves on what is on its way.
    pub(crate) fn rise(&mut self, clock: f64, at: Duration, key: WakeKey, tx: &mut Tx) {
        let line = self
            .line
            .filter(|_| self.rises() && self.lyrics_shown() && tx.window_visible());
        if line.is_none() && self.rising.line().is_none() && self.rising.way.is_none() {
            return;
        }
        let scale = self.scale.get().max(1.0);
        #[expect(clippy::cast_possible_truncation, reason = "a handful")]
        let far = (LIFT * scale).round() as i16;
        if self.aim(line, at, far) {
            self.rising.way = Some((clock, 0));
        }
        while let Some((began, gone)) = self.rising.way {
            let next = began + passes(f32::from(gone) / f32::from(far));
            if clock < next {
                tx.wake_at_key(key, next);
                break;
            }
            self.rising.way = self.rising.step(scale).then_some((began, gone + 1));
        }
    }

    /// Notices that another word is sung. Returns whether one is.
    fn aim(&mut self, line: Option<usize>, at: Duration, far: i16) -> bool {
        let settings = Arc::clone(&self.now.settings);
        let voices = settings.finds.looks.voices;
        let poster = settings.lyrics_poster;
        let lyrics = Arc::clone(&self.now.lyrics);
        let sung = match &*lyrics {
            Loadable::Ready(Some(lyrics)) => line.and_then(|line| lyrics.lines.get(line)),
            _ => None,
        };
        let sung = sung.filter(|line| !line.beats.is_empty());
        let ended = sung.and_then(|line| line.end).is_some_and(|end| end <= at);
        let up = sung
            .filter(|_| !ended)
            .and_then(|line| up(line, line.beats_at(at), voices));
        let same =
            self.rising.from.as_ref().is_some_and(|(from, ways)| {
                Arc::ptr_eq(from, &lyrics) && *ways == [voices, poster]
            });
        if !same {
            // Other words may have the same place, and as many of them.
            self.rising = Rising::default();
            self.rising.from = Some((Arc::clone(&lyrics), [voices, poster]));
        }
        if line == self.rising.line() && up == self.rising.up {
            return false;
        }
        let pieces = sung.map_or_else(Vec::new, |line| of_line(line, voices, poster));
        if line != self.rising.line() {
            self.rising.turn_to(line, pieces.len());
        }
        self.rising.lift(&pieces, up, far);
        true
    }

    /// A word of a line, which lifts when it is sung. `at` counts the words of the line.
    pub(crate) fn lifted(&self, line: usize, at: usize, word: El) -> El {
        let lines = self.rising.lines.iter();
        let mut lines = lines.filter(|words| words.line == Some(line));
        match lines.next().and_then(|line| line.words.get(at)) {
            Some(lifts) => word.live_offset(&lifts.live),
            None => word,
        }
    }
}

#[cfg(test)]
mod tests {
    use sung_model::Beat;

    use super::*;

    fn cut(text: &str) -> Vec<&str> {
        let pieces = pieces(text).unwrap();
        pieces.into_iter().map(|(piece, _)| &text[piece]).collect()
    }

    fn line(text: &str, ends: &[usize]) -> LyricLine {
        let beats = (0..).zip(ends).map(|(n, end)| Beat {
            start: Duration::from_secs(n),
            stop: None,
            end: *end,
        });
        LyricLine {
            text: text.into(),
            beats: beats.collect::<Arc<[Beat]>>(),
            ..LyricLine::default()
        }
    }

    #[test]
    fn a_line_is_cut_where_it_may_break() {
        assert_eq!(cut("  Low  tide, radio "), ["Low", "tide,", "radio"]);
        assert_eq!(cut("바다의 노래를"), ["바다의", "노래를"]);
        assert_eq!(cut("夜の海、OK go。"), ["夜", "の", "海、", "OK", "go。"]);
        assert_eq!(cut("ラジオー"), ["ラ", "ジ", "オー"]);
        assert_eq!(cut(""), [""; 0]);
        for whole in ["שיר של ים", "أغنية البحر", "เพลงทะเล"] {
            assert_eq!(pieces(whole), None, "{whole}");
        }
    }

    #[test]
    fn the_way_up_is_as_quick_as_the_spring() {
        let [first, half, last] = [0.0, 0.5, 0.9].map(passes);
        assert!(
            first <= 0.0,
            "it sets out with the word, not {first} after it"
        );
        assert!(half > 0.02 && half < last && last < 0.1, "{half} {last}");
        assert!(passes(f32::INFINITY) <= 0.0, "nothing waits for ever");
    }

    #[test]
    fn a_word_is_up_for_as_long_as_one_of_its_beats_is_sung() {
        // "ra" and "dio" are one word, and both have a beat.
        let line = line("Low radio", &[4, 6, 9]);
        let lifted = |count| {
            let up = up(&line, count, true).unwrap();
            let words = of_line(&line, true, false).into_iter();
            let up = words.filter(|(second, word)| {
                *second == up.is_second && word.start < up.bytes.end && word.end > up.bytes.start
            });
            up.map(|(_, word)| line.text[word].to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(up(&line, 0, true), None);
        assert_eq!(lifted(1), ["Low"]);
        assert_eq!(lifted(2), ["radio"]);
        assert_eq!(lifted(3), ["radio"]);
    }

    #[test]
    fn a_second_voice_has_its_own_words_up() {
        let text = "Say (say) it";
        let line = line(text, &[4, 10, 12]);
        let up = |count| up(&line, count, true).unwrap();
        assert!(!up(1).is_second && up(2).is_second && !up(3).is_second);
        // Without two voices they are words like the others.
        assert!(!super::up(&line, 2, false).unwrap().is_second);
    }

    /// Nothing of a line is lost or said twice, whatever it is written in: every line of up to six
    /// of these letters.
    #[test]
    fn the_pieces_are_the_line() {
        const LETTERS: [char; 6] = ['a', ' ', ',', '夜', '。', '😀'];
        let mut lines = vec![String::new()];
        for _ in 0..6 {
            let longer = lines.iter().flat_map(|line| {
                let more = LETTERS.iter().map(move |letter| format!("{line}{letter}"));
                more.chain([line.clone()])
            });
            lines = longer.collect();
            lines.sort_unstable();
            lines.dedup();
        }
        assert!(lines.len() > 50_000);
        for text in lines {
            let pieces = pieces(&text).unwrap();
            let mut at = 0;
            for (piece, spaced) in &pieces {
                assert!(piece.start >= at && piece.start < piece.end, "{text}");
                assert!(text[at..piece.start].trim().is_empty(), "{text}");
                assert!(!text[piece.clone()].contains(char::is_whitespace));
                let after = text[piece.end..].starts_with(char::is_whitespace);
                let last = text[piece.end..].trim().is_empty();
                assert_eq!(*spaced, after && !last, "{text}");
                at = piece.end;
            }
            assert!(text[at..].trim().is_empty(), "{text}");
        }
    }
}
