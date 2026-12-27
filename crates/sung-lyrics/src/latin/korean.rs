//! Korean by the Revised Romanization, with the sound changes between syllables that it writes.
//! Tense sounds are not written, as it says, and neither is what depends on the word: "신문로" is
//! read "Sinmunno" by whoever knows it, and "신라" "Silla".

/// What a syllable begins with, in the order of Unicode.
const FIRST: [&str; 19] = [
    "g", "kk", "n", "d", "tt", "r", "m", "b", "pp", "s", "ss", "", "j", "jj", "ch", "k", "t", "p",
    "h",
];
const VOWELS: [&str; 21] = [
    "a", "ae", "ya", "yae", "eo", "e", "yeo", "ye", "o", "wa", "wae", "oe", "yo", "u", "wo", "we",
    "wi", "yu", "eu", "ui", "i",
];
/// What a syllable ends with: how that is written before a consonant or at the end of a word, and
/// before a vowel, where the last sound goes over to the next syllable.
const LAST: [(&str, &str); 28] = [
    ("", ""),
    ("k", "g"),
    ("k", "kk"),
    ("k", "ks"),
    ("n", "n"),
    ("n", "nj"),
    ("n", "n"),
    ("t", "d"),
    ("l", "r"),
    ("k", "lg"),
    ("m", "lm"),
    ("l", "lb"),
    ("l", "ls"),
    ("l", "lt"),
    ("p", "lp"),
    ("l", "r"),
    ("m", "m"),
    ("p", "b"),
    ("p", "ps"),
    ("t", "s"),
    ("t", "ss"),
    ("ng", "ng"),
    ("t", "j"),
    ("t", "ch"),
    ("k", "k"),
    ("t", "t"),
    ("p", "p"),
    ("", ""),
];
/// Those that end with a ㅎ, which makes the next consonant a breathed one.
const BREATHED: [usize; 3] = [6, 15, 27];
/// ㄷ, ㅈ and ㅌ at the end, and ㅎ and the vowel ㅣ.
const D: usize = 7;
const J: usize = 22;
const T: usize = 25;
const H: usize = 18;
const I: usize = 20;

/// The beginning, the vowel and the end of a syllable.
fn parts(letter: char) -> Option<(usize, usize, usize)> {
    let at = u32::from(letter)
        .checked_sub(0xac00)
        .filter(|at| *at < 11_172)?;
    let at = usize::try_from(at).ok()?;
    Some((at / 588, at % 588 / 28, at % 28))
}

/// Writes a whole word of these syllables. Returns how many letters it has.
pub(super) fn write(rest: &[char], written: &mut String) -> Option<usize> {
    let word: Vec<_> = rest.iter().map_while(|letter| parts(*letter)).collect();
    let mut first = word
        .first()
        .and_then(|(first, ..)| FIRST.get(*first).copied())?;
    for (at, (_, vowel, last)) in word.iter().enumerate() {
        written.push_str(first);
        written.push_str(VOWELS.get(*vowel).copied().unwrap_or_default());
        let (end, begin) = match word.get(at + 1) {
            None => (LAST.get(*last).map_or("", |(end, _)| *end), ""),
            Some((next, vowel, _)) => between(*last, *next, *vowel),
        };
        written.push_str(end);
        first = begin;
    }
    Some(word.len())
}

/// How the end of a syllable and the beginning of the next are written.
fn between(last: usize, next: usize, vowel: usize) -> (&'static str, &'static str) {
    let (end, over) = LAST.get(last).copied().unwrap_or_default();
    let first = FIRST.get(next).copied().unwrap_or_default();
    if first.is_empty() {
        return match last {
            D if vowel == I => ("", "j"),
            T if vowel == I => ("", "ch"),
            _ => ("", over),
        };
    }
    if next == H {
        match last {
            J => return ("", "ch"),
            D | T if vowel == I => return ("", "ch"),
            _ => {}
        }
    }
    if BREATHED.contains(&last) {
        let breathed = match first {
            "g" => "k",
            "d" => "t",
            "j" => "ch",
            "n" if end.is_empty() => return ("n", "n"),
            other => other,
        };
        if breathed != first {
            return (end, breathed);
        }
    }
    match (end, first) {
        ("k", "n" | "r") | ("ng", "r") => ("ng", "n"),
        ("k", "m") => ("ng", "m"),
        ("t", "n" | "r") => ("n", "n"),
        ("t", "m") => ("n", "m"),
        ("p", "n" | "r") | ("m", "r") => ("m", "n"),
        ("p", "m") => ("m", "m"),
        ("n", "r") | ("l", "n" | "r") => ("l", "l"),
        _ => (end, first),
    }
}
