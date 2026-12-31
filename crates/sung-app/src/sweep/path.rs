//! The way the light takes through a line as it is set: along the letters in the order they are
//! read in, from row to row, and from right to left where they run that way.
//!
//! The toolkit sets the line once more here, with the same fonts at the same width, and says where
//! each letter came to stand. All of it is in points from the upper left corner of the line.

use std::ops::Range;

use rune::TextStyle;
use rune::text::segmenter::grapheme_indices;
use rune::text::{Alignment, TextSystem};

/// The toolkit gives a line so many pixels more than it is wide, or rounding would break it.
const SLACK: f32 = 1.0 / 256.0;

/// Letters beside each other that run the same way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Run {
    /// Left, right, top and bottom.
    pub(crate) sides: [f32; 4],
    /// How long the way to its first letter is.
    pub(crate) from: f32,
    /// Whether the light goes through it from the right.
    pub(crate) is_leftward: bool,
}

/// A piece of the line that is set by itself. Pieces stand beside each other and wrap as words do.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Piece {
    /// What it has of the line, in bytes.
    pub(crate) bytes: Range<usize>,
    pub(crate) style: TextStyle,
    /// The room after it.
    pub(crate) gap: f32,
}

/// How a line is set.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Setting {
    pub(crate) pieces: Vec<Piece>,
    pub(crate) is_centred: bool,
    /// Whether it goes on in another row, or is cut off where the room ends.
    pub(crate) wraps: bool,
}

impl Setting {
    /// All of `text` in one piece.
    pub(crate) fn whole(text: &str, style: TextStyle, is_centred: bool) -> Self {
        let bytes = 0..text.len();
        Self {
            pieces: vec![Piece {
                bytes,
                style,
                gap: 0.0,
            }],
            is_centred,
            wraps: true,
        }
    }

    /// The same in one row.
    pub(crate) fn unwrapped(self) -> Self {
        Self {
            wraps: false,
            ..self
        }
    }
}

/// The way through a line.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Path {
    /// In the order they are read in.
    pub(crate) runs: Vec<Run>,
    /// How long the way to the beginning of each letter is, and at last all of it. The letters are
    /// those of the text it was made for.
    stops: Vec<(usize, f32)>,
}

impl Path {
    /// The way through `text`, which stands in a room `width` wide.
    pub(crate) fn new(
        fonts: &mut TextSystem,
        text: &str,
        setting: &Setting,
        width: f32,
        scale: f32,
    ) -> Self {
        let mut path = Self::default();
        let mut row = Row::default();
        for piece in &setting.pieces {
            let Some(words) = text.get(piece.bytes.clone()) else {
                continue;
            };
            let align = if setting.is_centred {
                Alignment::Center
            } else {
                Alignment::Start
            };
            let room = width * scale + SLACK;
            let room = setting.wraps.then_some(room);
            let set = fonts.layout_aligned(words, &[], piece.style, scale, room, align);
            if let [_] = &*setting.pieces {
                // It has all the room, and is aligned in it.
                path.follow(&set, words, piece.bytes.start, [0.0, 0.0], scale);
                break;
            }
            let wide = rune::text::text_width(set.full_width()) / scale;
            let wide = wide.min(width);
            let high = piece.style.line_height * lines_of(&set);
            if row.used > 0.0 && row.used + wide + piece.gap > width + 0.01 {
                path.end_row(&mut row, setting.is_centred, width);
            }
            row.first.get_or_insert(path.runs.len());
            // Set alone it stands at the left of its own room.
            let set = fonts.layout_aligned(
                words,
                &[],
                piece.style,
                scale,
                Some(wide * scale + SLACK),
                align,
            );
            path.follow(&set, words, piece.bytes.start, [row.used, row.top], scale);
            row.used += wide + piece.gap;
            row.high = row.high.max(high);
        }
        path.end_row(&mut row, setting.is_centred, width);
        fonts.end_commit();
        let long = path.long();
        path.stops.push((text.len(), long));
        path
    }

