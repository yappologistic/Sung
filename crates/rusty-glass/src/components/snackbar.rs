//! A message that passes.

use std::fmt;

use rune::{El, IntoPressHandler, TxHandler};

use super::fab::CLOSE;
use super::{Button, Ground, IconButton, TARGET};
use crate::Group;
use crate::material3::{Fill, Role, Scheme, type_scale};
use crate::piece::length;

/// `Snackbar.kt`: `HorizontalSpacing`, `HorizontalSpacingButtonSide`, of which the target of the
/// button has 4, and `SnackbarVerticalPadding`.
const START: f32 = 16.0;
const END: f32 = 4.0;
const ABOVE: f32 = 14.0;

/// A message about what just happened, with one answer at most (`SnackbarTokens.kt`): it comes out
/// from behind the bar it belongs to, like a drop, and goes back there.
///
/// It is strong glass in the colours of the opposite theme, as Material's is opaque in them, and
/// has round ends in place of corners of 4, because it stands beside other glass. Its words are in
/// `surface`, the ink that is farthest from it, and not in Material's `inverse_on_surface`: over
/// glass that grey looks like something disabled.
///
/// When it is to go, write it with `shown` false and the same words until it has gone. Whoever
/// shows it decides for how long. Compose has 4 seconds for a short message, 10 for a long one, and
/// no end for one with an action, which waits for its answer (`SnackbarHost.kt`, `toMillis`).
///
/// There is one at a time. If a second message comes while one is there, let the first go and give
/// the second its own `key`: it is another drop, not the old one with other words.
///
/// ```
/// use rune::{Color, El, col};
/// use rusty_glass::Stage;
/// use rusty_glass::components::{Snackbar, Toolbar};
/// use rusty_glass::material3::Seed;
///
/// struct Mail { glass: Stage, archived: bool }
///
/// fn foot(mail: &Mail) -> El {
///     let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
///     let mut group = mail.glass.group("foot");
///     let bar = Toolbar::new(&scheme, "bar", "Message").el(&mut group);
///     let message = Snackbar::new(&scheme, "archived", "Conversation archived", mail.archived)
///         .behind("bar")
///         .action("Undo", |mail: &mut Mail| mail.archived = false)
///         .el(&mut group);
///     group.el(col().gap(8.0).child(message).child(bar))
/// }
/// # let _ = foot(&Mail { glass: Stage::new(), archived: true });
/// ```
pub struct Snackbar<'a> {
    scheme: &'a Scheme,
    key: String,
    words: String,
    shown: bool,
    width: f32,
    behind: Option<String>,
    action: Option<(String, TxHandler)>,
    dismiss: Option<(String, TxHandler)>,
}

impl fmt::Debug for Snackbar<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Snackbar")
            .field("key", &self.key)
            .field("words", &self.words)
            .field("shown", &self.shown)
            .finish_non_exhaustive()
    }
}

impl<'a> Snackbar<'a> {
    /// A message that says `words` and is there or not.
    pub fn new(scheme: &'a Scheme, key: &str, words: impl Into<String>, shown: bool) -> Self {
        Self {
            scheme,
            key: key.to_owned(),
            words: words.into(),
            shown,
            width: 344.0,
            behind: None,
            action: None,
            dismiss: None,
        }
    }

    /// How wide it is, in points: 344 without this. Material goes to 600. In a parent that has a
    /// width of its own and less room, it is narrower and its words take a second line.
    #[must_use]
    pub fn width(mut self, points: f32) -> Self {
        self.width = length(points);
        self
    }

    /// It comes out from behind the piece `parent` of the same group. Without this it forms where
    /// it stands.
    #[must_use]
    pub fn behind(mut self, parent: &str) -> Self {
        self.behind = Some(parent.to_owned());
        self
    }

    /// The one answer to it, a word or two.
    #[must_use]
    pub fn action<M>(
        mut self,
        label: impl Into<String>,
        handler: impl IntoPressHandler<M>,
    ) -> Self {
        self.action = Some((label.into(), handler.into_tx_handler()));
        self
    }

    /// A button that closes it, named `label` for screen readers.
    #[must_use]
    pub fn dismiss<M>(
        mut self,
        label: impl Into<String>,
        handler: impl IntoPressHandler<M>,
    ) -> Self {
        self.dismiss = Some((label.into(), handler.into_tx_handler()));
        self
    }

    /// The message as a piece of glass in `group`.
    #[must_use = "an element is there only where the view lays it out"]
    pub fn el(self, group: &mut Group) -> El {
        group.yields(false);
        let fill = Fill {
            ink: self.scheme.surface,
            ..self.scheme.fill(Role::Inverse)
        };
        let glass = fill.glass().prominent();
        let stage = group.stage().clone();
        let mut piece = group
            .piece(&self.key, glass)
            .radius(TARGET * 0.5)
            .quick()
            .shown(self.shown);
        if let Some(parent) = &self.behind {
            piece = piece.behind(parent);
        }
        let ground = Ground::new(self.scheme, &stage, glass, &piece.ink());
        let ends = match (&self.action, &self.dismiss) {
            // The cross stands in the middle of the round end.
            (_, Some(_)) => 0.0,
            (Some(_), None) => END,
            (None, None) => START,
        };
        let content = rune::row()
            .w_full()
            .min_h(TARGET)
            .items_center()
            .pl(START)
            .pr(ends)
            .child(
                rune::text(self.words)
                    .font(type_scale::BODY_MEDIUM)
                    .live_text_color(ground.ink())
                    .wrap()
                    .max_lines(2)
                    .py(ABOVE)
                    .min_w(0.0)
                    .grow(1.0),
            )
            .children(self.action.map(|(label, press)| {
                Button::new(self.scheme, &format!("{}/action", self.key), label)
                    .words(ground.words(self.scheme.inverse_primary))
                    .on_press(press)
                    .on(&ground)
            }))
            .children(self.dismiss.map(|(label, press)| {
                IconButton::new(self.scheme, &format!("{}/dismiss", self.key), &CLOSE, label)
                    .on_press(press)
                    .on(&ground)
            }));
        piece.child(content).el()
            .w(self.width)
            .max_w_full()
            // Read out when it comes, and after what is being said.
            .role("status")
    }
}
