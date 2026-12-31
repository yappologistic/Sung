//! What is chosen in a list: one of several, or each by itself.

use std::fmt;

use rune::{Color, El, Icon, IntoPressHandler, Orientation, Tx, TxHandler};

use super::menu::{Choose, chooser};
use super::{Ground, RING, TARGET};
use crate::material3::{MotionScheme, state, type_scale};

/// The circle under the pointer: `StateLayerSize` of `RadioButtonTokens.kt` and of
/// `CheckboxTokens.kt`.
const LAYER: f32 = 40.0;
/// `RadioButtonTokens.kt`, `IconSize`, and `CheckboxTokens.kt`, `ContainerSize`.
const RADIO: f32 = 20.0;
const BOX: f32 = 18.0;
/// Both signs have this much room, so that the words of a radio button and of a box line up.
const SIGN: f32 = RADIO;
/// `RadioStrokeWidth` and `CheckboxDefaults.StrokeWidth`.
const STROKE: f32 = 2.0;
/// `RadioButton.kt`: `RadioButtonDotSize` without the stroke, which is taken from it as it is drawn.
const DOT: f32 = 12.0 - STROKE;
/// `Checkbox.kt`, `RadiusSize`.
const CORNER: f32 = 2.0;
/// Between the sign and its words: `RadioGroupSample` in `RadioButtonSamples.kt`.
const BETWEEN: f32 = 16.0;
/// Over and under the words, where they take more than one line: as much as keeps them clear of the
/// focus ring and of the words of the next choice.
const ABOVE: f32 = 8.0;

/// The check of `drawCheck` in `Checkbox.kt`, on a box of 18.
static CHECK: Icon = Icon {
    name: "rusty-glass-check",
    view: 18.0,
    body: r#"<path d="M4.500 9l2.700 2.700 6.300-6.300" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="square"/>"#,
};

/// One of several, all in sight, each with its words beside it: Material's radio buttons
/// (`RadioButtonTokens.kt`).
///
/// For a dialog or a page of settings, on a [`Ground::solid`], or on a panel of glass. What is shown
/// and how, on a bar, is better chosen with [`Segments`](super::Segments), and one of many with a
/// [`Menu`](super::Menu).
///
/// The words are a part of the target, and take a second line where they have to. The circle under
/// the pointer and the focus ring go 10 points past both ends of it.
///
/// The group is one stop for Tab. The arrow keys go from choice to choice and choose, as in every
/// group of radio buttons (<https://www.w3.org/WAI/ARIA/apg/patterns/radio/>).
///
/// ```
/// use rune::{Color, El};
/// use rusty_glass::Stage;
/// use rusty_glass::components::{Button, Dialog, RadioGroup};
/// use rusty_glass::material3::Seed;
///
/// #[derive(Default)]
/// struct Library { glass: Stage, sorts: bool, by: usize }
///
/// fn sorting(library: &Library) -> El {
///     let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
///     let by = RadioGroup::new("by", "Sort by", library.by)
///         .item("Title")
///         .item("Author")
///         .item("Date added")
///         .on_choose(|library: &mut Library, by, _| library.by = by);
///     let done = Button::new(&scheme, "done", "Done")
///         .on_press(|library: &mut Library| library.sorts = false);
///     Dialog::new(&scheme, &library.glass, "sort", "Sort by", library.sorts)
///         .child(|ground| by.on(ground))
///         .action(done)
///         .on_dismiss(|library: &mut Library| library.sorts = false)
///         .el()
/// }
/// # let _ = sorting(&Library { sorts: true, ..Library::default() });
/// ```
pub struct RadioGroup {
    key: String,
    label: String,
    selected: usize,
    items: Vec<String>,
    disabled: bool,
    choose: Option<Choose>,
}

impl fmt::Debug for RadioGroup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RadioGroup")
            .field("key", &self.key)
            .field("selected", &self.selected)
            .field("items", &self.items.len())
            .finish_non_exhaustive()
    }
}

