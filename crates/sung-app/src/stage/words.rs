//! One line of the words at a time, as large as the window has room for, and the next one small
//! beneath it. When that is sung it grows into the place of the one before.
//!
//! Without words that carry times the title stands there, and the artist beneath.

use rune::{El, Span, TextStyle, el, text};
use sung_model::Track;
use sung_theme::{Theme, metrics, motion, space};

use crate::App;
use crate::sweep::{Place, Setting, Which};

/// The sizes a line can have, in points. Between two of them nobody would tell the difference, and
/// each new one has all its letters drawn.
const SIZES: [f32; 17] = [
    160.0, 144.0, 128.0, 112.0, 100.0, 90.0, 80.0, 72.0, 64.0, 56.0, 48.0, 42.0, 36.0, 32.0, 28.0,
    24.0, 20.0,
];
/// The height of a line of text to its size. Large type is set close.
const LEADING: f32 = 1.1;
/// The size of the line that comes next and the lines of room it has, on a wide window and on a
/// narrow one. It wraps as it will when it is sung, and is smaller where that takes more room.
const NEXT: [(f32, f32); 2] = [(28.0, 2.0), (22.0, 4.0)];
/// The bold of [`LYRIC`](sung_theme::type_scale::LYRIC).
const WEIGHT: f32 = 700.0;
/// What a line may be wider than it was reckoned: letters that lean on one another only make it
/// narrower.
const SPARE: f32 = 0.98;

/// How wide the letters from space to tilde are in the bold of Google Sans Flex, in thousandths of
/// their size: the widest of its optical sizes from 18 to 144.
const WIDTHS: [u16; 95] = [
    220, 362, 430, 678, 626, 864, 702, 257, 366, 366, 467, 594, 281, 330, 281, 388, 661, 424, 569,
    570, 614, 588, 594, 524, 596, 594, 281, 281, 594, 594, 594, 558, 892, 704, 648, 712, 724, 596,
    562, 792, 748, 308, 568, 692, 558, 949, 744, 814, 633, 814, 658, 601, 585, 690, 688, 1006, 700,
    690, 600, 414, 412, 414, 514, 550, 440, 597, 648, 572, 646, 588, 390, 644, 622, 285, 285, 592,
    278, 952, 622, 621, 648, 646, 436, 514, 415, 622, 570, 817, 548, 563, 510, 404, 313, 404, 594,
];

/// How wide a letter is, in shares of its size. What is not in the table is taken for a wide one,
/// or for a square where the script has those.
fn wide(letter: char) -> f32 {
    let at = u32::from(letter).checked_sub(32);
    let known = at.and_then(|at| usize::try_from(at).ok());
    match known.and_then(|at| WIDTHS.get(at)) {
        Some(width) => f32::from(*width) / 1000.0,
        // Han, kana, hangul and what stands with them.
        None if u32::from(letter) >= 0x1100 => 1.0,
        None => 0.75,
    }
}

/// Whether a line may end after this letter without a space: scripts that write none.
fn breaks(letter: char) -> bool {
    u32::from(letter) >= 0x2e80
}

/// How many lines `words` take at `size` in a room `width` wide. `None` if one word alone is wider.
fn lines(words: &str, size: f32, width: f32) -> Option<usize> {
    let room = width * SPARE / size;
    let space = wide(' ');
    let (mut lines, mut used) = (1, 0.0_f32);
    for word in words.split_whitespace() {
        let mut gap = if used > 0.0 { space } else { 0.0 };
        let long: f32 = word.chars().map(wide).sum();
        if used + gap + long <= room {
            used += gap + long;
            continue;
        }
        if !word.chars().any(breaks) {
            if long > room {
                return None;
            }
            lines += 1;
            used = long;
            continue;
        }
        for letter in word.chars() {
            if used + gap + wide(letter) > room {
                lines += 1;
                used = 0.0;
            }
            used += gap + wide(letter);
            gap = 0.0;
        }
    }
    Some(lines)
}

/// The largest size at which `words` fit into a room, and how high they are there. What fits at no
/// size has the least one, and is cut where the room ends.
fn fit(words: &str, [width, height]: [f32; 2]) -> (f32, f32) {
    let high = |size: f32, lines: usize| {
        let lines = u16::try_from(lines).unwrap_or(u16::MAX);
        (size * LEADING).round() * f32::from(lines)
    };
    let [.., least] = SIZES;
    for size in SIZES {
        if let Some(lines) = lines(words, size, width)
            && high(size, lines) <= height
        {
            return (size, high(size, lines));
        }
    }
    (least, height)
}

