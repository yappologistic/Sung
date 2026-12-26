//! Rows of a list with headings between them.

use std::cmp::Ordering;

use rune::{El, row};
use sung_theme::{Theme, metrics, type_scale};
use sung_ui::heading;

/// What stands at a place of such a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Entry<H> {
    /// The heading over the rows that follow.
    Head(H),
    /// A row, by its place among the rows.
    Row(usize),
}

/// Where the headings are. There are a handful of them, and any number of rows.
#[derive(Debug)]
pub(crate) struct Headed<H> {
    /// Before which row, and what, from the top.
    pub heads: Vec<(usize, H)>,
    /// How many rows there are.
    pub rows: usize,
    /// The height of a row.
    pub row: f32,
}

impl<H: Copy> Headed<H> {
    /// How many entries there are.
    pub(crate) fn len(&self) -> usize {
        self.rows + self.heads.len()
    }

    /// What entry `i` is.
    pub(crate) fn entry(&self, i: usize) -> Entry<H> {
        for (before, (at, head)) in self.heads.iter().enumerate() {
            match i.cmp(&(at + before)) {
                Ordering::Less => return Entry::Row(i - before),
                Ordering::Equal => return Entry::Head(*head),
                Ordering::Greater => {}
            }
        }
        Entry::Row(i.saturating_sub(self.heads.len()))
    }

    /// How high entry `i` is.
    pub(crate) fn height(&self, i: usize) -> f32 {
        match self.entry(i) {
            Entry::Head(_) => metrics::ROW_HEAD,
            Entry::Row(_) => self.row,
        }
    }

    /// Where row `at` is among the entries.
    pub(crate) fn place(&self, at: usize) -> usize {
        at + self.heads.iter().filter(|(head, _)| *head <= at).count()
    }

    /// How far row `at` begins under the top of the list.
    #[expect(clippy::cast_precision_loss, reason = "a list is far below 16 million")]
    pub(crate) fn top(&self, at: usize) -> f32 {
        let heads = self.place(at) - at;
        at as f32 * self.row + heads as f32 * metrics::ROW_HEAD
    }
}

/// A heading, `margin` from the sides.
pub(crate) fn head(t: &Theme, words: &str, margin: f32) -> El {
    row()
        .w_full()
        .h(metrics::ROW_HEAD)
        .px(margin)
        .center_y()
        .child(heading(words, type_scale::LABEL_LARGE, 2, t).color(t.on_surface_variant))
}