impl RadioGroup {
    /// No choices yet, `selected` counted from 0, and `label` for screen readers. Where nothing is
    /// chosen, `selected` is any number beyond the last choice.
    pub fn new(key: &str, label: impl Into<String>, selected: usize) -> Self {
        Self {
            key: key.to_owned(),
            label: label.into(),
            selected,
            items: Vec::new(),
            disabled: false,
            choose: None,
        }
    }

    /// Adds a choice, under those before it.
    #[must_use]
    pub fn item(mut self, label: impl Into<String>) -> Self {
        self.items.push(label.into());
        self
    }

    /// Greys all of it out and stops it from answering.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Which choice was pressed, or reached with an arrow key, counted from 0.
    #[must_use]
    pub fn on_choose<S: 'static>(
        mut self,
        choose: impl Fn(&mut S, usize, &mut Tx) + 'static,
    ) -> Self {
        self.choose = Some(chooser(choose));
        self
    }

    /// The choices on their ground.
    #[must_use = "an element is there only where the view lays it out"]
    pub fn on(self, ground: &Ground<'_>) -> El {
        let (key, selected, choose) = (self.key, self.selected, self.choose);
        let items = self.items.into_iter().enumerate().map(|(index, label)| {
            let row = Row {
                key: format!("{key}/{index}"),
                label,
                on: index == selected,
                disabled: self.disabled,
                press: choose.as_ref().map(|choose| choose(index)),
            };
            let on = row.on;
            let dot = |ink| {
                let side = if on { DOT } else { 0.0 };
                let from = (RADIO - side) * 0.5;
                let dot = rune::el()
                    .absolute(from, from)
                    .size(side, side)
                    // Round at every size on the way.
                    .radius(DOT)
                    .frame_motion(MotionScheme::EXPRESSIVE.fast_spatial);
                ground.filled(dot, ink)
            };
            let sign = |ink| {
                let ring = rune::el().size(RADIO, RADIO).radius(RADIO * 0.5);
                ground.edged(ring, STROKE, ink).child(dot(ink))
            };
            row.el(ground, "radio", sign).focus_selected(on)
        });
        rune::col()
            .key(&*key)
            .role("radiogroup")
            .label(self.label)
            .orientation(Orientation::Vertical)
            .focus_group()
            .children(items)
    }
}

/// Something that is so or not, with its words beside it (`CheckboxTokens.kt`).
///
/// For one of several things in a list of which any number may hold, and for what takes effect with
/// the answer of a dialog. What takes effect at once is a [`Switch`](super::Switch), and what a bar
/// turns on and off a button that is [`checked`](super::IconButton::checked).
///
/// The words are a part of the target, and take a second line where they have to. The circle under
/// the pointer and the focus ring go 10 points past both ends of it.
///
/// ```
/// use rune::{Color, El, col};
/// use rusty_glass::Stage;
/// use rusty_glass::components::{Checkbox, Ground};
/// use rusty_glass::material3::{Fill, Seed};
///
/// struct Export { glass: Stage, covers: bool }
///
/// fn options(export: &Export) -> El {
///     let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
///     let page = Fill { color: scheme.surface, ink: scheme.on_surface };
///     let ground = Ground::solid(&scheme, &export.glass, page);
///     let covers = Checkbox::new("covers", "With the covers", export.covers)
///         .on_press(|export: &mut Export| export.covers = !export.covers);
///     col().fill(page.color).child(covers.on(&ground))
/// }
/// # let _ = options(&Export { glass: Stage::new(), covers: true });
/// ```
pub struct Checkbox {
    row: Row,
}

impl fmt::Debug for Checkbox {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Checkbox")
            .field("key", &self.row.key)
            .field("on", &self.row.on)
            .finish_non_exhaustive()
    }
}

impl Checkbox {
    /// A box that says `label`, which is checked if `on`.
    pub fn new(key: &str, label: impl Into<String>, on: bool) -> Self {
        Self {
            row: Row {
                key: key.to_owned(),
                label: label.into(),
                on,
                disabled: false,
                press: None,
            },
        }
    }

