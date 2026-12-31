//! A field to search with.

use std::fmt;
use std::rc::Rc;

use rune::{Color, El, Icon, InputMode, IntoPressHandler, TextEdit, Tx, TxHandler, edit_access};

use super::fab::CLOSE;
use super::{Ground, IconButton, TARGET};
use crate::Group;
use crate::material3::{Scheme, type_scale};
use crate::piece::length;

/// `SearchBarTokens.kt`: `ContainerHeight`, `IconSize`; and the space before and after the
/// buttons (`SearchBar.kt`, `SearchBarIconOffsetX`), which are as wide as a target.
const HEIGHT: f32 = 56.0;
const ICON: f32 = 24.0;
const BESIDE: f32 = 4.0;
/// Between the words and the end, where nothing else stands.
const END: f32 = 16.0;
/// The least of `SearchBarWidth.Bounded` (`SearchBar.kt`), which goes to 720.
const WIDTH: f32 = 360.0;
/// The share of the ink under words that are selected.
const SELECTED: f32 = 0.24;

/// Material's `search`, drawn as a line.
static SEARCH: Icon = Icon {
    name: "rusty-glass-search",
    view: 24.0,
    body: r#"<path d="M10 4.500a5.500 5.500 0 1 1 0 11 5.500 5.500 0 0 1 0-11zM14.200 14.200L19.500 19.500" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"#,
};

/// Ties the field to the state of the app, and makes two more handlers for it: one that empties the
/// field, and one that puts the caret into it.
type Wire = Box<dyn FnOnce(El, String) -> (El, TxHandler, TxHandler)>;

/// A search bar that floats over what it searches (`SearchBarTokens.kt`): one line to type in on a
/// pill of glass, a sign before it, and a button that empties it while there is something to empty.
///
/// The words live in a [`TextEdit`](rune::TextEdit) of the app, which has the caret, the selection
/// and the history. What they find is the app's to show. A bar is 56 high, as a floating button is,
/// so the two can stand side by side.
///
/// It has no ring for the keyboard: the caret is there, as in every field of Material.
///
/// ```
/// use rune::{Color, El, TextEdit, row};
/// use rusty_glass::Stage;
/// use rusty_glass::components::SearchBar;
/// use rusty_glass::material3::Seed;
///
/// struct Mail { glass: Stage, words: TextEdit, found: usize }
///
/// fn search(mail: &Mail) -> El {
///     let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
///     let mut group = mail.glass.group("search");
///     let bar = SearchBar::new(&scheme, "search", "Search in mail", &mail.words)
///         .on_edit(|mail: &mut Mail| &mut mail.words)
///         .on_submit(|mail: &mut Mail| mail.found = 0)
///         .clear("Clear")
///         .el(&mut group);
///     group.el(row().child(bar))
/// }
/// # let _ = search(&Mail { glass: Stage::new(), words: TextEdit::default(), found: 0 });
/// ```
pub struct SearchBar<'a> {
    scheme: &'a Scheme,
    key: String,
    label: String,
    words: &'a TextEdit,
    width: f32,
    leading: Option<IconButton<'a>>,
    trailing: Option<IconButton<'a>>,
    clear: Option<String>,
    wire: Option<Wire>,
    submit: Option<TxHandler>,
}

impl fmt::Debug for SearchBar<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Not what was typed, which is nobody's business.
        f.debug_struct("SearchBar")
            .field("key", &self.key)
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}

impl<'a> SearchBar<'a> {
    /// A bar that shows `words`, and `label` while there are none. The label is its name as well.
    pub fn new(
        scheme: &'a Scheme,
        key: &str,
        label: impl Into<String>,
        words: &'a TextEdit,
    ) -> Self {
        Self {
            scheme,
            key: key.to_owned(),
            label: label.into(),
            words,
            width: WIDTH,
            leading: None,
            trailing: None,
            clear: None,
            wire: None,
            submit: None,
        }
    }

    /// How wide it is where there is room, in points: 360 without this. Material goes to 720. In a
    /// narrower parent it is as wide as that, but never so narrow that its buttons leave less than
    /// [`TARGET`](super::TARGET) for the words.
    #[must_use]
    pub fn width(mut self, points: f32) -> Self {
        self.width = length(points);
        self
    }

    /// A button in place of the sign, such as one that goes back.
    #[must_use]
    pub fn leading(mut self, button: IconButton<'a>) -> Self {
        self.leading = Some(button);
        self
    }

    /// A button at the end, such as one for the account.
    #[must_use]
    pub fn trailing(mut self, button: IconButton<'a>) -> Self {
        self.trailing = Some(button);
        self
    }

