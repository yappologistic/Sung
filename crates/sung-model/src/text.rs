//! Comparing words as a person does who types them, and writing bytes as text.

use std::fmt::Write as _;

/// The words of `text` in small letters, without accents, one space between them: "Björk  Živá"
/// becomes "bjork ziva". Two texts that a person would call the same fold to the same. Only Latin
/// letters lose their accents; others are kept as they are.
pub fn fold(text: &str) -> String {
    let mut folded = String::with_capacity(text.len());
    for word in text.split_whitespace() {
        if !folded.is_empty() {
            folded.push(' ');
        }
        for letter in word.chars().flat_map(char::to_lowercase) {
            match plain(letter) {
                Some(plain) => folded.push_str(plain),
                None => folded.push(letter),
            }
        }
    }
    folded
}

/// Whether every word of `words` is somewhere in `text`. Both are folded.
pub fn has_words(text: &str, words: &str) -> bool {
    words.split(' ').all(|word| text.contains(word))
}

/// What a small letter of Latin-1 and Latin Extended-A is without its accent. A combining accent
/// is nothing at all.
fn plain(letter: char) -> Option<&'static str> {
    Some(match letter {
        '\u{300}'..='\u{36f}' => "",
        'à'..='å' | 'ā' | 'ă' | 'ą' | 'ǎ' => "a",
        'æ' => "ae",
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
        'ď' | 'đ' | 'ð' => "d",
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
        'ĥ' | 'ħ' => "h",
        'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
        'ĵ' => "j",
        'ķ' => "k",
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
        'ñ' | 'ń' | 'ņ' | 'ň' => "n",
        'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => "o",
        'œ' => "oe",
        'ŕ' | 'ŗ' | 'ř' => "r",
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => "s",
        'ß' => "ss",
        'ţ' | 'ť' | 'ŧ' | 'ț' => "t",
        'þ' => "th",
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
        'ŵ' => "w",
        'ý' | 'ÿ' | 'ŷ' => "y",
        'ź' | 'ż' | 'ž' => "z",
        // The two ways of writing it on a keyboard and in print.
        '\u{2019}' => "'",
        _ => return None,
    })
}

/// Bytes as two digits each, as checksums are written.
pub fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        // Writing to a string cannot fail.
        let _ = write!(out, "{byte:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_have_two_digits_each() {
        assert_eq!(hex(&[0, 9, 0xab, 0xff]), "0009abff");
    }

    #[test]
    fn what_is_typed_finds_what_is_written() {
        for (written, typed) in [
            ("Beyoncé", "beyonce"),
            ("  Sigur   RÓS ", "sigur ros"),
            ("Mötley Crüe", "motley crue"),
            ("Dvořák", "DVORAK"),
            ("Don\u{2019}t", "don't"),
            ("Cafe\u{301}", "café"),
            ("İstanbul", "istanbul"),
            ("Ænima", "aenima"),
        ] {
            assert_eq!(fold(written), fold(typed), "{written}");
        }
        assert_eq!(fold("東京 事変"), "東京 事変");
        let title = fold("The Long Drive North");
        assert!(has_words(&title, &fold("north long")));
        assert!(!has_words(&title, &fold("north south")));
        assert!(has_words(&title, ""));
    }
}
