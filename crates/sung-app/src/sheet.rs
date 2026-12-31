//! Lines that follow one another up when the next one comes, like a sheet that is pulled from its
//! top edge, for who chose that.
//!
//! By itself the list glides from line to line as one piece. Here it is at the next line at once,
//! and every line near that one is drawn where it was a moment ago and comes after on the theme's
//! spatial spring. The line that is sung goes at once and so do those over it; each one further
//! down goes a hair later than the one before it. Nothing is laid out again meanwhile and no view
//! is built: a line is only drawn somewhere else.
//!
//! What a line has to catch up with is a sum: every step of the list adds as much as it moved by,
//! until the moment the line sets out. Steps that come faster than lines settle add up, so lines
//! never stop on the way and never run into each other.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use rune::{El, Live, ScrollPos, ScrollSource, Tx, WakeKey};
use sung_theme::motion;

use crate::App;
use crate::app::SHEET;
use crate::ring::Pose;

/// Whoever scrolls a list that goes along with the music has it to themselves for so long.
const READING: Duration = Duration::from_secs(4);

/// Somebody who looks somewhere else in a list that goes along with the music.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Reader(Option<Instant>);

impl Reader {
    /// The list was scrolled by hand.
    pub(crate) fn touch(&mut self, now: Instant) {
        self.0 = Some(now);
    }

    /// The list belongs to the music again. Returns whether somebody was there since it did the
    /// last time.
    pub(crate) fn leave(&mut self) -> bool {
        self.0.take().is_some()
    }

    /// How long it is still theirs. `None` while nobody is there.
    pub(crate) fn left(self, now: Instant) -> Option<Duration> {
        let left = READING.checked_sub(now.saturating_duration_since(self.0?))?;
        (!left.is_zero()).then_some(left)
    }

    /// Whether somebody is there.
    pub(crate) fn is_there(self, now: Instant) -> bool {
        self.left(now).is_some()
    }
}

/// How much later than the line over it a line sets out, in seconds.
const APART: f64 = 0.03;
/// So many lines set out one after the other. Those further down go with the last of them, so that
/// a page of short lines is not late.
const MOST: usize = 6;
/// So many lines on either side of the sung one move by themselves: more than half of the tallest
/// window shows.
const NEAR: usize = 31;
/// What is kept for a line is found by its number, and no two that move share it.
const SLOTS: usize = 2 * NEAR + 2;
/// Further than so many lines somebody went there, and the list glides as one.
const STEPS: usize = 3;
/// How long the list may take to be at the next line. What moves it later is something else.
const SOON: Duration = Duration::from_millis(250);
/// A longer wait than this was no pause between two pictures, and nothing is made up for it.
const LONGEST: f64 = 0.1;
/// Nobody sees less than this, in points and in points per second: a quarter of a pixel, and what
/// goes by that in four pictures. Every picture more would be one for nothing.
const REST: [f32; 2] = [0.25, 4.0];

/// One line, as far from its place as it still is.
#[derive(Debug)]
struct Slip {
    line: usize,
    pose: Pose,
    live: Live<[f32; 2]>,
}

/// A step the list has made, which lines are still to follow.
#[derive(Clone, Copy, Debug)]
struct Wave {
    /// The line that is sung since.
    line: usize,
    /// By how much the list went on, in points. Less than nothing is back.
    by: f32,
    began: f64,
}

/// A step the list was asked for.
#[derive(Clone, Copy, Debug)]
struct Due {
    line: usize,
    full: bool,
    asked: Instant,
}

/// The lines. The list tells them how far it is scrolled while a frame is on its way to the screen,
/// when nothing else of the application can be asked.
pub(crate) type Lines = Rc<RefCell<Sheet>>;

/// The lines, as they are now.
#[derive(Debug, Default)]
pub(crate) struct Sheet {
    /// None until somebody wants lines to follow one another, then [`SLOTS`].
    slips: Vec<Slip>,
    waves: Vec<Wave>,
    due: Option<Due>,
    /// How far the list beside the page and the one on the now playing page are scrolled.
    offsets: [Option<f32>; 2],
    clock: f64,
    moves: bool,
}

impl Wave {
    /// When a line sets out to follow it.
    fn reaches(&self, line: usize) -> f64 {
        // The sheet is pulled from the edge it goes to.
        let later = if self.by > 0.0 {
            line.saturating_sub(self.line)
        } else {
            self.line.saturating_sub(line)
        };
        #[expect(clippy::cast_precision_loss, reason = "a handful")]
        let later = later.min(MOST) as f64;
        self.began + later * APART
    }

    /// Whether every line follows it.
    fn is_over(&self, clock: f64) -> bool {
        #[expect(clippy::cast_precision_loss, reason = "a handful")]
        let last = MOST as f64;
        clock >= self.began + last * APART
    }
}

impl Sheet {
    /// Every line at rest.
    fn lie(&mut self) {
        let slip = |line| Slip {
            line,
            pose: Pose::default(),
            live: Live::new([0.0; 2]),
        };
        self.slips = (0..SLOTS).map(slip).collect();
    }

