//! Fields to type in.

use rune::{Color, El, TextEdit, col, el, icon, row, text_input};
use sung_assets::Glyph;
use sung_theme::{Theme, metrics, motion, shape, space, type_scale};

use crate::weight::weighed;

/// A search field (T `SearchBarTokens`), or a plain one in a dialog.
#[expect(
    missing_debug_implementations,
    reason = "holds elements, which have none"
)]
pub struct Field<'a> {
    t: &'a Theme,
    key: String,
    edit: &'a TextEdit,
    label: String,
    glyph: Option<&'static Glyph>,
    trailing: Option<El>,
    bare: bool,
    found: Option<String>,
}

impl<'a> Field<'a> {
    /// A field over `edit`. `label` is its name, shown while it is empty.
    pub fn new(
        t: &'a Theme,
        key: impl Into<String>,
        edit: &'a TextEdit,
        label: impl Into<String>,
    ) -> Self {
        Self {
            t,
            key: key.into(),
            edit,
            label: label.into(),
            glyph: None,
            trailing: None,
            bare: false,
            found: None,
        }
    }

    /// Puts a glyph before the text.
    #[must_use]
    pub fn glyph(mut self, glyph: &'static Glyph) -> Self {
        self.glyph = Some(glyph);
        self
    }

    /// Puts a button after the text.
    #[must_use]
    pub fn trailing(mut self, button: Option<El>) -> Self {
        self.trailing = button;
        self
    }

    /// How many of what `noun` names there are with the words in it. Who sees the list sees it
    /// change; a screen reader is told this (WCAG 4.1.3, "Status Messages"), and nothing while
    /// the field is empty.
    #[must_use]
    pub fn found(mut self, count: usize, noun: &str) -> Self {
        self.found = Some(match count {
            _ if self.edit.text.trim().is_empty() => String::new(),
            0 => format!("No {noun}s"),
            1 => format!("1 {noun}"),
            _ => format!("{count} {noun}s"),
        });
        self
    }

    /// Leaves its fill out, for a field that stands on glass.
    #[must_use]
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    /// The element. `wire` attaches the handlers to the input inside it.
    pub fn build(self, wire: impl FnOnce(El) -> El) -> El {
        let t = self.t;
        let input = text_input(self.edit, weighed(type_scale::BODY_LARGE))
            .key(self.key)
            .single_line()
            .grow(1.0)
            .min_w(0.0)
            .h_full()
            .align_y(rune::Align::Center)
            .color(t.on_surface)
            .caret(t.on_surface, t.tertiary_container)
            .placeholder(&self.label, t.on_surface_variant)
            .label(self.label);
        row()
            .w_full()
            .h(metrics::FIELD)
            .pl(if self.glyph.is_some() {
                space::L
            } else {
                space::XL
            })
            .pr(if self.trailing.is_some() {
                space::XS
            } else {
                space::XL
            })
            .gap(space::M)
            .center_y()
            .radius(shape::full(metrics::FIELD))
            .motion(motion::FAST_EFFECTS)
            .fill(if self.bare {
                Color::TRANSPARENT
            } else {
                t.surface_container_high
            })
            .focus_within_ring(metrics::RING_OUTER, -metrics::RING_OUTER, t.on_surface)
            .children(self.glyph.map(|glyph| {
                icon(glyph.at(metrics::GLYPH), metrics::GLYPH).color(t.on_surface_variant)
            }))
            .child(wire(input))
            .children(self.trailing)
            // It is there before there is anything to tell, or its first words are not told.
            .children(self.found.map(|found| {
                el().absolute(0.0, 0.0)
                    .size(metrics::HAIRLINE, metrics::HAIRLINE)
                    .role("status")
                    .label(found)
            }))
    }
}

/// A field of a form (T `FilledTextFieldTokens`): its name stays over what is typed, and a line
/// under it helps or says what is wrong.
#[expect(
    missing_debug_implementations,
    reason = "holds a handler, which has none"
)]
pub struct TextField<'a> {
    t: &'a Theme,
    key: String,
    label: &'a str,
    edit: &'a TextEdit,
    under: Option<(&'a str, bool)>,
    secret: bool,
    first: bool,
    wire: Option<Box<dyn FnOnce(El) -> El + 'a>>,
}

impl<'a> TextField<'a> {
    /// A field over `edit` with the name `label`.
    pub fn new(t: &'a Theme, key: impl Into<String>, label: &'a str, edit: &'a TextEdit) -> Self {
        Self {
            t,
            key: key.into(),
            label,
            edit,
            under: None,
            secret: false,
            first: false,
            wire: None,
        }
    }

    /// Attaches the handlers to the input inside it.
    #[must_use]
    pub fn wired(mut self, wire: impl FnOnce(El) -> El + 'a) -> Self {
        self.wire = Some(Box::new(wire));
        self
    }

    /// A line that says where to find what is asked for.
    #[must_use]
    pub fn help(mut self, words: &'a str) -> Self {
        self.under = Some((words, false));
        self
    }

    /// What is wrong with what was typed, in place of the help.
    #[must_use]
    pub fn wrong(mut self, words: &'a str) -> Self {
        self.under = Some((words, true));
        self
    }

    /// Shows dots for what is typed, and lets nobody copy it.
    #[must_use]
    pub fn secret(mut self) -> Self {
        self.secret = true;
        self
    }

    /// Has the keyboard when the form opens.
    #[must_use]
    pub fn first(mut self) -> Self {
        self.first = true;
        self
    }

    /// The element.
    pub fn build(self) -> El {
        let t = self.t;
        let wrong = self.under.is_some_and(|(_, wrong)| wrong);
        let under = self.under.map(|(words, wrong)| {
            let ink = if wrong { t.error } else { t.on_surface_variant };
            let words = crate::paragraph(words, type_scale::BODY_SMALL, ink).px(space::L);
            // A screen reader hears it when it comes.
            if wrong { words.role("alert") } else { words }
        });
        let mut input = text_input(self.edit, weighed(type_scale::BODY_LARGE))
            .key(self.key)
            .single_line()
            .w_full()
            // The whole field is the target: the name over the words belongs to it.
            .h_full()
            .pt(metrics::FIELD_NAME)
            .px(space::L)
            .color(t.on_surface)
            .caret(t.on_surface, t.tertiary_container)
            .label(self.label)
            .invalid(wrong);
        if self.secret {
            input = input.secure();
        }
        if self.first {
            input = input.autofocus();
        }
        if let Some(wire) = self.wire {
            input = wire(input);
        }
        let name = crate::line(
            self.label,
            type_scale::BODY_SMALL,
            if wrong { t.error } else { t.on_surface_variant },
        )
        .absolute(space::L, space::S)
        .a11y_hidden()
        .inert();
        let field = el()
            .w_full()
            .h(metrics::FIELD)
            .radius(shape::MEDIUM)
            .fill(t.surface_container_highest)
            .border(1.0, if wrong { t.error } else { Color::TRANSPARENT })
            .focus_within_ring(metrics::RING_OUTER, -metrics::RING_OUTER, t.on_surface)
            .child(input)
            .child(name);
        col().w_full().gap(space::XS).child(field).children(under)
    }
}
