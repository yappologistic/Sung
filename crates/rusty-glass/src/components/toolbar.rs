//! A bar of tools that floats, and an action beside it.

use std::fmt;

use rune::{El, Orientation, ScrollSpec};

use super::{Fab, Ground, IconButton, TARGET};
use crate::Group;
use crate::material3::Scheme;

/// `FloatingToolbarTokens.kt`: `HorizontalContainerHeight` and `VerticalContainerWidth`,
/// `ContainerLeadingSpace`, `ContainerBetweenSpace`.
const THICK: f32 = 64.0;
const ENDS: f32 = 8.0;
const BETWEEN: f32 = 4.0;

type Make<'a> = Box<dyn FnOnce(&Ground<'a>) -> El + 'a>;

/// A floating toolbar (`FloatingToolbarTokens.kt`): one piece of glass, with buttons on it that
/// answer as Material's do, and if the page has one, an action that parts from the bar like a drop
/// and runs back into it.
///
/// Where its parent has less room than its tools want, they scroll in it, as Material's do.
///
/// See the example at [`components`](crate::components).
pub struct Toolbar<'a> {
    scheme: &'a Scheme,
    key: String,
    label: String,
    vertical: bool,
    items: Vec<Make<'a>>,
    /// Whether everything on it is a button, so that the arrow keys are free to go between them.
    plain: bool,
    action: Option<(Fab<'a>, bool)>,
    shown: bool,
}

impl fmt::Debug for Toolbar<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Toolbar")
            .field("key", &self.key)
            .field("vertical", &self.vertical)
            .field("items", &self.items.len())
            .finish_non_exhaustive()
    }
}

impl<'a> Toolbar<'a> {
    /// An empty bar. `label` is its name for screen readers.
    pub fn new(scheme: &'a Scheme, key: &str, label: impl Into<String>) -> Self {
        Self {
            scheme,
            key: key.to_owned(),
            label: label.into(),
            vertical: false,
            items: Vec::new(),
            plain: true,
            action: None,
            shown: true,
        }
    }

    /// Its tools stand under each other, and the action below them. A [`Slider`](super::Slider) on
    /// it stands up as well.
    #[must_use]
    pub fn vertical(mut self) -> Self {
        self.vertical = true;
        self
    }

    /// Adds a button. It lies on the bar, so it is solid.
    #[must_use]
    pub fn item(mut self, button: IconButton<'a>) -> Self {
        self.items.push(Box::new(move |ground| button.on(ground)));
        self
    }

    /// Adds anything else, made for the ground it lies on: a [`Slider`](super::Slider), words, a
    /// [`Button`](super::Button). Every button is a stop for Tab then, because a slider needs the
    /// arrow keys.
    #[must_use]
    pub fn child(mut self, make: impl FnOnce(&Ground<'a>) -> El + 'a) -> Self {
        self.items.push(Box::new(make));
        self.plain = false;
        self
    }

    /// An action beside the bar, at its end. It comes out of the bar when `out` becomes true, and
    /// goes back into it. Its room in the layout stays.
    #[must_use]
    pub fn action(mut self, action: Fab<'a>, out: bool) -> Self {
        self.action = Some((action, out));
        self
    }

    /// Whether the bar is there, with its action.
    #[must_use]
    pub fn shown(mut self, shown: bool) -> Self {
        self.shown = shown;
        self
    }

    /// The bar and its action, as pieces of glass in `group`.
    #[must_use = "an element is there only where the view lays it out"]
    pub fn el(self, group: &mut Group) -> El {
        let line = || {
            if self.vertical {
                rune::col()
            } else {
                rune::row()
            }
        };
        let glass = self.scheme.glass();
        group.yields(self.vertical);
        let runs = group.scoped(&format!("{}/tools", self.key));
        let piece = group.piece(&self.key, glass).pill().shown(self.shown);
        let ground = Ground::of(self.scheme, &piece).standing(self.vertical);
        let mut tools = line()
            .items_center()
            .gap(BETWEEN)
            .role("toolbar")
            .orientation(if self.vertical {
                Orientation::Vertical
            } else {
                Orientation::Horizontal
            })
            .label(self.label)
            .children(self.items.into_iter().map(|make| make(&ground)));
        if self.plain {
            tools = tools.focus_group();
        }
        let across = (THICK - TARGET) * 0.5;
        tools = if self.vertical {
            tools.py(ENDS).px(across)
        } else {
            tools.px(ENDS).py(across)
        };
        // Where there is room for all of it nothing scrolls.
        let tools = if self.vertical {
            rune::col()
                .max_h_full()
                .scroll(ScrollSpec::default())
                .scroll_edge_fade(ENDS)
        } else {
            rune::row().max_w_full().scroll_x().scroll_edge_fade(ENDS)
        }
        .key(runs)
        .child(tools.shrink_by(0.0));
        let bar = piece.child(tools).el().shrink();
        let bar = if self.vertical {
            bar.w(THICK).min_h(THICK)
        } else {
            bar.h(THICK).min_w(THICK)
        };
        let whole = line().items_center().gap(super::GAP).child(bar);
        let whole = if self.vertical {
            whole.max_h_full()
        } else {
            whole.max_w_full()
        };
        match self.action {
            Some((action, out)) => {
                let action = action.behind(&self.key).shown(out && self.shown);
                whole.child(action.el(group))
            }
            None => whole,
        }
    }
}
