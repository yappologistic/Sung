//! Words and when they are sung.

use std::sync::Arc;
use std::time::Duration;

/// Who the words come from, shown under them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LyricsSource {
    /// Nobody: the person wants no words for this song. There are no lines.
    Nobody,
    /// lrclib.net, where the person chose these among others.
    Chosen,
    /// A file the person chose or keeps beside the music.
    File,
    /// The music server.
    Server,
    /// The online catalogue.
    YouTube,
    /// lrclib.net.
    Lrclib,
}

/// One line. Lines are sorted by start, and a line ends where the next begins at the latest.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LyricLine {
    /// When it starts, unless the lyrics carry no times.
    pub start: Option<Duration>,
    /// When it ends.
    pub end: Option<Duration>,
    /// The words. Empty is a pause in the singing.
    pub text: Arc<str>,
    /// When each word is sung, in order, if the source says so. Empty where only the line has a
    /// time: none is ever made up.
    pub beats: Arc<[Beat]>,
    /// The line in Latin letters, if the person wants them and it is in others that can be read by
    /// rules.
    pub latin: Option<Arc<str>>,
}

/// A word or a syllable of a line that has a time of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Beat {
    /// When it is sung.
    pub start: Duration,
    /// When it is over, if the source says that as well. Without it that is when the next one is
    /// sung, or sooner.
    pub stop: Option<Duration>,
    /// Where it ends in [`LyricLine::text`], in bytes. It begins where the one before it ends.
    pub end: usize,
}

impl LyricLine {
    /// How many beats have been sung at `at`.
    pub fn beats_at(&self, at: Duration) -> usize {
        self.beats.partition_point(|beat| beat.start <= at)
    }

    /// The part of the text that `count` beats have, in bytes. All of it once they were all sung,
    /// and in a line without beats.
    pub fn sung(&self, count: usize) -> usize {
        if count >= self.beats.len() {
            return self.text.len();
        }
        let last = count.checked_sub(1).and_then(|last| self.beats.get(last));
        last.map_or(0, |beat| beat.end)
    }
}

/// Other words that there are for a song, to be looked at before they are taken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OtherWords {
    /// What the song is called there.
    pub title: Arc<str>,
    /// Who sings it.
    pub artist: Arc<str>,
    /// What it is on.
    pub album: Arc<str>,
    /// How long that recording is.
    pub length: Duration,
    /// The words themselves.
    pub lines: Arc<[LyricLine]>,
    /// The text they were read from, for [`Command::TakeLyrics`](crate::Command::TakeLyrics).
    pub text: Arc<str>,
}

/// The words of one song. Either every line has a start or none has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lyrics {
    /// The lines in order.
    pub lines: Arc<[LyricLine]>,
    /// Who they come from.
    pub source: LyricsSource,
    /// By how many milliseconds the person moved them: above 0 they come later than their source
    /// says. The lines have it in them already. See
    /// [`Command::ShiftLyrics`](crate::Command::ShiftLyrics).
    pub shift: i32,
}

impl Lyrics {
    /// The farthest words can be moved, in milliseconds.
    pub const SHIFT: i32 = 10_000;
    /// The shortest time without words that is worth counting down.
    const GAP: Duration = Duration::from_secs(5);

    /// The time until the next words, while nothing is sung for five seconds or more.
    pub fn gap_at(&self, at: Duration) -> Option<Duration> {
        let has_words = |line: &&LyricLine| !line.text.trim().is_empty();
        let place = self.line_at(at);
        let since = match place.and_then(|place| self.lines.get(place)) {
            Some(line) if has_words(&line) => line.end?,
            Some(line) => line.start?,
            None => Duration::ZERO,
        };
        let after = self.lines.iter().skip(place.map_or(0, |place| place + 1));
        let next = after.into_iter().find(has_words)?.start?;
        let left = next.checked_sub(at)?;
        (since <= at && next.saturating_sub(since) >= Self::GAP).then_some(left)
    }

    /// The lines that hold some words, however they are written.
    pub fn find(&self, words: &str) -> Vec<usize> {
        let words = crate::fold(words.trim());
        if words.is_empty() {
            return Vec::new();
        }
        let lines = self.lines.iter().enumerate();
        lines
            .filter(|(_, line)| crate::fold(&line.text).contains(&*words))
            .map(|(at, _)| at)
            .collect()
    }

    /// Whether the lines can follow the song.
    pub fn timed(&self) -> bool {
        self.lines.iter().any(|line| line.start.is_some())
    }

    /// The line being sung at `at`: the last one that has started.
    pub fn line_at(&self, at: Duration) -> Option<usize> {
        self.lines
            .iter()
            .rposition(|line| line.start.is_some_and(|start| start <= at))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lyrics(lines: &[(u64, u64, &str)]) -> Lyrics {
        let line = |(start, end, text): &(u64, u64, &str)| LyricLine {
            start: Some(Duration::from_secs(*start)),
            end: Some(Duration::from_secs(*end)),
            text: (*text).into(),
            ..LyricLine::default()
        };
        Lyrics {
            lines: lines.iter().map(line).collect(),
            source: LyricsSource::File,
            shift: 0,
        }
    }

    #[test]
    fn a_gap_is_counted_from_its_start_to_the_next_words() {
        let words = lyrics(&[
            (12, 20, "One"),
            (22, 30, "Two"),
            (30, 40, ""),
            (40, 41, "Three"),
        ]);
        let gap = |at| {
            words
                .gap_at(Duration::from_secs(at))
                .map(|gap| gap.as_secs())
        };
        assert_eq!(gap(0), Some(12));
        assert_eq!(gap(11), Some(1));
        assert_eq!(gap(15), None, "it is sung");
        assert_eq!(gap(21), None, "two seconds are a breath");
        assert_eq!(gap(30), Some(10));
        assert_eq!(gap(39), Some(1));
        assert_eq!(gap(60), None, "nothing comes any more");
    }

    #[test]
    fn a_line_is_lit_word_by_word_and_whole_without_times() {
        let beat = |start, end| Beat {
            start: Duration::from_secs(start),
            stop: None,
            end,
        };
        let line = LyricLine {
            text: "one two three".into(),
            beats: [beat(1, 4), beat(2, 8), beat(4, 13)].into(),
            ..LyricLine::default()
        };
        let lit = |at| line.sung(line.beats_at(Duration::from_secs(at)));
        assert_eq!([0, 1, 2, 3, 4, 9].map(lit), [0, 4, 8, 8, 13, 13]);
        let bare = LyricLine {
            text: "one".into(),
            ..LyricLine::default()
        };
        assert_eq!(bare.sung(bare.beats_at(Duration::ZERO)), 3);
    }

    #[test]
    fn words_are_found_however_they_are_written() {
        let words = lyrics(&[
            (0, 1, "Café au lait"),
            (1, 2, ""),
            (2, 3, "the CAFE is shut"),
        ]);
        assert_eq!(words.find(" cafe "), [0, 2]);
        assert_eq!(words.find(" "), [0; 0]);
    }
}
