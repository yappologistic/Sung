use std::time::{Duration, Instant};

use sung_lyrics::{parse, shift};
use sung_model::LyricLine;

/// Start and end in milliseconds, and the words.
fn read(text: &str) -> Vec<(u128, u128, String)> {
    parse(text, Some(Duration::from_secs(60)))
        .iter()
        .map(|line| {
            let at = |at: Option<Duration>| at.map_or(u128::MAX, |at| at.as_millis());
            (at(line.start), at(line.end), line.text.to_string())
        })
        .collect()
}

#[test]
fn lines_are_sorted_end_at_the_next_and_repeat_by_stamp() {
    let text = "\u{feff}[ar:Someone]\n[00:10.5][00:01.25] chorus \r\n[00:05.123]verse\n[1:00]";
    assert_eq!(
        read(text),
        [
            (1_250, 5_123, "chorus".into()),
            (5_123, 10_500, "verse".into()),
            (10_500, 60_000, "chorus".into()),
            (60_000, 65_000, String::new()),
        ]
    );
}

#[test]
fn an_offset_moves_everything_and_nothing_starts_before_the_song() {
    let text = "[offset: +500]\n[00:00.20]a\n[00:02.00]b";
    let starts: Vec<u128> = read(text).iter().map(|line| line.0).collect();
    assert_eq!(starts, [0, 1500]);
    let mut lines = parse(text, None);
    shift(&mut lines, -2000);
    assert_eq!(lines[1].start, Some(Duration::ZERO));
    shift(&mut lines, 700);
    assert_eq!(lines[1].start, Some(Duration::from_millis(700)));
}

/// The words of a line as they light up, with the milliseconds at which each part does.
fn beats(text: &str) -> Vec<(u128, String)> {
    let lines = parse(text, None);
    let line = lines.first().unwrap();
    let parts = line.beats.iter().scan(0, |from, beat| {
        let part = line.text.get(*from..beat.end).unwrap().to_owned();
        *from = beat.end;
        Some((beat.start.as_millis(), part))
    });
    parts.collect()
}

fn part(at: u128, text: &str) -> (u128, String) {
    (at, text.to_owned())
}

#[test]
fn a_translation_joins_its_line_and_words_keep_their_times() {
    let text = "[00:01.00]<00:01.00>un <00:01.50>deux\n[00:01.00]one two\n[00:03.00]a < b";
    let words: Vec<String> = read(text).into_iter().map(|line| line.2).collect();
    assert_eq!(words, ["un deux\none two", "a < b"]);
    assert_eq!(beats(text), [part(1000, "un "), part(1500, "deux")]);
}

#[test]
fn times_stand_before_a_word_or_a_syllable_or_after_the_last_one() {
    // Spaces on both sides of a time are one, and a time after the last word ends it.
    let text = "[00:01.00]<00:01.00> Ha<00:01.20>le <00:01.40> lu <00:02.00>";
    assert_eq!(read(text)[0].2, "Hale lu");
    let parts = [part(1000, "Ha"), part(1200, "le "), part(1400, "lu")];
    assert_eq!(beats(text), parts);
    // What has none before it begins with the line.
    let text = "[00:01.00]one <00:01.70>two";
    assert_eq!(beats(text), [part(1000, "one "), part(1700, "two")]);
}

/// Some write them in the brackets of the lines, and all may say when the last word is over.
#[test]
fn times_in_square_brackets_are_times_and_the_last_one_ends_the_word() {
    let text = "[00:01.00]Low [00:01.50]tide <00:02.00>\n[00:09.00]Oh<00:09.40>";
    assert_eq!(read(text)[0].2, "Low tide");
    assert_eq!(beats(text), [part(1000, "Low "), part(1500, "tide")]);
    let lines = parse(text, None);
    let stops = |line: usize| -> Vec<Option<Duration>> {
        lines[line].beats.iter().map(|beat| beat.stop).collect()
    };
    assert_eq!(stops(0), [None, Some(Duration::from_secs(2))]);
    assert_eq!(stops(1), [Some(Duration::from_millis(9400))]);
    // Brackets that hold no time are words.
    assert_eq!(read("[00:01.00]Oh [x2] yes")[0].2, "Oh [x2] yes");
}

#[test]
fn a_line_without_times_for_its_words_gets_none() {
    for text in [
        "[00:01.00]one two",
        "[00:01.00]<00:01.00>one two",
        // Backwards.
        "[00:01.00]<00:03.00>one <00:02.00>two",
        "[00:01.00]one <b> two",
        "one two",
    ] {
        assert_eq!(beats(text), [], "{text}");
    }
}

#[test]
fn the_times_of_words_move_with_their_line() {
    // A chorus is written once, and an offset has everything sooner.
    let text = "[offset:+500]\n[00:01.00][01:01.00]<00:01.00>one <00:01.50>two";
    let mut lines = parse(text, None);
    let starts = |lines: &[LyricLine]| -> Vec<u128> {
        let beats = lines.iter().flat_map(|line| line.beats.iter());
        beats.map(|beat| beat.start.as_millis()).collect()
    };
    assert_eq!(starts(&lines), [500, 1000, 60_500, 61_000]);
    shift(&mut lines, -700);
    assert_eq!(starts(&lines), [0, 300, 59_800, 60_300]);
}

