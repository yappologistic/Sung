//! A button with a second one for more of its kind.

use std::fmt;

use rune::{El, Icon, IntoPressHandler, TxHandler};

use super::button::Joint;
use super::button_group::CONNECTED;
use super::menu::home;
use super::{Button, IconButton, Size};
use crate::Group;
use crate::material3::{Role, Scheme, shape};

/// Material's `keyboard_arrow_down`, drawn as a line.
static DOWN: Icon = Icon {
    name: "rusty-glass-down",
    view: 24.0,
    body: r#"<path d="M7 10l5 5 5-5" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// From `SplitButtonSmallTokens.kt` and its four siblings: how wide the second part is with
/// `TrailingButtonLeadingSpace` and `TrailingButtonTrailingSpace`, its `TrailingIconSize`,
/// `InnerCornerSize` with `InnerPressedCornerCornerSize`, and the `LeadingButtonTrailingSpace` of the
/// first part.
const fn numbers(size: Size) -> ([f32; 2], [f32; 2], f32) {
    match size {
        Size::ExtraSmall => ([48.0, 22.0], [shape::EXTRA_SMALL, shape::SMALL], 10.0),
        Size::Small => ([48.0, 22.0], [shape::EXTRA_SMALL, shape::MEDIUM], 12.0),
        Size::Medium => ([56.0, 26.0], [shape::EXTRA_SMALL, shape::MEDIUM], 24.0),
        Size::Large => ([96.0, 38.0], [shape::SMALL, shape::LARGE_INCREASED], 48.0),
        Size::ExtraLarge => ([136.0, 50.0], [shape::MEDIUM, shape::LARGE_INCREASED], 64.0),
    }
}

/// A button for what is usually meant, and beside it one for the other ways to do it
/// (`SplitButtonSmallTokens.kt` and the other four): two pieces of glass that together have the
/// shape of one button.
///
/// The second part opens a [`Menu`](super::Menu), which takes the whole button. It is round while
/// that is open, and its arrow points up.
///
/// ```
/// use rune::{Color, El, row};
/// use rusty_glass::Stage;
/// use rusty_glass::components::{Menu, MenuItem, SplitButton};
/// use rusty_glass::material3::Seed;
///
/// struct Draft { glass: Stage, open: bool, sent: bool }
///
/// fn send(draft: &Draft) -> El {
///     let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
///     let mut group = draft.glass.group("send");
///     let send = SplitButton::new(&scheme, "send", "Send", "More ways to send")
///         .on_press(|draft: &mut Draft| draft.sent = true)
///         .on_more(|draft: &mut Draft| draft.open = true);
///     let menu = Menu::new(&scheme, "ways", send, draft.open)
///         .item(MenuItem::new("Send tomorrow"))
///         .item(MenuItem::new("Save as a draft"))
///         .on_choose(|draft: &mut Draft, _way, _| draft.open = false)
///         .on_dismiss(|draft: &mut Draft| draft.open = false)
///         .el(&mut group);
///     group.el(row().child(menu))
/// }
/// # let _ = send(&Draft { glass: Stage::new(), open: true, sent: false });
/// ```
pub struct SplitButton<'a> {
    scheme: &'a Scheme,
    key: String,
    label: String,
    more: String,
    icon: Option<&'static Icon>,
    size: Size,
    color: Role,
    open: bool,
    disabled: bool,
    press: Option<TxHandler>,
    toggle: Option<TxHandler>,
}

impl fmt::Debug for SplitButton<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SplitButton")
            .field("key", &self.key)
            .field("size", &self.size)
            .field("open", &self.open)
            .finish_non_exhaustive()
    }
}

impl<'a> SplitButton<'a> {
    /// A button that says `label`, and one named `more` for screen readers and as its tooltip.
    pub fn new(
        scheme: &'a Scheme,
        key: &str,
        label: impl Into<String>,
        more: impl Into<String>,
    ) -> Self {
        Self {
            scheme,
            key: key.to_owned(),
            label: label.into(),
            more: more.into(),
            icon: None,
            size: Size::default(),
            color: Role::Surface,
            open: false,
            disabled: false,
            press: None,
            toggle: None,
        }
    }

    /// An icon before the words.
    #[must_use]
    pub fn icon(mut self, icon: &'static Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// How large both parts are.
    #[must_use]
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// The colour of both parts.
    #[must_use]
    pub fn color(mut self, role: Role) -> Self {
        self.color = role;
        self
    }

    /// Greys out both parts and stops them from answering.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Nothing any more: both parts turn with the [`El::dir`](rune::El::dir) they are laid out in,
    /// and once had to be told.
    #[deprecated(note = "both parts turn with the direction they are laid out in")]
    #[must_use]
    pub fn right_to_left(self, _backward: bool) -> Self {
        self
    }

    /// What a press on the first part does.
    #[must_use]
    pub fn on_press<M>(mut self, handler: impl IntoPressHandler<M>) -> Self {
        self.press = Some(handler.into_tx_handler());
        self
    }

    /// What a press on the second part does: it opens the menu.
    #[must_use]
    pub fn on_more<M>(mut self, handler: impl IntoPressHandler<M>) -> Self {
        self.toggle = Some(handler.into_tx_handler());
        self
    }

    /// Whether its menu is open. A [`Menu`](super::Menu) says so itself.
    #[must_use]
    pub fn expanded(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// The key of the part that the menu comes out of.
    pub(super) fn more_key(&self) -> String {
        format!("{}/more", self.key)
    }

    /// The name of that part.
    pub(super) fn more_name(&self) -> &str {
        &self.more
    }

    /// Both parts, as pieces of glass in `group`.
    #[must_use = "an element is there only where the view lays it out"]
    pub fn el(self, group: &mut Group) -> El {
        let (part, [inner, tight], end) = numbers(self.size);
        let round = shape::full(self.size.height());
        let more_key = self.more_key();
        let mut first = Button::new(self.scheme, &self.key, self.label)
            .size(self.size)
            .color(self.color)
            .disabled(self.disabled)
            .part([round, inner], end)
            .joint(Joint {
                sides: [round, inner],
                pressed: [round, tight],
                words: true,
            });
        if let Some(icon) = self.icon {
            first = first.icon(icon);
        }
        if let Some(press) = self.press {
            first = first.on_press(press);
        }
        // `TrailingButtonSelectedCornerSizePercent`: 50.
        let [start, held] = if self.open {
            [round; 2]
        } else {
            [inner, tight]
        };
        let mut second = IconButton::new(self.scheme, &more_key, &DOWN, self.more)
            .size(self.size)
            .color(self.color)
            .disabled(self.disabled)
            .expanded(self.open)
            .part(part, [start, round])
            .joint(Joint {
                sides: [start, round],
                pressed: [held, round],
                words: true,
            });
        if let Some(toggle) = self.toggle {
            second = second.on_press(toggle);
        }
        rune::row().gap(CONNECTED).child(first.el(group)).child(
            rune::row()
                .key(home(group, &more_key))
                .child(second.el(group)),
        )
    }
}
