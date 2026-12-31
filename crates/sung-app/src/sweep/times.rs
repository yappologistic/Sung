//! When each letter of a line is sung.
//!
//! Where the source has times for words, each word has its own and its letters share it. Where only
//! the line has one, the time of each letter is worked out from how long letters take to sing and
//! from how fast the other lines of the song go. That is an estimate, and [`Times::is_exact`] says
//! so, so that nobody is shown an edge where nobody knows one.
//!
//! A letter is what a reader takes for one, a grapheme cluster: nothing is ever parted that is
//! drawn as one.

use std::time::Duration;

use rune::text::segmenter::grapheme_indices;
use sung_model::{LyricLine, Lyrics};

/// A line with more letters than this is not sung, and is lit as a whole.
pub(crate) const MOST: usize = 1_000;

/// How long a word is sung at most where only the next one says when it is over, in seconds: this,
/// and so much more for each letter. After it there is a pause and not a long note.
const HELD: [f64; 2] = [1.2, 0.15];

/// The usual time for a syllable in seconds, for songs whose own lines do not tell.
const USUAL: f64 = 0.32;
/// No singer is faster or slower than this.
const PACES: [f64; 2] = [0.09, 0.8];
/// So many lines have to say how fast a song is sung before they are believed.
const ENOUGH: usize = 4;
/// The share of the lines that are sung without a longer pause after them.
const TIGHT: f64 = 0.35;
/// A line may be sung so much slower than those. What it has beyond that is a pause.
const SLOWER: f64 = 1.5;
/// What a singer takes to breathe after a line: this share of it, and never longer than this.
const BREATH: (f64, f64) = (0.08, 0.4);
/// The last word of a line is held so much longer than it would be within one.
const LAST: f64 = 1.35;

/// Letters that have a syllable of their own, in small. Those of other scripts have a rule below.
const VOWELS: &str = "aeiouyàáâãäåāăąæèéêëēĕėęěìíîïĩīĭįıòóôõöøōŏőœùúûüũūŭůűųýÿŷ\
                      ơưạảấầẩẫậắằẳẵặẹẻẽếềểễệỉịọỏốồổỗộớờởỡợụủứừửữựỳỵỷỹ\
                      аеёиоуыэюяіїєαεηιουωάέήίόύώϊϋΐΰ";
/// The small kana, which go with the one before them.
const SMALL: &str = "ぁぃぅぇぉっゃゅょゎァィゥェォッャュョヮー";

/// A letter, with its times in seconds after the line begins.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Letter {
    /// Where it ends in the line, in bytes. It begins where the one before it ends.
    pub(crate) end: usize,
    /// When the light reaches it.
    pub(crate) from: f64,
    /// When all of it is lit. Until the next one begins nothing goes on.
    pub(crate) to: f64,
}

/// When each letter of a line is sung.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Times {
    start: Duration,
    letters: Vec<Letter>,
    exact: bool,
}

/// How long a letter is sung, in syllables, and how long there is nothing after it.
fn takes(letter: &str, before: Option<char>, is_japanese: bool) -> [f64; 2] {
    let Some(first) = letter.chars().next() else {
        return [0.0; 2];
    };
    let is_vowel = |letter: char| letter.to_lowercase().any(|small| VOWELS.contains(small));
    match first {
        ',' | ';' | ':' | '、' | '，' | '；' | '：' => [0.1, 0.6],
        '.' | '!' | '?' | '…' | '。' | '！' | '？' | '؟' | '।' => [0.1, 0.9],
        '-' | '–' | '—' => [0.1, 0.2],
        _ if SMALL.contains(first) => [0.4, 0.0],
        // Chinese has a syllable for each, and Japanese often two.
        '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}' => {
            [if is_japanese { 1.7 } else { 1.0 }, 0.0]
        }
        '\u{3040}'..='\u{30ff}' | '\u{ac00}'..='\u{d7af}' => [1.0, 0.0],
        _ if first.is_whitespace() => [0.15, 0.0],
        _ if first.is_numeric() => [1.2, 0.0],
        _ if !first.is_alphabetic() => [0.1, 0.0],
        // Two vowels beside each other are mostly one syllable.
        _ if is_vowel(first) && before.is_some_and(is_vowel) => [0.4, 0.0],
        _ if is_vowel(first) => [0.85, 0.0],
        // Consonants cost little beside a vowel, and more where no vowels are written.
        'a'..='z' | 'A'..='Z' | '\u{c0}'..='\u{24f}' | '\u{370}'..='\u{52f}' => [0.2, 0.0],
        _ => [0.5, 0.0],
    }
}