/// How many lines `tall` high there is room for, and one where there is none.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a number of lines, and at least one"
)]
fn as_many(room: f32, tall: f32) -> usize {
    (room / tall).floor().max(1.0) as usize
}

/// What a line says while nothing is sung in it.
const PAUSE: &str = "\u{2022} \u{2022} \u{2022}";

/// The room the lines have.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Area {
    /// From the left of the window, and the width.
    pub(crate) left: f32,
    pub(crate) width: f32,
    /// From the top, and the height.
    pub(crate) top: f32,
    pub(crate) height: f32,
    /// The size of the line that comes next, and how many lines of it there is room for.
    pub(crate) next: (f32, f32),
    /// What stays free above and below them, and between the two.
    pub(crate) around: f32,
    pub(crate) between: f32,
}

impl Area {
    /// How much the line that comes next takes of the height.
    pub(crate) fn below(&self) -> f32 {
        let (size, lines) = self.next;
        lines * (size * LEADING).round()
    }
}

/// The line, and the one after it, on the page.
pub(super) fn view(app: &App, t: &Theme, track: &Track, beside: f32) -> El {
    let layout = app.layout.get();
    let edge = layout.class.margin().max(if layout.compact() {
        space::XL
    } else {
        space::HUGE
    });
    let taken = if beside > 0.0 {
        beside + space::HUGE
    } else {
        0.0
    };
    let top = metrics::HEADER;
    let area = Area {
        left: edge,
        width: layout.width - 2.0 * edge - taken,
        top,
        height: layout.height - top - layout.floating(),
        next: if layout.compact() { NEXT[1] } else { NEXT[0] },
        around: space::XL,
        between: space::HUGE,
    };
    sung(app, t, track, &area)
}

