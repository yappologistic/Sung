//! Long lists, of which only the part in sight exists.

use std::borrow::Cow;

use rune::{El, GrowthSpec, col};
use sung_theme::motion;

/// Where the rows of a list come from.
pub struct Rows<K, B, L> {
    /// How many there are.
    pub count: usize,
    /// How high each one is.
    pub height: f32,
    /// Another number whenever there are other keys, or the same in another order. While it stays,
    /// Rune does not ask for the key of every row each time anything in the window changes, and
    /// each of those is a piece of memory.
    pub version: u64,
    /// The key of row `i`, which must stay with its item when others come and go.
    pub key: K,
    /// Builds row `i`.
    pub build: B,
    /// What typing letters jumps by.
    pub label: L,
}

impl<K, B, L> std::fmt::Debug for Rows<K, B, L> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Rows")
            .field("count", &self.count)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}

/// A list inside a scrolling page, under whatever else the page has.
///
/// Tab enters it once, at the row that had focus last. Arrows, Home, End and letters move in it,
/// through rows that are not built yet as well.
pub fn rows<S, K, B, L>(key: &str, label: &str, rows: Rows<K, B, L>) -> El
where
    S: 'static,
    K: Fn(&S, usize) -> String + 'static,
    B: Fn(&S, usize) -> El + 'static,
    L: Fn(&S, usize) -> String + 'static,
{
    let Rows {
        count,
        height,
        version,
        key: name,
        build,
        label: said,
    } = rows;
    col()
        .key(key)
        .w_full()
        .role("list")
        .label(label)
        .focus_group()
        .focus_group_memory(true)
        // What comes first is seen by whoever is at the beginning.
        .scroll_anchor_off_top()
        // Rows that change places slide there, on the spring that panes move on.
        .growth(GrowthSpec {
            spring: motion::DEFAULT_SPATIAL,
            ..GrowthSpec::default()
        })
        .virtual_rows(
            count,
            height,
            move |s: &S, i: usize| Cow::Owned(name(s, i)),
            build,
        )
        .virtual_rows_version(version)
        // Where a caller gives other heights, they follow from the height and from what is a key.
        .virtual_row_heights::<S, f32>(move |_, _| height)
        .virtual_row_heights_version((version, height.to_bits()))
        .virtual_row_labels(move |s: &S, i: usize| Cow::Owned(said(s, i)))
}