/// How long each letter is sung in syllables, as [`takes`] has it.
fn weights(text: &str) -> Vec<(usize, [f64; 2])> {
    let is_japanese = text
        .chars()
        .any(|letter| matches!(letter, '\u{3040}'..='\u{30ff}'));
    let mut before = None;
    let mut all: Vec<(usize, [f64; 2])> = Vec::new();
    for (at, letter) in grapheme_indices(text) {
        all.push((at + letter.len(), takes(letter, before, is_japanese)));
        before = letter.chars().next();
    }
    // The last word rings on, and after it nothing is waited for.
    let sung = text.trim_end();
    let last = sung.rfind(char::is_whitespace).unwrap_or(0);
    for (end, [sings, rests]) in &mut all {
        if *end > last {
            *sings *= LAST;
        }
        if *end >= sung.len() {
            *rests = 0.0;
        }
    }
    all
}

/// What is sung of the words of a line. The same in another language may stand beneath them.
pub(crate) fn sung(text: &str) -> &str {
    text.split_once('\n').map_or(text, |(sung, _)| sung)
}

/// How long a line is, from its start until it is over, in seconds.
fn long(line: &LyricLine) -> Option<f64> {
    let long = line.end?.checked_sub(line.start?)?.as_secs_f64();
    (long > 0.0 && !sung(&line.text).trim().is_empty()).then_some(long)
}

/// How long a syllable is sung in these lyrics, in seconds. Most lines say it, those with a pause
/// after them too slowly, so the quicker ones are asked.
pub(crate) fn pace(lyrics: &Lyrics) -> f64 {
    let of = |line: &LyricLine| {
        let syllables: f64 = weights(sung(&line.text))
            .iter()
            .map(|(_, [a, b])| a + b)
            .sum();
        Some(long(line)? / syllables.max(1.0))
    };
    let mut paces: Vec<f64> = lyrics.lines.iter().filter_map(of).collect();
    if paces.len() < ENOUGH {
        return USUAL;
    }
    paces.sort_by(f64::total_cmp);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "a place among a few thousand lines"
    )]
    let at = (paces.len() as f64 * TIGHT) as usize;
    let [least, most] = PACES;
    paces.get(at).map_or(USUAL, |pace| pace.clamp(least, most))
}

impl Times {
    /// Those of a line. `None` for one that is never lit bit by bit: without words, without a
    /// beginning and an end, or with more letters than a song has.
    pub(crate) fn of(line: &LyricLine, pace: f64) -> Option<Self> {
        let (start, long) = (line.start?, long(line)?);
        let weights = weights(sung(&line.text));
        if weights.len() > MOST {
            return None;
        }
        let exact = !line.beats.is_empty();
        let letters = if exact {
            told(line, start, long, &weights)
        } else {
            guessed(long, pace, &weights)
        };
        Some(Self {
            start,
            letters,
            exact,
        })
    }

    /// Whether the source says when each word is sung.
    pub(crate) fn is_exact(&self) -> bool {
        self.exact
    }

    pub(crate) fn letters(&self) -> &[Letter] {
        &self.letters
    }

    /// How long the line has been sung at `at`, in seconds. Below 0 it has yet to begin.
    fn since(&self, at: Duration) -> f64 {
        match at.checked_sub(self.start) {
            Some(gone) => gone.as_secs_f64(),
            None => -self.start.saturating_sub(at).as_secs_f64(),
        }
    }

    /// The letter that is being lit at `at`, and how much of it is. All those before it are lit,
    /// and none after it. Past the last one all are.
    pub(crate) fn at(&self, at: Duration) -> (usize, f32) {
        let at = self.since(at);
        let lit = self.letters.partition_point(|letter| letter.to <= at);
        let share = self.letters.get(lit).map_or(0.0, |letter| {
            ((at - letter.from) / (letter.to - letter.from)).clamp(0.0, 1.0)
        });
        #[expect(clippy::cast_possible_truncation, reason = "a share")]
        let share = share as f32;
        (lit, share)
    }