    /// How long all of it is.
    pub(crate) fn long(&self) -> f32 {
        let ends = self.runs.last();
        ends.map_or(0.0, |run| run.from + run.sides[1] - run.sides[0])
    }

    /// How far the light has come once it is `byte` far in the text.
    pub(crate) fn to(&self, byte: usize) -> f32 {
        let next = self.stops.partition_point(|(at, _)| *at < byte);
        let stop = self.stops.get(next).or(self.stops.last());
        stop.map_or(0.0, |(_, far)| *far)
    }

    /// Where its lowest row ends.
    pub(crate) fn low(&self) -> f32 {
        self.runs.iter().map(|run| run.sides[3]).fold(0.0, f32::max)
    }

    /// The run in which the light is once it has gone this far.
    pub(crate) fn run_at(&self, far: f32) -> usize {
        let after = self.runs.partition_point(|run| run.from <= far);
        after.saturating_sub(1)
    }

    fn end_row(&mut self, row: &mut Row, is_centred: bool, width: f32) {
        let by = if is_centred {
            ((width - row.used) * 0.5).max(0.0)
        } else {
            0.0
        };
        let first = row.first.take().unwrap_or(self.runs.len());
        for run in self.runs.iter_mut().skip(first) {
            run.sides[0] += by;
            run.sides[1] += by;
        }
        *row = Row {
            top: row.top + row.high,
            ..Row::default()
        };
    }

    /// Goes on through a paragraph whose upper left corner is at `corner`. `base` is where it begins
    /// in the text.
    fn follow(
        &mut self,
        set: &rune::text::BrokenParagraph,
        words: &str,
        base: usize,
        [left, top]: [f32; 2],
        scale: f32,
    ) {
        // Where each part of it is that the font draws as one, in the order they are read in.
        let mut letters = grapheme_indices(words).peekable();
        for line in set.lines() {
            let sides = [line.top() / scale + top, line.bottom() / scale + top];
            let mut parts: Vec<(Range<usize>, [f32; 2], bool)> = line
                .visual_clusters()
                .map(|part| {
                    let place = [part.x0 / scale + left, part.x1 / scale + left];
                    let is_leftward = part.cluster.is_rtl();
                    (part.cluster.text_range(), place, is_leftward)
                })
                .collect();
            parts.sort_by_key(|(bytes, ..)| bytes.start);
            for (bytes, [x0, x1], is_leftward) in parts {
                let from = self.long();
                let wide = (x1 - x0).max(0.0);
                let goes_on = self.runs.last_mut().filter(|run| {
                    let end = if is_leftward {
                        run.sides[0] - x1
                    } else {
                        x0 - run.sides[1]
                    };
                    run.is_leftward == is_leftward
                        && run.sides[2].to_bits() == sides[0].to_bits()
                        && end.abs() < 0.1
                });
                match goes_on {
                    Some(run) if is_leftward => run.sides[0] = x0,
                    Some(run) => run.sides[1] = x1,
                    None => self.runs.push(Run {
                        sides: [x0, x1, sides[0], sides[1]],
                        from,
                        is_leftward,
                    }),
                }
                // A font may draw several letters as one, and each has its share of that.
                let mut within = Vec::new();
                while let Some((at, _)) = letters.next_if(|(at, _)| *at < bytes.end) {
                    within.push(at);
                }
                let mut share = 0.0;
                #[expect(clippy::cast_precision_loss, reason = "a few letters")]
                let step = wide / within.len().max(1) as f32;
                for at in within {
                    self.stops.push((base + at, from + share));
                    share += step;
                }
            }
        }
        // What the font has nothing for is where the way ends.
        let long = self.long();
        self.stops.extend(letters.map(|(at, _)| (base + at, long)));
    }
}

/// A row of pieces that is being filled.
#[derive(Default)]
struct Row {
    top: f32,
    used: f32,
    high: f32,
    /// The first run in it.
    first: Option<usize>,
}

