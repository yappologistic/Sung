//! Buttons that belong together.

use std::fmt;

use rune::{El, Orientation};

use super::button::Joint;
use super::{Button, IconButton, Size, TARGET};
use crate::Group;
use crate::material3::shape;

/// Points between two buttons, which Material Web has for every size (`between-space` in
/// `_md-comp-button-group-standard-xsmall.scss` and its four siblings,
/// <https://github.com/material-components/material-web/tree/main/tokens/versions/latest/sass>) and
/// Compose for the small one (`StandardButtonGroupSmallTokens.kt`).
const fn between(size: Size) -> f32 {
    match size {
        Size::ExtraSmall => 18.0,
        Size::Small => 12.0,
        Size::Medium | Size::Large | Size::ExtraLarge => 8.0,
    }
}

/// Points between two buttons of a connected group, and between the parts of a split button. Material
/// has 2 for every size (`BetweenSpace` in `ConnectedButtonGroupSmallTokens.kt` and in
/// `SplitButtonSmallTokens.kt`, and `between-space` in
/// `_md-comp-button-group-connected-xsmall.scss` and its four siblings, in the same folder).
///
/// Glass has a thin dark line around it, a device pixel wide, where the page is as bright as it is.
/// On a display with one pixel to the point the lines of two buttons fill a gap of 2, and it is one
/// thick line. With 3 there is page between them on every display.
pub(super) const CONNECTED: f32 = 3.0;

/// The corners between two buttons of a connected group, at rest and under a press:
/// `inner-corner-corner-size` and `pressed-inner-corner-corner-size` in the same files.
const fn inner(size: Size) -> [f32; 2] {
    match size {
        Size::ExtraSmall | Size::Small | Size::Medium => [shape::SMALL, shape::EXTRA_SMALL],
        Size::Large => [shape::LARGE, shape::MEDIUM],
        Size::ExtraLarge => [shape::LARGE_INCREASED, shape::LARGE],
    }
}

enum Item<'a> {
    Icon(IconButton<'a>),
    Words(Button<'a>),
}

impl Item<'_> {
    fn is_shown(&self) -> bool {
        match self {
            Self::Icon(button) => button.is_shown(),
            Self::Words(button) => button.is_shown(),
        }
    }

    fn shape(&self) -> [bool; 2] {
        match self {
            Self::Icon(button) => button.shape(),
            Self::Words(button) => button.shape(),
        }
    }

    fn joint(self, joint: Joint) -> Self {
        match self {
            Self::Icon(button) => Self::Icon(button.joint(joint)),
            Self::Words(button) => Self::Words(button.joint(joint)),
        }
    }

    fn choice(self) -> Self {
        match self {
            Self::Icon(button) => Self::Icon(button.choice()),
            Self::Words(button) => Self::Words(button.choice()),
        }
    }
}

/// The shapes of a button of a connected group, with a neighbour or none at its start and its end
/// (`connectedLeadingButtonShapes` and its two siblings in `ButtonGroup.kt`).
///
/// An outer corner is written rounder than round. It is drawn as a half circle, and the glass can
/// still tell the start from the end while all four are round.
fn joint(size: Size, beside: [bool; 2], [on, square]: [bool; 2], words: bool) -> Joint {
    let [rest, tight] = inner(size);
    let outer = if square && !on {
        size.square()
    } else {
        size.height()
    };
    // `connectedButtonCheckedShape`.
    let rest = if on { shape::full(size.height()) } else { rest };
    let sides = |inner: f32| beside.map(|beside| if beside { inner } else { outer });
    Joint {
        sides: sides(rest),
        pressed: sides(tight),
        words,
    }
}