    /// How long the light stands still at `at`, in seconds of the song. `None` once all is lit.
    pub(crate) fn rests(&self, at: Duration) -> Option<f64> {
        let at = self.since(at);
        let next = self.letters.partition_point(|letter| letter.to <= at);
        let next = self.letters.get(next)?;
        Some((next.from - at).max(0.0))
    }
}

/// The times of the source, shared out among the letters of each word.
fn told(
    line: &LyricLine,
    start: Duration,
    long: f64,
    weights: &[(usize, [f64; 2])],
) -> Vec<Letter> {
    let after = |at: Duration| at.saturating_sub(start).as_secs_f64().min(long);
    let mut letters: Vec<Letter> = Vec::with_capacity(weights.len());
    let mut rest = weights;
    let mut done = 0.0_f64;
    let mut beats = line.beats.iter().peekable();
    while let Some(beat) = beats.next() {
        let from = after(beat.start).max(done);
        let next = beats.peek().map_or(long, |next| after(next.start));
        // A letter that a time was written into the middle of goes with the one it begins in.
        let mut begins = letters.last().map_or(0, |letter| letter.end);
        let count = rest
            .iter()
            .take_while(|(end, _)| {
                let within = begins < beat.end;
                begins = *end;
                within
            })
            .count();
        let (word, others) = rest.split_at(count.min(rest.len()));
        rest = others;
        #[expect(clippy::cast_precision_loss, reason = "at most a thousand")]
        let most = from + HELD[0] + HELD[1] * word.len() as f64;
        let to = match beat.stop {
            Some(stop) => after(stop).min(next),
            None => next.min(most),
        };
        share(&mut letters, word, from, to.max(from));
        done = to.max(from);
    }
    // What stands after the last word that has a time goes with it.
    share(&mut letters, rest, done, done);
    letters
}

/// Has the letters of a word sung from `from` to `to`, each for as long as its weight has it.
fn share(letters: &mut Vec<Letter>, word: &[(usize, [f64; 2])], from: f64, to: f64) {
    let all: f64 = word.iter().map(|(_, [sung, _])| sung).sum();
    let all = all.max(f64::MIN_POSITIVE);
    let mut gone = 0.0;
    // Each begins where the one before ended, whatever is lost in reckoning.
    let mut begins = from;
    for (place, (end, [sung, _])) in word.iter().enumerate() {
        gone += sung;
        let ends = if place + 1 == word.len() {
            to
        } else {
            (from + (to - from) * (gone / all)).clamp(begins, to)
        };
        letters.push(Letter {
            end: *end,
            from: begins,
            to: ends,
        });
        begins = ends;
    }
}

/// Times for a line that only has a beginning and an end.
fn guessed(long: f64, pace: f64, weights: &[(usize, [f64; 2])]) -> Vec<Letter> {
    let all: f64 = weights.iter().map(|(_, [sung, rest])| sung + rest).sum();
    let (share, most) = BREATH;
    let sung = (long - (long * share).min(most)).min(all * pace * SLOWER);
    let step = sung / all.max(f64::MIN_POSITIVE);
    let mut gone = 0.0;
    let letters = weights.iter().map(|(end, [sung, rest])| {
        let from = gone * step;
        gone += sung;
        let to = (gone * step).min(long);
        gone += rest;
        Letter {
            end: *end,
            from: from.min(to),
            to,
        }
    });
    letters.collect()
}

#[cfg(test)]
mod tests {
    use sung_model::Beat;

    use super::*;

    /// Numbers that look like chance and are the same each time.
    struct Dice(u64);

    impl Dice {
        fn below(&mut self, most: usize) -> usize {
            self.0 = self
                .0
                .wrapping_mul(0x5851_f42d_4c95_7f2d)
                .wrapping_add(0x14057b7ef767814f);
            usize::try_from(self.0 >> 33).unwrap() % most
        }
    }

    /// What texts are made of: letters of every width and direction, and what goes with others.
    const PIECES: [&str; 32] = [
        "a",
        "E",
        "st",
        "ffi",
        " ",
        "  ",
        ",",
        ".",
        "-",
        "(",
        ")",
        "7",
        "é",
        "e\u{301}",
        "\u{301}",
        "日本",
        "きょう",
        "っ",
        "한국",
        "\u{1112}\u{1161}\u{11ab}",
        "שלום",
        "مرحبا",
        "नमस्ते",
        "ไทย",
        "👩\u{200d}👩\u{200d}👧",
        "🇫🇷",
        "\u{200d}",
        "\u{202e}",
        "\u{0}",
        "\n",
        "\u{feff}",
        "Zalgo\u{0337}\u{0322}",
    ];