fn lines_of(set: &rune::text::BrokenParagraph) -> f32 {
    let lines = u16::try_from(set.lines().len()).unwrap_or(u16::MAX);
    f32::from(lines.max(1))
}

#[cfg(test)]
mod tests {
    use sung_theme::type_scale::LYRIC;

    use super::*;

    fn path(text: &str, width: f32, is_centred: bool) -> Path {
        let mut fonts = crate::ready::like_window(|| {});
        let setting = Setting::whole(text, LYRIC, is_centred);
        Path::new(&mut fonts, text, &setting, width, 2.0)
    }

    /// The way is as long as all rows together, each letter is farther on it than the one before,
    /// and no two pieces lie over each other.
    #[test]
    fn the_way_goes_through_every_letter_once() {
        for text in [
            "Say my name between the stations of the northern line",
            "\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd} \u{5e9}\u{5dc}\u{5d5}\u{5dd}",
            "abc \u{5e9}\u{5dc}\u{5d5}\u{5dd} 123 \u{5e2}\u{5d5}\u{5dc}\u{5dd} def",
            "\u{6c38}\u{9060}\u{306e}\u{5149}\u{304c}\u{7a93}\u{306e}\u{5916}\u{306b}\u{898b}\u{3048}\u{308b}",
            "office waffles e\u{301}te\u{301} \u{1f469}\u{200d}\u{1f467}",
            "one\ntwo",
            "",
        ] {
            for width in [90.0, 240.0, 900.0] {
                for is_centred in [false, true] {
                    let path = path(text, width, is_centred);
                    let mut before = 0.0;
                    for run in &path.runs {
                        assert!((run.from - before).abs() < 0.01, "{text}");
                        before = run.from + run.sides[1] - run.sides[0];
                    }
                    assert!((path.long() - before).abs() < 0.01);
                    let mut last = 0.0;
                    for (at, letter) in grapheme_indices(text) {
                        let to = path.to(at + letter.len());
                        assert!(to >= last - 0.01, "{text} at {at}: {to} after {last}");
                        last = to;
                    }
                    assert!((path.to(text.len()) - path.long()).abs() < 0.01);
                    for (at, one) in path.runs.iter().enumerate() {
                        for other in path.runs.iter().skip(at + 1) {
                            let apart = |from: usize| {
                                one.sides[from + 1] <= other.sides[from] + 0.1
                                    || other.sides[from + 1] <= one.sides[from] + 0.1
                            };
                            assert!(apart(0) || apart(2), "{text}: {one:?} and {other:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn it_wraps_is_centred_and_goes_to_the_left() {
        let words = "Say my name between the stations";
        let narrow = path(words, 200.0, false);
        assert!(narrow.runs.len() > 1);
        assert!(
            narrow
                .runs
                .windows(2)
                .all(|pair| pair[1].sides[2] >= pair[0].sides[3] - 0.1)
        );
        let wide = path(words, 900.0, true);
        let [left, right, ..] = wide.runs[0].sides;
        assert!((left - (900.0 - right)).abs() < 1.0, "{left} and {right}");
        let hebrew = path("\u{5e9}\u{5dc}\u{5d5}\u{5dd}", 900.0, false);
        assert!(hebrew.runs.iter().all(|run| run.is_leftward));
        // Pieces that stand beside each other wrap as they are.
        let mut fonts = crate::ready::like_window(|| {});
        let pieces = [0..3, 4..6, 7..11].map(|bytes| Piece {
            bytes,
            style: LYRIC,
            gap: 7.0,
        });
        let setting = Setting {
            pieces: pieces.into(),
            ..Setting::whole("", LYRIC, false)
        };
        let path = Path::new(&mut fonts, "Say my name", &setting, 120.0, 1.0);
        let rows: Vec<f32> = path.runs.iter().map(|run| run.sides[2]).collect();
        assert!(
            rows[0].total_cmp(&rows[1]).is_eq() && rows[2] > rows[0],
            "{rows:?}"
        );
    }
}
