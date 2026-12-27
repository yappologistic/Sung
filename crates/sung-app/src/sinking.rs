//! Words that go out as the page carries them beneath the glass at the bottom.
//!
//! Glass shows what lies behind it as it is. A cover behind the player is what makes it glass, but
//! a caption there stands among the words on the glass, as large as they are, and the rim repeats
//! it upside down. A page that is one list lets them fade by where they are, see
//! [`words_edge`](crate::view::words_edge). Among covers they have no column of their own, so
//! there each piece of writing is told when it goes under and when it comes out.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use rune::{El, IntersectionEntry, IntersectionSpec, Tx, el};
use sung_theme::{metrics, motion};

use crate::App;
use crate::parts::page_key;

/// What is beneath the glass on one visit to a page.
#[derive(Debug, Default)]
pub(crate) struct Sunk {
    page: u64,
    keys: HashSet<String>,
    /// When each of them was looked at first.
    met: HashMap<String, f64>,
    /// Those that went under or came out a moment ago, and when.
    fading: Vec<(String, f64)>,
}

/// Longer than it takes the words to go out or to come back, in seconds.
const FADES: f64 = 0.5;

impl Sunk {
    /// Notes where `key` is. Returns whether that is news.
    fn note(&mut self, key: &str, beneath: bool, clock: f64) -> bool {
        let is_news = if beneath {
            !self.keys.contains(key) && self.keys.insert(key.to_owned())
        } else {
            self.keys.remove(key)
        };
        // What stood beneath from the first was never seen there and has nothing to fade from.
        let was_seen = self.met.get(key).is_some_and(|met| *met < clock);
        if is_news && was_seen {
            self.fading.push((key.to_owned(), clock));
        }
        is_news
    }

    /// Lets go of the words that have faded.
    pub(crate) fn settle(&mut self, clock: f64) {
        self.fading.retain(|(_, since)| clock - since < FADES);
    }

    /// Notes that `key` is looked at.
    fn meet(&mut self, page: u64, key: &str, clock: f64) {
        if self.page != page {
            // Nothing of another page is on screen to go under or come out.
            *self = Self {
                page,
                ..Self::default()
            };
        }
        if !self.met.contains_key(key) {
            self.met.insert(key.to_owned(), clock);
        }
    }

    fn is_fading(&self, page: u64, key: &str) -> bool {
        self.page == page && self.fading.iter().any(|(fading, _)| fading == key)
    }

    fn has(&self, page: u64, key: &str) -> bool {
        self.page == page && self.keys.contains(key)
    }
}

/// The app's own, which is read while a page is built and written when something moved.
pub(crate) type Sinking = RefCell<Sunk>;

/// Points beyond the end of the page that count as beneath the glass too: what comes from there
/// has not been read yet.
const BEYOND: f32 = 10_000.0;

/// The share of the words that has to be beneath the glass for them to go. With less nothing of
/// them is cut yet.
const CUT: f32 = 0.15;

/// The opacity of words that are gone. Rune's Tab passes over what has none at all, and with it
/// over every heading's button and every song that waits below the window. With this much it stops
/// there and scrolls them into view, while they are neither painted nor found by the pointer.
const GONE: f32 = 0.001;

/// Lets `words` go out while they are beneath what floats over the end of the page. `key` is theirs
/// alone on the page.
pub(crate) fn sinks(app: &App, key: &str, words: El) -> El {
    watched(app, key, fades(app, key, words))
}

/// The half of [`sinks`] that shows. For words whose place another element stands for: a caption on
/// a shelf may be cut by the end of the shelf, and would be taken for one that is cut by the glass.
pub(crate) fn fades(app: &App, key: &str, words: El) -> El {
    let (sinking, page) = (app.sinking.borrow(), app.nav.number());
    // Once nothing floats there any more nobody watches either, so what was noted counts no longer.
    let gone = app.layout.get().floating() > 0.0 && sinking.has(page, key);
    // What is on a page changes at once, but for this.
    let words = if sinking.is_fading(page, key) {
        app.lively(words)
    } else {
        words
    };
    words
        .opacity(if gone { GONE } else { 1.0 })
        .motion(motion::FAST_EFFECTS)
}

/// The half of [`sinks`] that looks where `within` is.
pub(crate) fn watched(app: &App, key: &str, within: El) -> El {
    let layout = app.layout.get();
    let high = layout.floating() - layout.gutter;
    if high <= 0.0 {
        return within;
    }
    let page = app.nav.number();
    // Two watchers, one for each side of the line. Each is silent about what it never saw, so one
    // alone would leave words that were built on its blind side as they were left.
    let watch = |margin: [f32; 4], beneath: bool, within: El| {
        let share = if beneath { CUT } else { 1.0 - CUT };
        let mut spec = IntersectionSpec::default();
        spec.root = Some(page_key(page));
        spec.root_margin = margin;
        spec.thresholds = vec![share];
        // A key of its own, or it would go on for other words that take this place, and say nothing
        // about them because it has seen something there.
        let side = if beneath { "beneath" } else { "above" };
        let watcher = el().key(format!("{key} {side}")).w_full();
        let key = key.to_owned();
        watcher.child(within).on_intersection(
            spec,
            move |app: &mut App, entry: IntersectionEntry, tx: &mut Tx| {
                let here = entry.is_intersecting && entry.intersection_ratio >= share;
                let sinking = app.sinking.get_mut();
                sinking.meet(page, &key, tx.clock());
                if here && sinking.note(&key, beneath, tx.clock()) {
                    // The page may still be gliding after the wheel.
                    tx.animated();
                } else {
                    tx.live_only();
                }
            },
        )
    };
    let line = high + metrics::EDGE_SINK;
    let page_high = layout.height - 2.0 * layout.gutter;
    let above = [BEYOND, 0.0, -line, 0.0];
    let below = [line - page_high, 0.0, BEYOND, 0.0];
    watch(above, false, watch(below, true, within))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_let_off_only_while_they_fade() {
        let mut sunk = Sunk::default();
        sunk.meet(1, "words", 0.0);
        assert!(sunk.note("words", true, 2.0));
        sunk.settle(2.0 + FADES * 0.5);
        assert!(sunk.is_fading(1, "words"), "on their way out");
        sunk.settle(2.0 + FADES);
        assert!(!sunk.is_fading(1, "words"), "they are gone");
        assert!(sunk.has(1, "words"), "and stay so");
    }
}
