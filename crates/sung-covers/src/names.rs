//! Whether two names are the same one.

/// The letters and digits of a name, one space between its words, without accents and capitals.
/// The shops and the uploaders of the world agree on that much.
pub(crate) fn plain(name: &str) -> String {
    let folded = sung_model::fold(name);
    let words = folded.split(|letter: char| !letter.is_alphanumeric());
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    words.join(" ")
}

/// A title without what only says how it is presented: "(Official Video)", "(Lyrics)". "(Live)" and
/// "(Remix)" stay, because those are other recordings.
pub(crate) fn title(title: &str) -> String {
    const LABELS: [&str; 7] = [
        "official video",
        "official music video",
        "official audio",
        "official music audio",
        "lyric",
        "lyrics",
        "lyric video",
    ];
    let mut kept = String::with_capacity(title.len());
    let mut rest = title;
    while let Some(open) = rest.find(['(', '[']) {
        let (before, from) = rest.split_at(open);
        kept.push_str(before);
        let inside = from.get(1..).unwrap_or_default();
        let end = inside.find([')', ']']);
        let label = end.and_then(|end| inside.get(..end)).map(plain);
        match (label, end) {
            (Some(label), Some(end)) if LABELS.contains(&&*label) => {
                kept.push(' ');
                rest = inside.get(end + 1..).unwrap_or_default();
            }
            _ => {
                kept.push(' ');
                rest = inside;
            }
        }
    }
    kept.push_str(rest);
    plain(&kept)
}

/// The artist of a channel that `YouTube` made by itself: "Elbow - Topic" is Elbow.
pub(crate) fn artist(name: &str) -> &str {
    let end = name.len().saturating_sub(" - topic".len());
    match name.get(end..) {
        Some(last) if last.eq_ignore_ascii_case(" - topic") => name.get(..end).unwrap_or(name),
        _ => name,
    }
}

/// An album without the name of its edition, in which the songs of the first one are again.
pub(crate) fn album(title: &str) -> String {
    const EDITIONS: [&str; 5] = [
        "deluxe",
        "deluxe edition",
        "deluxe video album",
        "expanded edition",
        "expanded",
    ];
    let title = title.trim_end();
    let bare = title.strip_suffix([')', ']']).and_then(|title| {
        let (before, inside) = title.rsplit_once(['(', '['])?;
        EDITIONS.contains(&&*plain(inside)).then_some(before)
    });
    plain(bare.unwrap_or(title))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_labels_are_left_out_of_a_title() {
        for (written, same) in [
            ("Hurt (Official Music Video)", "hurt"),
            ("Hurt [Lyrics] ", "Hurt"),
            ("Don\u{2019}t Stop", "dont stop"),
        ] {
            let same = plain(same);
            assert_eq!(title(written).replace(' ', ""), same.replace(' ', ""));
        }
        assert_ne!(title("Hurt (Live)"), title("Hurt"));
        assert_ne!(title("Hurt (Remix)"), title("Hurt"));
        assert_eq!(title("(((("), "");
        assert_eq!(title("Hurt ("), "hurt");
        assert_eq!(title("(Official Video"), "official video");
    }

    #[test]
    fn a_channel_is_its_artist() {
        assert_eq!(artist("Elbow - Topic"), "Elbow");
        assert_eq!(artist("Topic"), "Topic");
        assert_eq!(artist("東京"), "東京");
    }

    #[test]
    fn an_edition_is_the_album() {
        assert_eq!(album("After Hours (Deluxe)"), album("After Hours"));
        assert_eq!(album("After Hours [Expanded Edition]"), "after hours");
        assert_ne!(album("After Hours (Live)"), album("After Hours"));
        assert_eq!(album("(Deluxe)"), "");
    }
}
