//! Greek by ELOT 743, as passports have it: by sound and without accents.

use super::push;

/// A letter without its accent, and whether it has one, and whether two dots keep it from the vowel
/// before it.
fn bare(letter: char) -> (char, bool, bool) {
    match letter.to_lowercase().next().unwrap_or(letter) {
        'ά' => ('α', true, false),
        'έ' => ('ε', true, false),
        'ή' => ('η', true, false),
        'ί' => ('ι', true, false),
        'ό' => ('ο', true, false),
        'ύ' => ('υ', true, false),
        'ώ' => ('ω', true, false),
        'ϊ' => ('ι', false, true),
        'ϋ' => ('υ', false, true),
        'ΐ' => ('ι', true, true),
        'ΰ' => ('υ', true, true),
        'ς' => ('σ', false, false),
        other => (other, false, false),
    }
}

/// Writes a letter, or two that are one sound. Returns how many it takes.
pub(super) fn write(before: &[char], rest: &[char], written: &mut String) -> Option<usize> {
    let letter = *rest.first()?;
    let (first, is_stressed, _) = bare(letter);
    let second = rest.get(1).map(|letter| bare(*letter));
    let third = rest.get(2).map(|letter| bare(*letter).0);
    // An accent on the first of two vowels, or two dots on the second, parts them.
    let pair = second.filter(|(second, _, is_apart)| *second != 'υ' || !(is_stressed || *is_apart));
    let is_first = before.last().is_none_or(|letter| !letter.is_alphabetic());
    let is_last = third.is_none_or(|letter| !letter.is_alphabetic());
    let voiced = |quiet: &'static str, loud: &'static str| match third {
        Some(third) if third.is_alphabetic() && !"θκξπστφχψ".contains(third) => loud,
        _ => quiet,
    };
    let two = match (first, pair.map(|(second, ..)| second)) {
        ('α', Some('υ')) => voiced("af", "av"),
        ('ε', Some('υ')) => voiced("ef", "ev"),
        ('η', Some('υ')) => voiced("if", "iv"),
        ('ο', Some('υ')) => "ou",
        ('γ', Some('γ')) => "ng",
        ('γ', Some('ξ')) => "nx",
        ('γ', Some('χ')) => "nch",
        ('μ', Some('π')) if is_first || is_last => "b",
        _ => "",
    };
    if !two.is_empty() {
        push(written, two, before, letter, rest.get(1));
        return Some(2);
    }
    let one = match first {
        'α' => "a",
        'β' => "v",
        'γ' => "g",
        'δ' => "d",
        'ε' => "e",
        'ζ' => "z",
        'η' | 'ι' => "i",
        'θ' => "th",
        'κ' => "k",
        'λ' => "l",
        'μ' => "m",
        'ν' => "n",
        'ξ' => "x",
        'ο' | 'ω' => "o",
        'π' => "p",
        'ρ' => "r",
        'σ' => "s",
        'τ' => "t",
        'υ' => "y",
        'φ' => "f",
        'χ' => "ch",
        'ψ' => "ps",
        _ => return None,
    };
    push(written, one, before, letter, rest.get(1));
    Some(1)
}
