//! Kana by Hepburn. A long vowel is written as one where the kana have the mark for it: whether two
//! vowels beside each other are one long one depends on the word, so they stay as they are spelled.

/// The syllables, each with the consonant and the vowel. Those with a small ゃ, ゅ or ょ after them
/// are made from the consonant.
const SYLLABLES: &str = "\
    あa いi うu えe おo かka きki くku けke こko がga ぎgi ぐgu げge ごgo さsa しshi すsu せse そso \
    ざza じji ずzu ぜze ぞzo たta ちchi つtsu てte とto だda ぢji づzu でde どdo なna にni ぬnu ねne \
    のno はha ひhi ふfu へhe ほho ばba びbi ぶbu べbe ぼbo ぱpa ぴpi ぷpu ぺpe ぽpo まma みmi むmu \
    めme もmo やya ゆyu よyo らra りri るru れre ろro わwa ゐi ゑe をo ゔvu ゎwa";

/// Katakana as hiragana, which stand in the same order.
fn hiragana(letter: char) -> Option<char> {
    match letter {
        '\u{3041}'..='\u{3096}' | 'ー' => Some(letter),
        '\u{30a1}'..='\u{30f6}' => char::from_u32(u32::from(letter) - 0x60),
        _ => None,
    }
}

fn is_katakana(letter: char) -> bool {
    matches!(letter, '\u{30a1}'..='\u{30f6}')
}

/// A syllable by its own letter.
fn syllable(letter: char) -> Option<&'static str> {
    let mut all = SYLLABLES.split_whitespace();
    all.find_map(|one| one.strip_prefix(letter))
}

/// The syllable these begin with, and how many letters it takes.
fn read(rest: &[char]) -> Option<(String, usize)> {
    let letter = hiragana(*rest.first()?)?;
    let small = rest.get(1).and_then(|letter| hiragana(*letter));
    let Some(whole) = syllable(letter) else {
        // A small vowel that stands alone.
        let alone = match letter {
            'ぁ' => "a",
            'ぃ' => "i",
            'ぅ' => "u",
            'ぇ' => "e",
            'ぉ' => "o",
            'ゃ' => "ya",
            'ゅ' => "yu",
            'ょ' => "yo",
            'ゕ' => "ka",
            'ゖ' => "ke",
            _ => return None,
        };
        return Some((alone.to_owned(), 1));
    };
    let consonant = whole.trim_end_matches(['a', 'i', 'u', 'e', 'o']);
    let glide = match small {
        Some('ゃ') => "ya",
        Some('ゅ') => "yu",
        Some('ょ') => "yo",
        _ => "",
    };
    if !glide.is_empty() && !consonant.is_empty() {
        // "shi" and "ya" are "sha", "ki" and "ya" are "kya".
        let glide = match consonant {
            "sh" | "ch" | "j" => glide.trim_start_matches('y'),
            _ => glide,
        };
        return Some((format!("{consonant}{glide}"), 2));
    }
    let vowel = match small {
        Some('ぁ') => "a",
        Some('ぃ') => "i",
        Some('ぅ') => "u",
        Some('ぇ') => "e",
        Some('ぉ') => "o",
        _ => return Some((whole.to_owned(), 1)),
    };
    match (letter, consonant) {
        // "ウィ" is "wi". Another vowel is only drawn out.
        ('う', _) => Some((format!("w{vowel}"), 2)),
        (_, "") => Some((whole.to_owned(), 1)),
        _ => Some((format!("{consonant}{vowel}"), 2)),
    }
}

/// Writes a syllable. Returns how many letters it has.
pub(super) fn write(before: &[char], rest: &[char], written: &mut String) -> Option<usize> {
    let first = *rest.first()?;
    let letter = hiragana(first)?;
    // Japanese has no spaces. Where one kind of kana follows the other, a word begins.
    let last = before.last().copied();
    let is_seam = last.is_some_and(|last| {
        last != 'ー'
            && hiragana(last).is_some()
            && letter != 'ー'
            && is_katakana(last) != is_katakana(first)
    });
    let drawn = last == Some('ー') && !is_katakana(first) && letter != 'ー';
    if is_seam || drawn {
        written.push(' ');
    }
    match letter {
        'ー' => {
            let long = match written.chars().last() {
                Some('a') => 'ā',
                Some('i') => 'ī',
                Some('u') => 'ū',
                Some('e') => 'ē',
                Some('o') => 'ō',
                // Drawn out for longer than that.
                _ => return Some(1),
            };
            written.pop();
            written.push(long);
            Some(1)
        }
        'ん' => {
            let next = rest.get(1..).and_then(read);
            // "n'a" is two syllables and "na" one.
            let is_open =
                next.is_some_and(|(next, _)| next.starts_with(['a', 'i', 'u', 'e', 'o', 'y']));
            written.push_str(if is_open { "n'" } else { "n" });
            Some(1)
        }
        'っ' => {
            // It doubles the consonant after it, and at the end of a word nothing is heard.
            if let Some((next, _)) = rest.get(1..).and_then(read) {
                match next.chars().next() {
                    Some('c') => written.push('t'),
                    Some(first) if !"aiueon".contains(first) => written.push(first),
                    _ => {}
                }
            }
            Some(1)
        }
        _ => {
            let (text, taken) = read(rest)?;
            written.push_str(&text);
            Some(taken)
        }
    }
}