/// Buttons of glass side by side (`StandardButtonGroupSmallTokens.kt`). The one that is pressed
/// grows, and its neighbours make room for it.
///
/// All have one size, and as much room between them as Material gives that size. The movement is
/// that of the glass itself: see [`Piece::on_press`](crate::Piece::on_press). Material makes the
/// pressed button 15 percent wider; glass grows on both axes, by 12 percent and by no more than 8
/// points at a side.
///
/// Tools that belong closer together, and choices of which one is in force, can be
/// [`connected`](Self::connected) to the shape of one button. [`Segments`](super::Segments) is a
/// choice on a single piece of glass, with a marker that glides.
///
/// ```
/// use rune::{Color, El, Icon, row};
/// use rusty_glass::Stage;
/// use rusty_glass::components::{Button, ButtonGroup, IconButton, Size};
/// use rusty_glass::material3::{Role, Seed};
///
/// static SAVE: Icon = Icon { name: "save", view: 24.0, body: "<path d='M6 4h12v16l-6-4-6 4z'/>" };
///
/// struct Article { glass: Stage, saved: bool }
///
/// fn actions(article: &Article) -> El {
///     let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
///     let mut group = article.glass.group("actions");
///     let read = Button::new(&scheme, "read", "Read").color(Role::Primary)
///         .on_press(|_: &mut Article| {});
///     let save = IconButton::new(&scheme, "save", &SAVE, "Save").checked(article.saved)
///         .on_press(|article: &mut Article| article.saved = !article.saved);
///     let actions = ButtonGroup::new("Article")
///         .size(Size::Medium)
///         .button(read)
///         .item(save)
///         .el(&mut group);
///     group.el(row().child(actions))
/// }
/// # let _ = actions(&Article { glass: Stage::new(), saved: true });
/// ```
pub struct ButtonGroup<'a> {
    label: String,
    size: Size,
    connected: bool,
    choice: bool,
    items: Vec<Item<'a>>,
}

impl fmt::Debug for ButtonGroup<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ButtonGroup")
            .field("label", &self.label)
            .field("size", &self.size)
            .field("connected", &self.connected)
            .field("items", &self.items.len())
            .finish_non_exhaustive()
    }
}

