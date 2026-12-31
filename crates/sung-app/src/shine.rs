//! A soft light in the colour of the cover behind the line that is sung, for who chose that.
//!
//! It lies behind the words, a little wider than they are, and not on their letters, which stay as
//! sharp as ever. Where words have times it is stronger while a long one is sung out loud, by how
//! loud it is; then the sound is looked at five times a second, and each look moves the light by no
//! more than an eye can tell from no step at all. So it swells without a picture for every frame of
//! the screen. From line to line it goes on the theme's slowest spring for effects, and at any
//! other time it stands still and costs nothing.
//!
//! [`sung_theme::glow::behind_words`] says why every ink can be read on it.

use std::ops::Range;
use std::time::Duration;

use rune::{Color, El, Live, Tx, WakeKey, el};
use sung_model::{BANDS, LyricLine, Status};
use sung_theme::{glow, motion, shape};

use crate::App;
use crate::swell::loudness;

/// How strong it is by itself, and at the loudest.
const STRENGTH: [f32; 2] = [0.7, 1.0];
/// A word that is sung for as long as this is a long one.
const LONG: Duration = Duration::from_millis(600);
/// Between two looks at the sound, in seconds.
const STEP: f64 = 0.2;
/// How far one look moves the strength: one or two of the 255 steps a screen has. Nearer than that
/// to what is heard it stays, and there is no picture.
const MOST: f32 = 0.05;
/// How long the light needs from one line to the next, in seconds. It only swells after that.
const FADE: f64 = 0.4;

/// The light behind one line.
#[derive(Debug)]
struct Light {
    line: Option<usize>,
    colour: Live<Color>,
}

/// The light, as it is now.
#[derive(Debug)]
pub(crate) struct Shine {
    /// Behind the line that is sung, and behind the one before it, where it goes out. They take
    /// turns.
    lights: [Light; 2],
    turn: usize,
    /// How strong it is, where it is lit.
    level: f32,
    /// Before this it does not swell on.
    due: f64,
    /// Whether it looks at the sound again then.
    wakes: bool,
}

impl Default for Shine {
    fn default() -> Self {
        let light = || Light {
            line: None,
            colour: Live::new(Color::TRANSPARENT),
        };
        Self {
            lights: [light(), light()],
            turn: 0,
            level: STRENGTH[0],
            due: 0.0,
            wakes: false,
        }
    }
}

impl Shine {
    /// Whether it has the window look at the clock, five times a second.
    pub(crate) fn wakes(&self) -> bool {
        self.wakes
    }
}

/// The long words of a line, from when to when each is sung.
pub(crate) fn long_words(line: &LyricLine) -> impl Iterator<Item = Range<Duration>> {
    let starts = line.beats.iter().map(|beat| beat.start);
    let ends = starts.clone().skip(1).chain(line.end);
    let words = starts.zip(ends).map(|(start, end)| start..end);
    words.filter(|word| word.end.saturating_sub(word.start) >= LONG)
}

/// Whether a long word is being sung.
fn is_held(line: &LyricLine, at: Duration) -> bool {
    long_words(line).any(|word| word.contains(&at))
}

/// How strong the light is, with the sound while a long word is sung.
fn strength(sound: Option<[f32; BANDS]>) -> f32 {
    let loud = sound.map_or(0.0, |sound| loudness(&sound));
    STRENGTH[0] + (STRENGTH[1] - STRENGTH[0]) * loud
}

/// How strong the light is after one more look, on its way from `level` to `to`.
fn next(level: f32, to: f32, held: bool) -> f32 {
    let left = to - level;
    if left.abs() > MOST {
        level + MOST.copysign(left)
    } else if held {
        level
    } else {
        to
    }
}

impl App {
    /// Whether there is a light behind the line that is sung. With high contrast nothing lies
    /// behind words, and who wants less movement has no light that goes from line to line.
    pub(crate) fn shines(&self) -> bool {
        self.now.settings.finds.looks.light && !self.theme().high_contrast && !self.still()
    }

    /// Whether the light follows the sound.
    pub(crate) fn swells(&self) -> bool {
        self.shines() && !self.rests() && !self.is_worded()
    }