    /// Where the words are kept. Without this nothing can be typed.
    #[must_use]
    pub fn on_edit<S: 'static>(
        mut self,
        words: impl for<'s> Fn(&'s mut S) -> &'s mut TextEdit + 'static,
    ) -> Self {
        self.wire = Some(Box::new(move |field, key| {
            let words = Rc::new(words);
            let (own, sign) = (Rc::clone(&words), key.clone());
            let empty = move |state: &mut S, tx: &mut Tx| {
                words(state).clear();
                tx.focus(&*key, false);
            };
            let field = field.on_edit(edit_access(move |state: &mut S| own(state)));
            let enter = move |_: &mut S, tx: &mut Tx| tx.focus(&*sign, false);
            (field, empty.into_tx_handler(), enter.into_tx_handler())
        }));
        self
    }

    /// Return was pressed in it.
    #[must_use]
    pub fn on_submit<M>(mut self, handler: impl IntoPressHandler<M>) -> Self {
        self.submit = Some(handler.into_tx_handler());
        self
    }

    /// A button at the end that empties it, named `label` for screen readers. It is there while
    /// there are words.
    #[must_use]
    pub fn clear(mut self, label: impl Into<String>) -> Self {
        self.clear = Some(label.into());
        self
    }

    /// The bar as a piece of glass in `group`.
    #[must_use = "an element is there only where the view lays it out"]
    pub fn el(self, group: &mut Group) -> El {
        let glass = self.scheme.glass();
        let stage = group.stage().clone();
        // Also the button that is only there while there are words: the bar keeps its width when it
        // comes, and the caret its field.
        let button = |button: &IconButton<'_>| button.across().max(TARGET);
        let first = self.leading.as_ref().map_or(TARGET, button);
        let clear = self.clear.as_ref().map_or(0.0, |_| TARGET);
        let last = self.trailing.as_ref().map_or(0.0, button);
        let least = BESIDE + first + BESIDE + TARGET + (clear + last + BESIDE).max(END);
        let width = self.width.max(least);
        // Focus finds it by this in the whole window.
        let field_key = group.scoped(&format!("{}/words", self.key));
        let piece = (group.piece(&self.key, glass).pill()).size(width, HEIGHT);
        let piece = piece.yields(false, least);
        let ground = Ground::new(self.scheme, &stage, glass, &piece.ink());
        // Rune takes one colour for the prompt of a field. While the glass changes under it, it is
        // words of their own in the same place, which can follow.
        let quiet = ground.quiet();
        let asks = self.words.text.is_empty() && !self.words.is_composing();
        let prompt = asks.then(|| ground.on_its_way(quiet, None)).flatten();
        let prompt = prompt.map(|ink| {
            let left = BESIDE + first + BESIDE;
            // There is no cross while there are no words.
            let right = if self.trailing.is_some() {
                last + BESIDE
            } else {
                END
            };
            rune::row()
                .pin(Some(left), Some(0.0), Some(right), Some(0.0))
                .items_center()
                .inert()
                .a11y_hidden()
                .child(
                    rune::text(self.label.clone())
                        .font(type_scale::BODY_LARGE)
                        .live_text_color(&ink)
                        .truncate(),
                )
        });
        let shown = if prompt.is_some() {
            Color::TRANSPARENT
        } else {
            quiet
        };
        let mut field = rune::text_input(self.words, type_scale::BODY_LARGE)
            .key(&*field_key)
            .single_line()
            .role("searchbox")
            .label(&*self.label)
            .input_mode(InputMode::Search)
            .placeholder(self.label, shown)
            .live_text_color(ground.ink())
            .caret(ground.accent(self.scheme.primary), ground.film(SELECTED))
            .no_focus_ring()
            .min_w(0.0)
            .grow(1.0);
        if let Some(submit) = self.submit {
            field = field.on_submit_handler(submit);
        }
        let (field, empty, enter) = match self.wire {
            Some(wire) => {
                let (field, empty, enter) = wire(field, field_key);
                (field, Some(empty), Some(enter))
            }
            None => (field, None, None),
        };
        let first = if let Some(button) = self.leading {
            button.on(&ground)
        } else {
            let sign = rune::row()
                .size(TARGET, TARGET)
                .center()
                .role("none")
                .a11y_hidden()
                .child(rune::icon(&SEARCH, ICON).live_text_color(ground.ink()));
            // A press on it goes to the field, as one on a label does.
            match enter {
                Some(enter) => sign.on_press(enter),
                None => sign,
            }
        };
        let clear = (self.clear.zip(empty))
            .filter(|_| !self.words.text.is_empty())
            .map(|(label, empty)| {
                IconButton::new(self.scheme, &format!("{}/clear", self.key), &CLOSE, label)
                    .on_press(empty)
                    .on(&ground)
            });
        let last = self.trailing.map(|button| button.on(&ground));
        let end = if clear.is_some() || last.is_some() {
            BESIDE
        } else {
            END
        };
        let content = rune::row()
            .w_full()
            .h(HEIGHT)
            .items_center()
            .pl(BESIDE)
            .pr(end)
            .child(first)
            .child(rune::el().size(BESIDE, 0.0))
            .children(prompt)
            .child(field)
            .children(clear)
            .children(last);
        piece.child(content).el().role("search")
    }
}