    /// The list went on by `by` to have `line` in its middle: every line is still where it was.
    fn pull(&mut self, line: usize, by: f32) {
        for line in line.saturating_sub(NEAR)..=line + NEAR {
            let Some(slip) = self.slips.get_mut(line % SLOTS) else {
                continue;
            };
            if slip.line != line {
                (slip.line, slip.pose) = (line, Pose::default());
            }
            slip.pose.at += by;
            slip.live.set([0.0, slip.pose.at]);
        }
        self.waves.push(Wave {
            line,
            by,
            began: self.clock,
        });
        self.moves = true;
    }

    /// The list is scrolled to somewhere else, or somebody asks for the first time. What was sung
    /// next is known by then, and this frame already draws the lines where they were.
    fn scrolled(&mut self, full: bool, at: &ScrollPos) {
        let offset = at.offset[1];
        let was = self.offsets.get_mut(usize::from(full));
        let was = was.and_then(|was| was.replace(offset));
        if at.source != ScrollSource::Programmatic {
            return;
        }
        let due = self.due.take_if(|due| due.full == full);
        let due = due.filter(|due| due.asked.elapsed() < SOON);
        if let (Some(due), Some(was)) = (due, was) {
            self.pull(due.line, offset - was);
        }
    }

    /// Goes on to this moment. Returns whether something still moves.
    fn go(&mut self, clock: f64) -> bool {
        #[expect(clippy::cast_possible_truncation, reason = "a tenth at most")]
        let passed = (clock - self.clock).clamp(0.0, LONGEST) as f32;
        self.clock = clock;
        self.moves = false;
        for slip in &mut self.slips {
            let waits = self.waves.iter().filter(|w| clock < w.reaches(slip.line));
            let to: f32 = waits.map(|wave| wave.by).sum();
            let Pose { at, speed } = slip.pose;
            let (at, speed) = motion::DEFAULT_SPATIAL.sample(at, speed, to, passed);
            let rests = (at - to).abs() < REST[0] && speed.abs() < REST[1];
            slip.pose = if rests {
                Pose::resting(to)
            } else {
                Pose { at, speed }
            };
            self.moves |= !rests;
            slip.live.set([0.0, slip.pose.at]);
        }
        self.waves.retain(|wave| !wave.is_over(clock));
        self.moves |= !self.waves.is_empty();
        self.moves
    }

    /// Every line is in its place.
    pub(crate) fn settle(&mut self) {
        self.waves.clear();
        self.moves = false;
        for slip in &mut self.slips {
            slip.pose = Pose::default();
            slip.live.set([0.0; 2]);
        }
    }
}

/// The key of the place of a line, which stays while the line is on its way. The list looks where
/// that is: it would go too far by as much as the line is off.
fn place(line: usize, full: bool) -> String {
    format!("{} place", crate::lyrics::key(line, full))
}

impl App {
    /// Whether lines follow one another.
    fn follows(&self) -> bool {
        self.now.settings.finds.looks.follow && !self.rests()
    }

    /// Has the list go on to the line that is sung now, after `was`. Nobody reads in it.
    pub(crate) fn bring(&mut self, line: usize, was: Option<usize>, now: Instant, tx: &mut Tx) {
        let full = self.full.is_some();
        let key = crate::lyrics::key(line, full);
        // Whoever has read somewhere else sees the way back to the song.
        let there = !self.in_words.leave();
        let next = there && was.is_some_and(|was| was.abs_diff(line) <= STEPS);
        if next && self.follows() && tx.window_visible() {
            self.sheet.borrow_mut().due = Some(Due {
                line,
                full,
                asked: now,
            });
            tx.wake_after_key(SHEET, Duration::ZERO);
            tx.scroll_center_in_instant(crate::lyrics::scroll_key(full), place(line, full));
        } else {
            tx.scroll_center(key);
        }
    }

    /// A list of lines that says how far it is scrolled, if that is of use.
    pub(crate) fn unrolled(&self, full: bool, list: El) -> El {
        if !self.follows() {
            return list;
        }
        let sheet = Rc::clone(&self.sheet);
        list.on_scroll_offset(move |at: ScrollPos| sheet.borrow_mut().scrolled(full, &at))
    }

    /// Moves the lines on.
    pub(crate) fn unroll(&mut self, clock: f64, key: WakeKey, tx: &mut Tx) {
        let follows = self.follows();
        let mut sheet = self.sheet.borrow_mut();
        if !sheet.moves {
            sheet.clock = clock;
            if sheet.slips.is_empty() && follows {
                sheet.lie();
            }
        } else if !follows || !self.lyrics_shown() || !tx.window_visible() {
            sheet.settle();
        } else if sheet.go(clock) {
            tx.wake_at_key(key, clock);
        }
    }

    /// A line in its place, drawn where it is on its way.
    pub(crate) fn in_place(&self, line: usize, full: bool, el: El) -> El {
        if self.follows() {
            let el = self.on_its_way(line, full, el);
            rune::el().key(place(line, full)).w_full().child(el)
        } else {
            el
        }
    }

    /// A line or what belongs to it, drawn where it is on its way.
    pub(crate) fn on_its_way(&self, line: usize, full: bool, el: El) -> El {
        let near = self.line.is_some_and(|sung| sung.abs_diff(line) <= NEAR);
        if !near || full != self.full.is_some() || !self.follows() {
            return el;
        }
        match self.sheet.borrow().slips.get(line % SLOTS) {
            Some(slip) => el.live_offset(&slip.live),
            None => el,
        }
    }
}
