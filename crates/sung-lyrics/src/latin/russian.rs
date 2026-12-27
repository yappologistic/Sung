//! Russian by BGN/PCGN. Other languages with these letters have rules of their own, and a line with
//! a letter that Russian does not have is not read.

use super::push;

/// Writes a letter. Returns how many it takes.
pub(super) fn write(before: &[char], rest: &[char], written: &mut String) -> Option<usize> {
    let letter = *rest.first()?;
    let lower = |letter: char| letter.to_lowercase().next().unwrap_or(letter);
    let last = before.last().map(|letter| lower(*letter));
    // At the beginning of a word, after a vowel and after й, ъ and ь there is a "y" before it.
    let opens = last.is_none_or(|last| !last.is_alphabetic() || "аеёиоуыэюяйъь".contains(last));
    let text = match lower(letter) {
        'а' => "a",
        'б' => "b",
        'в' => "v",
        'г' => "g",
        'д' => "d",
        'е' if opens => "ye",
        'е' | 'э' => "e",
        'ё' if opens => "yë",
        'ё' => "ë",
        'ж' => "zh",
        'з' => "z",
        'и' => "i",
        'й' | 'ы' => "y",
        'к' => "k",
        'л' => "l",
        'м' => "m",
        'н' => "n",
        'о' => "o",
        'п' => "p",
        'р' => "r",
        'с' => "s",
        'т' => "t",
        'у' => "u",
        'ф' => "f",
        'х' => "kh",
        'ц' => "ts",
        'ч' => "ch",
        'ш' => "sh",
        'щ' => "shch",
        'ъ' => "”",
        'ь' => "’",
        'ю' => "yu",
        'я' => "ya",
        _ => return None,
    };
    push(written, text, before, letter, rest.get(1));
    Some(1)
}