    fn text(dice: &mut Dice) -> String {
        let count = dice.below(14);
        (0..count)
            .map(|_| PIECES[dice.below(PIECES.len())])
            .collect()
    }

    /// A line with these words and any times, some of them wrong.
    fn line(dice: &mut Dice) -> LyricLine {
        let text = text(dice);
        let start = Duration::from_millis(dice.below(90_000) as u64);
        let long = Duration::from_millis(1 + dice.below(12_000) as u64);
        let mut beats = Vec::new();
        if dice.below(2) == 0 {
            let mut at = start;
            for (end, _) in text.char_indices().skip(1).chain([(text.len(), ' ')]) {
                if dice.below(3) == 0 || end == text.len() {
                    let stop = at + Duration::from_millis(dice.below(900) as u64);
                    beats.push(Beat {
                        start: at,
                        stop: (dice.below(3) == 0).then_some(stop),
                        end,
                    });
                    at += Duration::from_millis(dice.below(1_500) as u64);
                }
            }
        }
        LyricLine {
            start: Some(start),
            end: Some(start + long),
            text: text.into(),
            beats: beats.into(),
            ..LyricLine::default()
        }
    }

    /// Whatever a line says: the light never goes back, nothing is lit before the line begins and
    /// all when it ends, each letter is lit once, and none is ever cut in two.
    #[test]
    fn any_line_is_lit_letter_by_letter_from_its_beginning_to_its_end() {
        let mut dice = Dice(7);
        let (mut seen, mut exact) = (0, 0);
        for _ in 0..20_000 {
            let line = line(&mut dice);
            let pace = 0.05 + dice.below(100) as f64 / 100.0;
            let Some(times) = Times::of(&line, pace) else {
                assert!(sung(&line.text).trim().is_empty());
                continue;
            };
            seen += 1;
            exact += usize::from(times.is_exact());
            let (start, end) = (line.start.unwrap(), line.end.unwrap());
            let ends: Vec<usize> = times.letters().iter().map(|letter| letter.end).collect();
            let letters: Vec<usize> = grapheme_indices(sung(&line.text))
                .map(|(at, letter)| at + letter.len())
                .collect();
            assert_eq!(ends, letters, "{:?}", line.text);
            let mut before = 0.0;
            for letter in times.letters() {
                assert!(
                    letter.from >= before && letter.to >= letter.from,
                    "{line:?}"
                );
                before = letter.to;
            }
            let long = (end - start).as_secs_f64();
            assert!(before <= long + 1e-9, "{line:?} goes on until {before}");
            assert_eq!(
                times.at(start.saturating_sub(Duration::from_millis(1))),
                (0, 0.0)
            );
            assert_eq!(times.at(end), (letters.len(), 0.0), "{line:?}");
            let mut was = (0, 0.0);
            for step in 0..=40_u32 {
                let now = times.at(start + (end - start) * step / 40);
                assert!(now >= was && (0.0..=1.0).contains(&now.1), "{line:?}");
                was = now;
            }
            // Where the light rests it says for how long, and stands still until then.
            let at = start + (end - start) * u32::try_from(dice.below(40)).unwrap() / 40;
            if let Some(rests) = times.rests(at).filter(|rests| *rests > 0.001) {
                let later = at + Duration::from_secs_f64(rests * 0.9);
                assert_eq!(times.at(at), times.at(later), "{line:?}");
            }
        }
        assert!(seen > 10_000 && exact > 4_000, "{seen}, {exact}");
    }

    fn timed(text: &str, long: f64) -> LyricLine {
        LyricLine {
            start: Some(Duration::from_secs(10)),
            end: Some(Duration::from_secs(10) + Duration::from_secs_f64(long)),
            text: text.into(),
            ..LyricLine::default()
        }
    }

    /// When the light has gone through the first letters of a line, in seconds.
    fn until(line: &LyricLine, words: &str, pace: f64) -> f64 {
        let times = Times::of(line, pace).unwrap();
        let letters = times.letters().iter();
        letters
            .filter(|letter| letter.end <= words.len())
            .map(|letter| letter.to)
            .fold(0.0, f64::max)
    }