    /// Greys it out and stops it from answering.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.row.disabled = disabled;
        self
    }

    /// What a press does. Any handler that [`El::on_press`](rune::El::on_press) takes.
    #[must_use]
    pub fn on_press<M>(mut self, handler: impl IntoPressHandler<M>) -> Self {
        self.row.press = Some(handler.into_tx_handler());
        self
    }

    /// The box and its words on their ground.
    #[must_use = "an element is there only where the view lays it out"]
    pub fn on(self, ground: &Ground<'_>) -> El {
        let on = self.row.on;
        let sign = |ink| {
            let mark = rune::icon(&CHECK, BOX).shrink_by(0.0);
            let mark = ground.drawn_over(mark, Ground::over(ink, ground.scheme().on_primary), ink);
            // Drawn from left to right, as a hand does it. The way back is that of the colours.
            let check = rune::el()
                .absolute(0.0, 0.0)
                .unmirrored()
                .size(if on { BOX } else { 0.0 }, BOX)
                .clip_x()
                .frame_motion(MotionScheme::EXPRESSIVE.default_spatial)
                .child(mark);
            let square = rune::el().size(BOX, BOX).radius(CORNER);
            let square = ground.edged(square, STROKE, ink);
            let square = if on {
                ground.filled(square, ink)
            } else {
                square.fill(Color::TRANSPARENT)
            };
            square.child(check)
        };
        self.row.el(ground, "checkbox", sign)
    }
}

/// A sign and its words, which are one target.
struct Row {
    key: String,
    label: String,
    on: bool,
    disabled: bool,
    press: Option<TxHandler>,
}

impl Row {
    /// `sign` gets the colour it has to have.
    fn el(self, ground: &Ground<'_>, role: &'static str, sign: impl FnOnce(Color) -> El) -> El {
        let ink = match (self.on, self.disabled) {
            // `DisabledSelectedIconColor`: one that cannot be used has no colour.
            (_, true) => ground.line(),
            (true, false) => ground.accent(ground.scheme().primary),
            (false, false) => ground.quiet(),
        };
        let around = (SIGN - LAYER) * 0.5;
        let circle = || {
            let circle = rune::el().size(LAYER, LAYER).radius(LAYER * 0.5);
            circle.fill(Color::TRANSPARENT).a11y_hidden()
        };
        let mut layer = circle().absolute(around, around);
        if !self.disabled {
            layer = layer.group_fill(ground.hovered()).child(
                circle()
                    .absolute(0.0, 0.0)
                    .group_press()
                    .press_fill(ground.pressed()),
            );
        }
        let sign = rune::el()
            .size(SIGN, SIGN)
            .center()
            .shrink_by(0.0)
            .child(layer)
            .child(sign(ink).motion(MotionScheme::EXPRESSIVE.fast_effects));
        let words = rune::text(&*self.label)
            .font(type_scale::BODY_LARGE)
            // Also inside a word that is longer than the line.
            .wrap_anywhere()
            .py(ABOVE)
            .min_w(0.0)
            .shrink()
            .live_text_color(ground.ink());
        let mut content = rune::row()
            .shrink()
            .items_center()
            .gap(BETWEEN)
            .child(ground.paced(sign))
            .child(words);
        if self.disabled {
            content = content.layer_opacity(state::DISABLED);
        }
        // Around the words as well, which are pressed too, and round as the circle is.
        let above = (TARGET - LAYER) * 0.5;
        let ring = rune::el()
            .pin(Some(around), Some(above), Some(around), Some(above))
            .radius(LAYER * 0.5)
            .inert()
            .a11y_hidden()
            .focus_ring(RING[0], RING[1], ground.line());
        let row = rune::row()
            .key(self.key)
            .min_h(TARGET)
            .items_center()
            .role(role)
            .label(self.label)
            .checked(self.on)
            .disabled(self.disabled)
            .focusable(true)
            .press_on_return()
            .no_focus_ring()
            .hover_group()
            .press_group()
            .child(ring)
            .child(content);
        match self.press {
            Some(press) if !self.disabled => row.on_press(press),
            _ => row,
        }
    }
}
