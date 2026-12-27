//! Lines in Latin letters, for whoever sings along without reading the script they are written in.
//!
//! Only what can be read by published rules is written, without a dictionary: Korean by the Revised
//! Romanization of the National Institute of Korean Language (2000), kana by Hepburn, Russian by
//! BGN/PCGN (1947) and Greek by ELOT 743 (ISO 843). How a Chinese character is read depends on the
//! word it is in, so a line with one is left out, and so is one with letters of any other script: a
//! line that is written by half helps nobody.

mod greek;
mod kana;
mod korean;
mod russian;

/// The line in Latin letters. `None` if it is written in them already, or if some of it cannot be
/// read by rules.
pub fn latin(line: &str) -> Option<String> {
    let letters: Vec<char> = line.chars().collect();
    let mut written = String::with_capacity(2 * line.len());
    let mut at = 0;
    let mut is_other = false;
    while let Some(rest) = letters.get(at..).filter(|rest| !rest.is_empty()) {
        let before = letters.get(..at).unwrap_or_default();
        let taken = korean::write(rest, &mut written)
            .or_else(|| kana::write(before, rest, &mut written))
            .or_else(|| russian::write(before, rest, &mut written))
            .or_else(|| greek::write(before, rest, &mut written));
        if let Some(taken) = taken {
            is_other = true;
            at += taken;
        } else {
            let letter = *rest.first()?;
            if letter.is_alphabetic() && !is_latin(letter) {
                return None;
            }
            written.push(plain(letter));
            at += 1;
        }
    }
    is_other.then_some(written)
}

/// The Latin letters, with accents and in the wide forms of East Asian type.
fn is_latin(letter: char) -> bool {
    matches!(
        letter,
        'a'..='z' | 'A'..='Z' | 'ª' | 'º' | '\u{c0}'..='\u{24f}' | '\u{1e00}'..='\u{1eff}'
            | '\u{ff21}'..='\u{ff3a}' | '\u{ff41}'..='\u{ff5a}'
    )
}

/// Marks and wide letters as they are written among Latin ones.
fn plain(letter: char) -> char {
    match letter {
        '、' => ',',
        '。' => '.',
        '・' | '\u{3000}' => ' ',
        '「' | '」' | '『' | '』' => '"',
        '〜' => '~',
        '\u{ff01}'..='\u{ff5e}' => {
            char::from_u32(u32::from(letter) - 0xff01 + 0x21).unwrap_or(letter)
        }
        other => other,
    }
}

/// Adds what a letter is written as, in capitals as that is: "Щ" is "Shch" in "Щит" and "SHCH" in
/// "ЩИТ".
fn push(written: &mut String, text: &str, before: &[char], letter: char, after: Option<&char>) {
    if !letter.is_uppercase() {
        written.push_str(text);
        return;
    }
    let is_loud = |letter: Option<&char>| letter.is_some_and(|letter| letter.is_uppercase());
    let is_quiet = |letter: Option<&char>| letter.is_some_and(|letter| letter.is_lowercase());
    if is_loud(after) || (is_loud(before.last()) && !is_quiet(after)) {
        written.push_str(&text.to_uppercase());
    } else {
        let mut letters = text.chars();
        written.extend(letters.next().into_iter().flat_map(char::to_uppercase));
        written.push_str(letters.as_str());
    }
}

#[cfg(test)]
mod tests;