    #[test]
    fn a_word_is_lit_for_as_long_as_it_is_sung() {
        let at = |millis| Duration::from_secs(10) + Duration::from_millis(millis);
        let mut line = timed("Hold me now", 8.0);
        let beat = |start, stop: Option<u64>, end| Beat {
            start: at(start),
            stop: stop.map(at),
            end,
        };
        line.beats = [
            beat(0, None, 5),
            beat(400, Some(900), 8),
            beat(2_000, None, 11),
        ]
        .into();
        assert!((until(&line, "Hold ", USUAL) - 0.4).abs() < 1e-9);
        // It says when it is over, long before the next one.
        assert!((until(&line, "Hold me ", USUAL) - 0.9).abs() < 1e-9);
        // Nobody holds a word for six seconds because the next line is that far away.
        let last = until(&line, "Hold me now", USUAL);
        assert!((3.0..4.0).contains(&last), "{last}");
        let times = Times::of(&line, USUAL).unwrap();
        assert!(times.is_exact());
        let rests = times.rests(at(1_000)).unwrap();
        assert!((rests - 1.0).abs() < 1e-9, "{rests}");
        assert_eq!(times.rests(at(7_000)), None);
    }

    #[test]
    fn an_estimate_knows_what_takes_long_to_sing() {
        // A line with a long pause after it is sung at the pace of the others.
        let long = until(&timed("la la la", 20.0), "la la la", 0.3);
        assert!(long < 3.0, "{long}");
        // One that is full takes nearly all of its time and stops to breathe.
        let line = timed("And I will always love the way you never look around", 4.0);
        let all = until(&line, &line.text, 0.3);
        assert!((3.5..3.8).contains(&all), "{all}");
        // Vowels are what is sung, and a comma is waited for.
        let word = timed("strength", 2.0);
        let share = |from: &str, to: &str| until(&word, to, 0.6) - until(&word, from, 0.6);
        assert!(share("str", "stre") > 2.0 * share("s", "st"));
        let line = timed("Oh, no", 2.0);
        let times = Times::of(&line, 0.3).unwrap();
        let [comma, space] = [2, 3].map(|at| times.letters()[at]);
        assert!(space.from - comma.to > 0.1);
        assert!(!times.is_exact());
        // The end of a line is held.
        let line = timed("la la", 3.0);
        let first = until(&line, "la", 0.3);
        let all = until(&line, "la la", 0.3);
        assert!(all - until(&line, "la ", 0.3) > first * 1.2);
        // Chinese has a syllable in each letter, and a small kana none of its own.
        let line = timed("月亮代表我的心", 3.0);
        assert!((until(&line, "月亮", 0.4) / until(&line, "月", 0.4) - 2.0).abs() < 0.01);
        let line = timed("きゃく", 3.0);
        assert!(until(&line, "き", 0.4) > 0.6 * (until(&line, "きゃ", 0.4)));
    }

    #[test]
    fn the_pace_of_a_song_is_that_of_its_quicker_lines() {
        let line = |text: &str, long| timed(text, long);
        let of = |lines: Vec<LyricLine>| {
            pace(&Lyrics {
                lines: lines.into(),
                source: sung_model::LyricsSource::File,
                shift: 0,
            })
        };
        let words = "Say my name between the stations";
        let quick = of(vec![line(words, 2.0); 10]);
        let mut lines = vec![line(words, 2.0); 6];
        lines.extend(vec![line(words, 15.0); 4]);
        assert!((of(lines) - quick).abs() < 1e-9, "pauses are no singing");
        assert!(of(vec![line(words, 4.0); 10]) > 1.9 * quick);
        for odd in [
            vec![],
            vec![line(words, 0.001); 9],
            vec![line(words, 900.0); 9],
        ] {
            assert!((PACES[0]..=PACES[1]).contains(&of(odd)));
        }
    }

    #[test]
    fn the_same_in_another_language_is_not_sung() {
        let line = timed("un deux\none two", 2.0);
        let times = Times::of(&line, 0.3).unwrap();
        assert_eq!(times.letters().last().unwrap().end, "un deux".len());
        assert_eq!(Times::of(&timed(" \nwords", 2.0), 0.3), None);
        assert_eq!(Times::of(&timed(&"a".repeat(MOST + 1), 2.0), 0.3), None);
    }
}