/// The line that is sung as large as fits into `area`, and the one after it.
pub(crate) fn sung(app: &App, t: &Theme, track: &Track, area: &Area) -> El {
    let (width, room, top) = (area.width.max(1.0), area.height, area.top);
    let (next_size, below) = (area.next.0, area.below());
    let most = (room - below - area.between - 2.0 * area.around).max(next_size);

    let words = crate::verses::words(app).filter(|words| words.timed());
    let line = |at: usize| words.and_then(|words| words.lines.get(at));
    let sung = |at: usize| line(at).map_or("", |line| line.text.trim());
    let mut shown: Vec<(String, String, Stands)> = Vec::new();
    let begin = words.and_then(|words| {
        let mut all = words.lines.iter();
        all.position(|line| !line.text.trim().is_empty())
    });
    if let (Some(words), Some(begin)) = (words, begin) {
        let count = words.lines.len();
        let next = match app.line {
            None => Some(begin),
            Some(now) => (now + 1..count).find(|at| !sung(*at).is_empty()),
        };
        if let Some(now) = app.line {
            if let Some(before) = (0..now).rfind(|at| !sung(*at).is_empty()) {
                shown.push((
                    format!("line {before}"),
                    sung(before).to_owned(),
                    Stands::Gone,
                ));
            }
            let quiet = sung(now).is_empty() || app.silence.is_some();
            if quiet {
                let left = app.silence.map(|left| left.to_string());
                let gone = !sung(now).is_empty();
                if gone {
                    shown.push((format!("line {now}"), sung(now).to_owned(), Stands::Gone));
                }
                shown.push((
                    format!("pause {now}"),
                    left.unwrap_or_else(|| PAUSE.to_owned()),
                    Stands::Now,
                ));
            } else {
                shown.push((format!("line {now}"), sung(now).to_owned(), Stands::Now));
            }
        } else {
            shown.push(("title".to_owned(), track.title.to_string(), Stands::Now));
        }
        if let Some(next) = next {
            shown.push((format!("line {next}"), sung(next).to_owned(), Stands::Next));
        }
    } else {
        shown.push(("title".to_owned(), track.title.to_string(), Stands::Now));
        shown.push(("artist".to_owned(), track.artist_line(), Stands::Next));
    }

    // What is lit of the line that is sung, for who wants its words to light up one by one.
    let by_word = app.lights_words() && app.silence.is_none();
    let lit = app.line.and_then(line).filter(|_| by_word).map(|line| {
        let before = line.text.len() - line.text.trim_start().len();
        line.sung(app.beat).saturating_sub(before)
    });
    let swept = app.line.filter(|_| app.silence.is_none());
    let swept = swept.filter(|line| app.is_swept(*line));

    let now = shown.iter().find(|(_, _, stands)| *stands == Stands::Now);
    let now = now.map_or(0.0, |(_, words, _)| fit(words, [width, most]).1);
    // The two together stand a little above the middle, where a page is looked at first.
    let middle = top + ((room - now - below - area.between) * 0.5).max(0.0);
    let lines = shown.into_iter().map(|(key, words, stands)| {
        let (size, high) = fit(&words, [width, most]);
        let small = (next_size / size).min(below / high.max(1.0)).min(1.0);
        let (y, scale, opacity) = match stands {
            Stands::Gone => (middle - high * 0.5, 1.0, 0.0),
            Stands::Now => (middle, 1.0, 1.0),
            Stands::Next => (middle + now + area.between, small, QUIET),
        };
        let ink = if stands == Stands::Next {
            t.on_surface_variant
        } else {
            t.on_surface
        };
        let still = lit.filter(|lit| stands == Stands::Now && *lit < words.len());
        let still = still.map(|lit| Span::new(lit, words.len()).color(t.on_surface_variant));
        let tall = (size * LEADING).round();
        let style = TextStyle::new(size, WEIGHT).lh(tall).tracking(0.0);
        let line = text(words.clone())
            .spans(still.into_iter().collect::<Vec<_>>())
            .font(style)
            .color(ink)
            .wrap()
            .max_lines(as_many(most, tall))
            .w(width);
        let line = match swept.filter(|_| stands == Stands::Now) {
            Some(line_at) => {
                let which = Which {
                    place: Place::Stage,
                    line: line_at,
                    voice: None,
                };
                let setting = Setting::whole(&words, style, false);
                let inks = [t.on_surface, t.on_surface_variant];
                app.swept(which, &words, setting, inks, line)
            }
            None => line,
        };
        let line = el()
            .key(format!("stage {key}"))
            .absolute(area.left, y)
            .w(width)
            .origin(0.0, 0.0)
            .scale(scale)
            .opacity(opacity)
            .motion(motion::DEFAULT_EFFECTS)
            .frame_motion(motion::DEFAULT_SPATIAL)
            .transition(motion::fade())
            .child(line);
        if stands == Stands::Gone {
            line.a11y_hidden().inert()
        } else {
            line
        }
    });
    let lines = el()
        .key(format!("stage words {}", track.id.0))
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .clip_rounded(0.0)
        .transition(motion::through())
        .children(lines);
    el().w_full().h_full().child(lines)
}

/// Its own colour is quiet enough.
const QUIET: f32 = 1.0;

/// Where a line is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stands {
    /// Sung, and out of sight.
    Gone,
    /// Being sung.
    Now,
    /// Small beneath it.
    Next,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_as_large_as_fits_and_no_larger() {
        let room = [1300.0, 520.0];
        for words in [
            "Oh",
            "And I will always love the way you never look around",
            "Supercalifragilisticexpialidocious even though the sound of it",
            "\u{6c38}\u{9060}\u{306e}\u{5149}\u{304c}\u{7a93}\u{306e}\u{5916}\u{306b}\u{898b}\u{3048}\u{308b}",
        ] {
            let (size, high) = fit(words, room);
            assert!(high <= room[1], "{words} is {high} high");
            assert!(lines(words, size, room[0]).is_some());
            let larger = SIZES.iter().rev().find(|other| **other > size);
            if let Some(larger) = larger {
                let more = lines(words, *larger, room[0]);
                let taller = |lines: usize| {
                    let lines = u16::try_from(lines).unwrap();
                    (larger * LEADING).round() * f32::from(lines) > room[1]
                };
                assert!(more.is_none_or(taller), "{words} would fit at {larger}");
            }
        }
        assert_eq!(fit("Oh", room).0, 160.0);
    }

    #[test]
    fn whatever_the_words_are_there_is_a_size() {
        for words in [
            "",
            " ",
            &"a".repeat(5000),
            &"word ".repeat(900),
            "\u{202e}\u{0}",
        ] {
            for room in [[1.0, 1.0], [300.0, 100.0], [5000.0, 3000.0], [0.0, -5.0]] {
                let (size, high) = fit(words, room);
                assert!(SIZES.contains(&size) && high.is_finite());
            }
        }
    }
}