/// Whatever is between them, the parts together are the line, and no time is made up.
#[test]
fn any_line_is_the_sum_of_its_parts() {
    let pieces = [
        "<00:01.00>",
        "<00:02.10>",
        "<00:01.50>",
        " ",
        "one",
        "é",
        "<",
        ">",
        "日本",
        "<x>",
    ];
    // Every row of five of these.
    for number in 0..pieces.len().pow(5) {
        let picked = (0..5).map(|place| pieces[number / pieces.len().pow(place) % pieces.len()]);
        let words: String = picked.collect();
        let text = format!("[00:01.00]{words}");
        for line in parse(&text, None) {
            let mut ends = line.beats.iter().map(|beat| beat.end);
            assert!(ends.clone().is_sorted_by(|a, b| a < b), "{words}");
            assert!(ends.clone().all(|end| line.text.is_char_boundary(end)));
            assert!(line.beats.is_sorted_by_key(|beat| beat.start), "{words}");
            if let Some(end) = ends.next_back() {
                assert_eq!(end, line.text.len(), "{words}");
                assert!(line.beats.len() <= words.matches("<00:").count() + 1);
            }
        }
    }
}

#[test]
fn text_without_times_is_plain_lines() {
    let lines = parse("[ti:Song]\n\n[Chorus]\nla la\n\nla\n\n", None);
    let words: Vec<&str> = lines.iter().map(|line| &*line.text).collect();
    assert_eq!(words, ["[Chorus]", "la la", "", "la"]);
    assert!(lines.iter().all(|line| line.start.is_none()));
}

#[test]
fn what_is_not_lyrics_gives_nothing() {
    for text in [
        "",
        "[00:01.00]\n[00:02.00]",
        "[ar:Someone]",
        &"x".repeat(300_000),
    ] {
        assert!(parse(text, None).is_empty(), "{text:.20}");
    }
    // Not times: no such second, no digits, a sign.
    for text in [
        "[00:75.00]a",
        "[aa:bb]a",
        "[-1:00]a",
        "[00:1.2.3]a",
        "[00:01",
    ] {
        assert!(
            parse(text, None).iter().all(|line| line.start.is_none()),
            "{text}"
        );
    }
    let too_many = parse(&"[00:01.00]a\n".repeat(5000), None);
    assert_eq!(too_many.len(), 0);
}

/// A small file cannot be written so that reading it takes minutes or fills the memory.
#[test]
fn a_file_made_to_do_harm_does_none() {
    // One line of words with thousands of times would be there thousands of times.
    let many = format!("{}{}", "[00:01.00]".repeat(3_900), "x".repeat(200_000));
    assert_eq!(parse(&many, None).len(), 0);
    let more = "[00:01.00]".repeat(20_000) + "x";
    assert_eq!(parse(&more, None).len(), 0);
    // A chorus that is sung often is no such file.
    let chorus = format!("{}{}", "[00:01.00]".repeat(30), "la ".repeat(100));
    assert_eq!(parse(&chorus, None).len(), 1);

    let begin = Instant::now();
    let open = format!("[00:01.00]{}", "<".repeat(200_000));
    assert_eq!(parse(&open, None)[0].text.len(), 200_000);
    assert!(
        begin.elapsed() < Duration::from_secs(2),
        "{:?}",
        begin.elapsed()
    );

    for end in [i64::MIN, i64::MAX] {
        let mut lines = parse(&format!("[offset:{end}]\n[999:59.99]a\n[00:00.00]b"), None);
        assert_ne!(lines.len(), 0);
        for by in [i64::MIN, i64::MAX, 1] {
            shift(&mut lines, by);
        }
    }
}

/// Whatever a file says, its lines are in order, none ends before it starts, and there are no more
/// than the file has bytes for.
#[test]
fn any_text_gives_lines_in_order() {
    let pieces = [
        "[00:01.00]",
        "[999:59.999]",
        "[1:2]",
        "[offset:-9000]",
        "[offset:+70]",
        "[ar:x]",
        "<00:01.0>",
        "<",
        ">",
        "[",
        "]",
        ":",
        " ",
        "\n",
        "\n",
        "\r",
        "word",
        "\u{feff}",
        "\u{1f3b5}",
        "0",
    ];
    let mut dice = 1_u64;
    for _ in 0..20_000 {
        let mut text = String::new();
        for _ in 0..12 {
            dice = dice.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(11);
            let piece = usize::try_from(dice >> 33).unwrap() % pieces.len();
            text.push_str(pieces[piece]);
        }
        let lines = parse(&text, Some(Duration::from_secs(2)));
        assert!(lines.len() <= text.len(), "{text:?}");
        let timed = lines.iter().filter(|line| line.start.is_some()).count();
        assert!(timed == 0 || timed == lines.len(), "{text:?}");
        for line in lines.iter().filter(|_| timed > 0) {
            assert!(line.start < line.end, "{text:?}");
        }
        for pair in lines.windows(2).filter(|_| timed > 0) {
            assert!(
                pair[0].end == pair[1].start && pair[0].start < pair[1].start,
                "{text:?}"
            );
        }
    }
}
