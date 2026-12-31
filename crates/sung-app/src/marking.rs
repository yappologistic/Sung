//! Lines of the words that are marked, to be copied together.
//!
//! A line is marked in the menu it opens, or with Shift, which also takes everything between in.
//! Ctrl+C copies what is marked, and Escape takes the marks away.

use std::ops::RangeInclusive;

use rune::Tx;
use sung_assets::{CHECK, CLOSE, COPY};
use sung_language::{tr, trn};
use sung_model::Lyrics;
use sung_ui::Item;

use crate::App;
use crate::menus::{Lines, Title};
use crate::overlays::Act;
use crate::verses;

/// The lines from one to another, whichever comes first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Marked {
    /// Where the marking began.
    from: usize,
    /// Where it was taken to.
    to: usize,
}

impl Marked {
    pub(crate) fn lines(self) -> RangeInclusive<usize> {
        self.from.min(self.to)..=self.from.max(self.to)
    }
}

/// What is said of some lines.
fn text(words: &Lyrics, lines: impl Iterator<Item = usize>) -> String {
    let said = lines.filter_map(|at| words.lines.get(at));
    let said: Vec<&str> = said.map(|line| line.text.trim()).collect();
    said.join("\n").trim().to_owned()
}

/// All of the words.
pub(crate) fn all(words: &Lyrics) -> String {
    text(words, 0..words.lines.len())
}

/// What can be done with a line.
pub(crate) fn menu(app: &App, line: usize) -> Lines {
    let mut lines = Vec::new();
    if let Some(words) = verses::words(app) {
        let marked = app.marked.filter(|marked| marked.lines().contains(&line));
        let chosen = marked.map_or(line..=line, Marked::lines);
        let count = chosen.clone().count();
        let copy = match count {
            1 => tr!("Copy this line").to_owned(),
            count => trn!(count, "Copy 1 line", "Copy {count} lines"),
        };
        lines.push((
            Item::new("line copy", &COPY, copy),
            Act::Copy(text(words, chosen)),
        ));
        if marked.is_none() {
            let to = if app.marked.is_some() {
                tr!("Mark up to here")
            } else {
                tr!("Mark from here")
            };
            lines.push((Item::new("line mark", &CHECK, to), Act::Mark(Some(line))));
        }
        if app.marked.is_some() {
            let none = Item::new("line unmark", &CLOSE, tr!("Take marks away"));
            lines.push((none, Act::Mark(None)));
        }
        lines.push((
            Item::new("line copy all", &COPY, tr!("Copy all lyrics")).apart(),
            Act::Copy(all(words)),
        ));
    }
    Lines {
        title: Title::named(tr!("Lyrics")),
        lines,
    }
}

impl App {
    /// Marks everything up to a line, or that line alone if nothing is marked yet. `None` takes
    /// the marks away.
    pub(crate) fn mark(&mut self, line: Option<usize>) {
        self.marked = line.map(|to| Marked {
            from: self.marked.map_or(to, |marked| marked.from),
            to,
        });
    }

    /// Copies the marked lines. Returns whether there are any in sight.
    pub(crate) fn copy_marked(&mut self, tx: &mut Tx) -> bool {
        let marked = self.marked.filter(|_| self.lyrics_shown());
        let said = marked.and_then(|marked| Some(text(verses::words(self)?, marked.lines())));
        if let Some(said) = said {
            tx.copy(said);
            return true;
        }
        false
    }
}