impl<'a> ButtonGroup<'a> {
    /// No buttons yet. `label` is the name of the group for screen readers.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            size: Size::default(),
            connected: false,
            choice: false,
            items: Vec::new(),
        }
    }

    /// How large all of them are.
    #[must_use]
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// Material's connected group (`ConnectedButtonGroupSmallTokens.kt` and `ButtonGroup.kt`): the
    /// buttons stand 3 points apart, and together they have the shape of one.
    ///
    /// The group is round at its ends, and its corners between two buttons are small. One that is
    /// [`checked`](Button::checked) is round on all sides and has its colour. A press makes its
    /// corners toward the others tighter and lights it up. It does not grow, and the others stay
    /// where they are, as in Compose: there is no room for more between two pieces of glass.
    ///
    /// Each button is as wide as [`TARGET`](super::TARGET) at least. One that is not
    /// [`shown`](Button::shown) keeps its room, and those beside it are round there. A single
    /// button is an ordinary one.
    ///
    /// ```
    /// use rune::{Color, El, Icon, row};
    /// use rusty_glass::Stage;
    /// use rusty_glass::components::{ButtonGroup, IconButton};
    /// use rusty_glass::material3::Seed;
    ///
    /// static BOLD: Icon = Icon { name: "bold", view: 24.0, body: "<path d='M6 4h8v16H6z'/>" };
    /// static SLANT: Icon = Icon { name: "slant", view: 24.0, body: "<path d='M10 4h4l-4 16H6z'/>" };
    ///
    /// struct Editor { glass: Stage, bold: bool, slanted: bool }
    ///
    /// fn style(editor: &Editor) -> El {
    ///     let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
    ///     let mut group = editor.glass.group("style");
    ///     let bold = IconButton::new(&scheme, "bold", &BOLD, "Bold")
    ///         .checked(editor.bold)
    ///         .on_press(|editor: &mut Editor| editor.bold = !editor.bold);
    ///     let slanted = IconButton::new(&scheme, "slanted", &SLANT, "Italic")
    ///         .checked(editor.slanted)
    ///         .on_press(|editor: &mut Editor| editor.slanted = !editor.slanted);
    ///     let style = ButtonGroup::new("Style")
    ///         .connected()
    ///         .item(bold)
    ///         .item(slanted)
    ///         .el(&mut group);
    ///     group.el(row().child(style))
    /// }
    /// # let _ = style(&Editor { glass: Stage::new(), bold: true, slanted: false });
    /// ```
    #[must_use]
    pub fn connected(mut self) -> Self {
        self.connected = true;
        self
    }

    /// One of the buttons is on at any time, and a press on another one is a choice. The app says
    /// which with [`checked`](Button::checked).
    ///
    /// Screen readers hear of a choice then, Tab stops at the one that is on, and the arrow keys go
    /// from one to the next and choose it, as in [`Segments`](super::Segments).
    ///
    /// ```
    /// use rune::{Color, El, row};
    /// use rusty_glass::Stage;
    /// use rusty_glass::components::{Button, ButtonGroup};
    /// use rusty_glass::material3::Seed;
    ///
    /// struct Player { glass: Stage, speed: f32 }
    ///
    /// fn speeds(player: &Player) -> El {
    ///     let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
    ///     let mut group = player.glass.group("speeds");
    ///     let mut speeds = ButtonGroup::new("Speed").connected().choice();
    ///     for (name, speed) in [("1x", 1.0), ("1.5x", 1.5), ("2x", 2.0)] {
    ///         speeds = speeds.button(
    ///             Button::new(&scheme, name, name)
    ///                 .checked(player.speed == speed)
    ///                 .on_press(move |player: &mut Player| player.speed = speed),
    ///         );
    ///     }
    ///     let speeds = speeds.el(&mut group);
    ///     group.el(row().child(speeds))
    /// }
    /// # let _ = speeds(&Player { glass: Stage::new(), speed: 1.5 });
    /// ```
    #[must_use]
    pub fn choice(mut self) -> Self {
        self.choice = true;
        self
    }

    /// Adds a button with a symbol.
    #[must_use]
    pub fn item(mut self, button: IconButton<'a>) -> Self {
        self.items.push(Item::Icon(button));
        self
    }

    /// Adds a button with words.
    #[must_use]
    pub fn button(mut self, button: Button<'a>) -> Self {
        self.items.push(Item::Words(button));
        self
    }

    /// The buttons, each a piece of glass in `group`.
    #[must_use = "an element is there only where the view lays it out"]
    pub fn el(self, group: &mut Group) -> El {
        let (size, connected) = (self.size, self.connected && self.items.len() > 1);
        let mut row = rune::row().items_center().label(self.label).shrink();
        row = if self.choice {
            row.role("radiogroup")
                .orientation(Orientation::Horizontal)
                .focus_group()
        } else {
            row.role("group")
        };
        let shown: Vec<bool> = self.items.iter().map(Item::is_shown).collect();
        let words = self.items.iter().any(|i| matches!(i, Item::Words(_)));
        // The room of a target around a narrow button is a part of what stands between two.
        let mut before = None;
        for (at, mut item) in self.items.into_iter().enumerate() {
            if self.choice {
                item = item.choice();
            }
            if connected {
                let there = |at: Option<usize>| at.and_then(|at| shown.get(at)) == Some(&true);
                let beside = [there(at.checked_sub(1)), there(Some(at + 1))];
                let shape = item.shape();
                item = item.joint(joint(size, beside, shape, words));
            }
            let (room, button) = match item {
                Item::Icon(button) => {
                    let button = button.size(size);
                    let room = (TARGET - button.across()).max(0.0) * 0.5;
                    (room, button.el(group))
                }
                Item::Words(button) => (0.0, button.size(size).el(group)),
            };
            let between = if connected { CONNECTED } else { between(size) };
            let gap = before.map_or(0.0, |before: f32| (between - before - room).max(0.0));
            before = Some(room);
            row = row.child(rune::row().shrink().pl(gap).child(button));
        }
        row
    }
}