    /// Has the light go to the line that is sung, and be as strong there as its word is loud. `at` is
    /// where the song is.
    pub(crate) fn glow(&mut self, clock: f64, at: Duration, key: WakeKey, tx: &mut Tx) {
        self.shine.wakes = false;
        if !self.now.settings.finds.looks.light {
            return;
        }
        let words = crate::verses::words(self);
        let sung = self.line.filter(|_| self.shines() && self.lyrics_shown());
        let line = sung.and_then(|line| words?.lines.get(line));
        // Not behind dots, nor while the seconds to the next words are counted.
        let is_dark = line.is_none_or(|line| line.text.trim().is_empty()) || self.silence.is_some();
        // A song that waits for its sound plays, but its clock stands, and so does its word.
        let player = &self.now.player;
        let plays = player.status == Status::Playing && player.clock.rate > 0.0;
        let follows = plays && !is_dark && self.swells() && tx.window_visible();
        let held = follows && line.is_some_and(|line| is_held(line, at));
        let seed = self.background.borrow().seed();
        let light = glow::behind_words(seed, self.theme().dark);

        let shine = &mut self.shine;
        let was = shine.lights.get(shine.turn).and_then(|light| light.line);
        if was != sung {
            // It is lit from the next frame on: what is drawn for the first time is there at once.
            if let Some(old) = shine.lights.get(shine.turn) {
                old.colour.set(light.alpha(0.0));
            }
            shine.turn = 1 - shine.turn;
            shine.level = STRENGTH[0];
            shine.due = clock + FADE;
            if let Some(new) = shine.lights.get_mut(shine.turn) {
                new.line = sung;
                new.colour.snap(light.alpha(0.0));
            }
            if sung.is_some() {
                tx.wake_at_key(key, clock);
            }
            return;
        }
        if is_dark {
            shine.level = STRENGTH[0];
            shine.due = clock + FADE;
        }
        let Some(now) = shine.lights.get(shine.turn) else {
            return;
        };
        let swells = |level: f32| held || (level - STRENGTH[0]).abs() > 0.001;
        if swells(shine.level) && clock >= shine.due {
            let to = strength(held.then(|| self.engine.bands()));
            shine.due = clock + STEP;
            shine.level = next(shine.level, to, held);
            now.colour.snap(light.alpha(shine.level));
        }
        shine.wakes = swells(shine.level);
        if shine.wakes {
            tx.wake_at_key(key, shine.due);
        }
        let strength = if is_dark { 0.0 } else { shine.level };
        now.colour.set(light.alpha(strength));
    }

    /// The words of a line, with the light behind them if it is or was there. `large` is whether
    /// they count as large text.
    pub(crate) fn lit(&self, line: Option<usize>, large: bool, words: El) -> El {
        let mut lights = self.shine.lights.iter();
        let light = lights.find(|light| light.line.is_some() && light.line == line);
        let soft = if large {
            glow::AROUND
        } else {
            glow::AROUND_SMALL
        };
        let light = light.map(|light| {
            el().key("light")
                .pin(Some(0.0), Some(glow::UNDER), Some(0.0), Some(0.0))
                .radius(shape::EXTRA_LARGE)
                .inert()
                .a11y_hidden()
                .shadow(0.0, soft, Color::TRANSPARENT)
                .live_shadow(light.colour.smooth(motion::SLOW_EFFECTS))
        });
        let words = words.key("words").max_w_full();
        el().max_w_full().children(light).child(words)
    }
}

#[cfg(test)]
mod tests {
    use sung_model::Beat;

    use super::*;

    #[test]
    fn it_is_the_stronger_the_louder_a_long_word_is() {
        let [usual, quiet, loud] = [None, Some([0.0; BANDS]), Some([0.3; BANDS])].map(strength);
        assert!(usual > 0.3 && (usual - quiet).abs() < 0.001);
        assert!(loud > usual + 0.1 && loud < 1.0);
        for odd in [1.0, f32::NAN, f32::INFINITY] {
            assert!((0.0..=1.0).contains(&strength(Some([odd; BANDS]))), "{odd}");
        }
    }

    #[test]
    fn it_swells_by_steps_nobody_sees_and_then_stays() {
        let mut level = STRENGTH[0];
        let mut seen = Vec::new();
        for heard in [0.92, 0.92, 0.92, 0.92, 0.92, 0.92, 0.91, 0.93] {
            let was = level;
            level = next(level, heard, true);
            assert!((level - was).abs() < MOST + 0.001);
            seen.push(level.to_bits());
        }
        assert!(level > 0.89, "{level}");
        seen.dedup();
        assert_eq!(seen.len(), 4, "about the same sound is no picture");
        for _ in 0..5 {
            level = next(level, STRENGTH[0], false);
        }
        assert!((level - STRENGTH[0]).abs() < 0.0001, "{level}");
    }

    #[test]
    fn a_word_is_held_from_its_beginning_to_the_next_one_if_that_is_long() {
        let ms = Duration::from_millis;
        let beat = |start, end| Beat {
            start: ms(start),
            stop: None,
            end,
        };
        let line = LyricLine {
            start: Some(ms(0)),
            end: Some(ms(3_000)),
            text: "Low tide radio".into(),
            beats: [beat(100, 4), beat(400, 9), beat(1_400, 14)].into(),
            ..LyricLine::default()
        };
        for (at, held) in [
            (0, false),
            (200, false),
            (400, true),
            (1_399, true),
            (1_400, true),
            (2_999, true),
            (3_000, false),
        ] {
            assert_eq!(is_held(&line, ms(at)), held, "{at}");
        }
        let endless = LyricLine { end: None, ..line };
        assert!(!is_held(&endless, ms(2_000)), "nobody says how long it is");
    }
}
