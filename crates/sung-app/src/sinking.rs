//! Words that go out as the page carries them beneath the glass at the bottom.
//!
//! Glass shows what lies behind it as it is. A cover behind the player is what makes it glass, but
//! a caption there stands among the words on the glass, as large as they are, and the rim repeats
//! it upside down. A page that is one list lets them fade by where they are, see
//! [`words_edge`](crate::view::words_edge). Among covers they have no column of their own, so
//! there each piece of writing is told when it goes under and when it comes out.

use std::cell::RefCell;
use std::collections::HashSet;

use rune::{El, IntersectionEntry, IntersectionSpec, Tx, el};
use sung_theme::{metrics, motion};

use crate::App;
use crate::parts::page_key;

/// What is beneath the glass on one visit to a page.
#[derive(Debug, Default)]
pub(crate) struct Sunk {
    page: u64,
    keys: HashSet<String>,
}

impl Sunk {
    /// Notes where `key` is. Returns whether that is news.
    fn note(&mut self, page: u64, key: &str, beneath: bool) -> bool {
        if self.page != page {
            // Nothing of another page is on screen to go under or come out.
            self.page = page;
            self.keys.clear();
        }
        if beneath {
            !self.keys.contains(key) && self.keys.insert(key.to_owned())
        } else {
            self.keys.remove(key)
        }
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

/// Lets `words` go out while they are beneath what floats over the end of the page. `key` is theirs
/// alone on the page.
pub(crate) fn sinks(app: &App, key: &str, words: El) -> El {
    watched(app, key, fades(app, key, words))
}

/// The half of [`sinks`] that shows. For words whose place another element stands for: a caption on
/// a shelf may be cut by the end of the shelf, and would be taken for one that is cut by the glass.
pub(crate) fn fades(app: &App, key: &str, words: El) -> El {
    let gone = app.sinking.borrow().has(app.nav.number(), key);
    words
        .opacity(if gone { 0.0 } else { 1.0 })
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
        let key = key.to_owned();
        el().w_full().child(within).on_intersection(
            spec,
            move |app: &mut App, entry: IntersectionEntry, tx: &mut Tx| {
                let here = entry.is_intersecting && entry.intersection_ratio >= share;
                if here && app.sinking.get_mut().note(page, &key, beneath) {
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
