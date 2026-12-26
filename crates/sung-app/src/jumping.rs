//! The keyboard in a list: typing the beginning of a title to get to it, and the one row whose
//! button is a stop of the Tab key.

use std::time::{Duration, Instant};

use rune::{El, Tx};
use sung_model::{Track, fold};

use crate::App;
use crate::choosing::{Of, row};

/// After this long without a letter the next one begins anew.
const PAUSE: Duration = Duration::from_millis(900);

/// What was typed so far.
#[derive(Debug)]
pub(crate) struct Jump {
    letters: String,
    last: Instant,
}

impl Jump {
    /// This, if a letter typed now still belongs to it.
    fn at(self, now: Instant) -> Option<Self> {
        (now.duration_since(self.last) < PAUSE).then_some(self)
    }
}

/// The first title that begins with `letters`, else the first artist.
fn place<'a>(tracks: &(impl Iterator<Item = &'a Track> + Clone), letters: &str) -> Option<usize> {
    let letters = fold(letters);
    let begins = |words: &str| fold(words).starts_with(&letters);
    let title = tracks.clone().position(|track| begins(&track.title));
    title.or_else(|| {
        tracks
            .clone()
            .position(|track| begins(&track.artist_line()))
    })
}

/// `line`, the row `key` of a list, is remembered when the keyboard comes into it.
///
/// A list is one stop of the Tab key and the arrows go through it (W3C, grid pattern, "only one of
/// the focusable elements contained by the grid is included in the page tab sequence"). With a
/// button in every row that was a stop too, nobody got out of a long list. So it is one only in the
/// row the keyboard was in last, right after the row itself.
pub(crate) fn near(key: &str, line: El) -> El {
    let key = key.to_owned();
    line.on_focus_within_change(move |app: &mut App, within, tx: &mut Tx| {
        if within && !app.is_near(&key) {
            app.come_near(&key);
        } else {
            tx.live_only();
        }
    })
}

impl App {
    /// Whether the keyboard was last in the row with this key.
    pub(crate) fn is_near(&self, key: &str) -> bool {
        self.near.as_deref() == Some(key)
    }

    /// Remembers that. A press of the pointer on the button of a row does it as well, because the
    /// keyboard is given to the button when its menu closes.
    pub(crate) fn come_near(&mut self, key: &str) {
        self.near = Some(key.to_owned());
    }

    /// Takes a letter typed on a row of a list. Returns whether it was one that belongs here.
    ///
    /// Only while the ring shows that the keyboard goes through the list. After a click a letter
    /// means what it means everywhere, and a digit and a space always do as the first one.
    pub(crate) fn jump(&mut self, of: &Of, letter: &str, tx: &mut Tx) -> bool {
        let now = Instant::now();
        let before = self.jumping.take().and_then(|jump| jump.at(now));
        let starts = letter.chars().all(char::is_alphabetic) && tx.focus_visible();
        if before.is_none() && !starts {
            return false;
        }
        let mut letters = before.map_or_else(String::new, |jump| jump.letters);
        let good = letters.len();
        letters.push_str(letter);
        let found = match of {
            Of::Queue => {
                let items = &self.now.queue.items;
                let at = place(&items.iter().map(|item| &*item.track), &letters);
                at.and_then(|at| items.get(at)).map(|item| item.key)
            }
            Of::List(list) => {
                let shown = self.arranged(list);
                let songs = (0..shown.len()).filter_map(|at| shown.song(at));
                let at = place(&songs.map(|song| &**song), &letters);
                at.map(|at| row(shown.place(at)))
            }
        };
        if let Some(found) = found {
            let name = self.name_of(of, found);
            tx.scroll_into_view(&*name);
            tx.focus_when_shown(name, true);
        } else {
            // A slip does not spoil what was typed before it.
            letters.truncate(good);
        }
        self.jumping = (!letters.is_empty()).then_some(Jump { letters, last: now });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pause_begins_anew() {
        let last = Instant::now();
        let after = |millis| {
            let letters = "qu".to_owned();
            let kept = Jump { letters, last }.at(last + Duration::from_millis(millis));
            kept.map(|jump| jump.letters)
        };
        assert_eq!(after(890).as_deref(), Some("qu"));
        assert_eq!(after(900), None);
    }
}
