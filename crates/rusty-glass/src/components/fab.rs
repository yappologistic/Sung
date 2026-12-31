//! The floating button, and the menu that comes out of it.

use std::f32::consts::FRAC_PI_4;
use std::fmt;

use rune::{Color, El, HasPopup, Icon, IntoPressHandler, Live, TextStyle, Tx, TxHandler};

use super::ground::coloured;
use super::menu::{Choose, chooser, home};
use super::symbol;
use crate::Group;
use crate::material3::{MotionScheme, Role, Scheme, shape, type_scale};

/// A cross, for what closes. Drawn for this crate.
pub(super) static CLOSE: Icon = Icon {
    name: "rusty-glass-close",
    view: 24.0,
    body: r#"<path d="M6.300 6.300a1.200 1.200 0 0 1 1.700 0l4 4 4-4a1.200 1.200 0 1 1 1.700 1.700l-4 4 4 4a1.200 1.200 0 1 1-1.700 1.700l-4-4-4 4a1.200 1.200 0 1 1-1.700-1.700l4-4-4-4a1.200 1.200 0 0 1 0-1.700z"/>"#,
};

/// Material's three sizes of a floating button.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FabSize {
    /// 56, with corners of 16.
    #[default]
    Baseline,
    /// 80, with corners of 20.
    Medium,
    /// 96, with corners of 28.
    Large,
}

struct Numbers {
    side: f32,
    corner: f32,
    icon: f32,
    /// At the ends of one with words, and between its icon and them.
    ends: f32,
    gap: f32,
    words: TextStyle,
}

impl FabSize {
    /// `FabBaselineTokens.kt`, `FabMediumTokens.kt`, `FabLargeTokens.kt`, and for the one with
    /// words `ExtendedFabSmallTokens.kt`, `ExtendedFabMediumTokens.kt` and
    /// `ExtendedFabLargeTokens.kt`.
    const fn numbers(self) -> Numbers {
        match self {
            Self::Baseline => Numbers {
                side: 56.0,
                corner: shape::LARGE,
                icon: 24.0,
                ends: 16.0,
                gap: 8.0,
                words: type_scale::LABEL_LARGE,
            },
            Self::Medium => Numbers {
                side: 80.0,
                corner: shape::LARGE_INCREASED,
                icon: 28.0,
                ends: 26.0,
                gap: 12.0,
                words: type_scale::TITLE_LARGE,
            },
            Self::Large => Numbers {
                side: 96.0,
                corner: shape::EXTRA_LARGE,
                icon: 36.0,
                ends: 28.0,
                gap: 16.0,
                words: type_scale::HEADLINE_SMALL,
            },
        }
    }

    /// Its height in points, which is its width too when it has no words.
    pub const fn side(self) -> f32 {
        self.numbers().side
    }
}

/// The floating button for the one thing to do on a page (`FabBaselineTokens.kt` and its
/// siblings), as a piece of glass.
///
/// Material's shadow under it is the glass's own, and so is the answer to a press.
///
/// ```
/// use rune::{Color, El, Icon, row};
/// use rusty_glass::Stage;
/// use rusty_glass::components::Fab;
/// use rusty_glass::material3::Seed;
///
/// static EDIT: Icon = Icon { name: "edit", view: 24.0, body: "<path d='M4 16v4h4L20 8l-4-4z'/>" };
///
/// struct Mail { glass: Stage }
///
/// fn compose(mail: &Mail) -> El {
///     let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
///     let mut group = mail.glass.group("compose");
///     let fab = Fab::new(&scheme, "compose", &EDIT, "Compose")
///         .extended()
///         .on_press(|_: &mut Mail| {})
///         .el(&mut group);
///     group.el(row().child(fab))
/// }
/// # let _ = compose(&Mail { glass: Stage::new() });
/// ```
pub struct Fab<'a> {
    scheme: &'a Scheme,
    key: String,
    icon: &'static Icon,
    label: String,
    size: FabSize,
    color: Role,
    extended: bool,
    behind: Option<String>,
    shown: bool,
    press: Option<TxHandler>,
}

impl fmt::Debug for Fab<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Fab")
            .field("key", &self.key)
            .field("size", &self.size)
            .field("shown", &self.shown)
            .finish_non_exhaustive()
    }
}

impl<'a> Fab<'a> {
    /// A floating button. `label` is its name, and its tooltip.
    pub fn new(
        scheme: &'a Scheme,
        key: &str,
        icon: &'static Icon,
        label: impl Into<String>,
    ) -> Self {
        Self {
            scheme,
            key: key.to_owned(),
            icon,
            label: label.into(),
            size: FabSize::default(),
            color: Role::PrimaryContainer,
            extended: false,
            behind: None,
            shown: true,
            press: None,
        }
    }

    /// How large it is.
    #[must_use]
    pub fn size(mut self, size: FabSize) -> Self {
        self.size = size;
        self
    }

    /// Its colour. [`Role::PrimaryContainer`] without this, as Material has it.
    #[must_use]
    pub fn color(mut self, role: Role) -> Self {
        self.color = role;
        self
    }

    /// Shows its name beside the icon.
    #[must_use]
    pub fn extended(mut self) -> Self {
        self.extended = true;
        self
    }

    /// It comes out from behind the piece `parent` of the same group: see
    /// [`Piece::behind`](crate::Piece::behind).
    #[must_use]
    pub fn behind(mut self, parent: &str) -> Self {
        self.behind = Some(parent.to_owned());
        self
    }

    /// Whether it is there. When it changes the button comes or goes on its own. Its room stays: see
    /// [`Piece::shown`](crate::Piece::shown).
    #[must_use]
    pub fn shown(mut self, shown: bool) -> Self {
        self.shown = shown;
        self
    }

    /// What a press does. Any handler that [`El::on_press`](rune::El::on_press) takes.
    #[must_use]
    pub fn on_press<M>(mut self, handler: impl IntoPressHandler<M>) -> Self {
        self.press = Some(handler.into_tx_handler());
        self
    }

    /// The button as a piece of glass in `group`.
    #[must_use = "an element is there only where the view lays it out"]
    pub fn el(self, group: &mut Group) -> El {
        let numbers = self.size.numbers();
        let mut piece = group
            .piece(&self.key, coloured(self.scheme, self.color))
            .radius(numbers.corner)
            .label(&*self.label)
            .shown(self.shown);
        if let Some(parent) = &self.behind {
            piece = piece.behind(parent);
        }
        if let Some(press) = self.press {
            piece = piece.on_press(press);
        }
        let icon = symbol(self.icon, numbers.icon, &piece.ink());
        if !self.extended {
            return piece
                .size(numbers.side, numbers.side)
                .child(icon)
                .el()
                .help(self.label);
        }
        let ink = piece.ink();
        let content = rune::row()
            .shrink()
            .items_center()
            .gap(numbers.gap)
            .px(numbers.ends)
            .child(icon)
            .child(
                rune::text(self.label)
                    .font(numbers.words)
                    .truncate()
                    .shrink()
                    .live_text_color(&ink),
            );
        piece.child(content).el().h(numbers.side).shrink()
    }
}

/// The symbol of the button, and the cross it turns into while its menu is open: both turn by an
/// eighth of a circle as one gives way to the other, so a plus is seen to become the cross.
fn crossing(icon: &'static Icon, size: f32, open: bool, ink: &Live<Color>) -> El {
    let motion = MotionScheme::EXPRESSIVE;
    let one = |icon, side: f32, turn: f32, shown: bool| {
        let inset = (size - side) * 0.5;
        rune::icon(icon, side)
            .absolute(inset, inset)
            .live_text_color(ink)
            .rotate(if shown { 0.0 } else { turn })
            .rotate_motion(motion.fast_spatial)
            .opacity(if shown { 1.0 } else { 0.0 })
            .opacity_motion(motion.default_effects)
    };
    rune::el()
        .size(size, size)
        .child(one(icon, size, FRAC_PI_4, !open))
        .child(one(&CLOSE, CLOSE_ICON, -FRAC_PI_4, open))
}

/// A floating button that opens into a few actions (`FabMenuBaselineTokens.kt`): they come out of
/// it one after the other, as drops that spread, and go back the same way.
///
/// Keep it in the view while it is closed, or the actions cannot go back. The element is as large
/// as with all of them out, with the button at its lower end corner.
///
/// Material puts 4 points between the actions. Pieces of glass that near would run into one, so it
/// is 8 here, as between a toolbar and its button.
///
/// They come on Material's default spatial spring, 40 ms apart. Material uncovers its actions on
/// the slow effects spring and widens each on the fast spatial one (`FloatingActionButtonMenu.kt`),
/// and both are there after a quarter of a second or so.
///
/// ```
/// use rune::{Color, El, Icon, row};
/// use rusty_glass::Stage;
/// use rusty_glass::components::FabMenu;
/// use rusty_glass::material3::Seed;
///
/// static ADD: Icon = Icon { name: "add", view: 24.0, body: "<path d='M11 4h2v16h-2z'/>" };
///
/// struct Notes { glass: Stage, open: bool }
///
/// fn create(notes: &Notes) -> El {
///     let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
///     let mut group = notes.glass.group("create");
///     let menu = FabMenu::new(&scheme, "create", &ADD, "Create", notes.open)
///         .item(&ADD, "Text")
///         .item(&ADD, "Drawing")
///         .on_toggle(|notes: &mut Notes| notes.open = !notes.open)
///         .on_choose(|notes: &mut Notes, _index, _| notes.open = false)
///         .el(&mut group);
///     group.el(row().child(menu))
/// }
/// # let _ = create(&Notes { glass: Stage::new(), open: true });
/// ```
pub struct FabMenu<'a> {
    scheme: &'a Scheme,
    key: String,
    icon: &'static Icon,
    label: String,
    open: bool,
    items: Vec<(&'static Icon, String)>,
    toggle: Option<TxHandler>,
    choose: Option<Choose>,
}

impl fmt::Debug for FabMenu<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FabMenu")
            .field("key", &self.key)
            .field("open", &self.open)
            .field("items", &self.items.len())
            .finish_non_exhaustive()
    }
}

/// `FabMenuBaselineTokens.kt`.
const ITEM: f32 = 56.0;
const ITEM_ENDS: f32 = 24.0;
const ITEM_ICON: f32 = 24.0;
const CLOSE_ICON: f32 = 20.0;

impl<'a> FabMenu<'a> {
    /// A floating button named `label` that holds a menu, which is `open` or not.
    pub fn new(
        scheme: &'a Scheme,
        key: &str,
        icon: &'static Icon,
        label: impl Into<String>,
        open: bool,
    ) -> Self {
        Self {
            scheme,
            key: key.to_owned(),
            icon,
            label: label.into(),
            open,
            items: Vec::new(),
            toggle: None,
            choose: None,
        }
    }

    /// Adds an action. The first one stands farthest from the button. Material advises two to six.
    #[must_use]
    pub fn item(mut self, icon: &'static Icon, label: impl Into<String>) -> Self {
        self.items.push((icon, label.into()));
        self
    }

    /// The button was pressed, or Escape while the menu is open.
    #[must_use]
    pub fn on_toggle<M>(mut self, handler: impl IntoPressHandler<M>) -> Self {
        self.toggle = Some(handler.into_tx_handler());
        self
    }

    /// An action was pressed: which one, counted from 0.
    #[must_use]
    pub fn on_choose<S: 'static>(
        mut self,
        choose: impl Fn(&mut S, usize, &mut Tx) + 'static,
    ) -> Self {
        self.choose = Some(chooser(choose));
        self
    }

    /// The button and its actions, as pieces of glass in `group`.
    #[must_use = "an element is there only where the view lays it out"]
    pub fn el(self, group: &mut Group) -> El {
        let count = self.items.len();
        let glass = coloured(self.scheme, Role::PrimaryContainer);
        // The key of the button is its own in the group alone. These are so in the window.
        let home = home(group, &self.key);
        let lines = group.scoped(&format!("{}/lines", self.key));
        let mut actions = rune::col()
            .key(&*lines)
            .items_end()
            .gap(super::GAP)
            .focus_group();
        // Closed, there is no menu to tell of, only the room it takes.
        actions = if self.open {
            actions.role("menu").label(&*self.label)
        } else {
            actions.a11y_hidden()
        };
        for (index, (icon, label)) in self.items.into_iter().enumerate() {
            let mut item = group
                .piece(&format!("{}/{index}", self.key), glass)
                .pill()
                .behind(&self.key)
                .unrolls()
                .quick()
                // The one next to the button comes first.
                .stagger(count - 1 - index, count)
                .shown(self.open)
                .label(&*label);
            if let Some(choose) = &self.choose {
                item = item.on_press(choose(index));
            }
            let ink = item.ink();
            let content = rune::row()
                .items_center()
                .gap(8.0)
                .px(ITEM_ENDS)
                .child(rune::icon(icon, ITEM_ICON).live_text_color(&ink))
                .child(
                    rune::text(label)
                        .font(type_scale::TITLE_MEDIUM)
                        .nowrap()
                        .live_text_color(&ink),
                );
            actions = actions.child(item.child(content).el().h(ITEM).role("menuitem"));
        }
        let mut whole = rune::col().items_end().gap(super::GAP).child(actions);
        if self.open {
            // The actions stay in the view when the menu closes. This comes and goes with it, and
            // takes the keyboard to the first action and back, but never from anywhere else.
            let (from, to) = (home.clone(), home.clone());
            whole = whole.child(
                rune::el()
                    .key(format!("{}/open", self.key))
                    .absolute(0.0, 0.0)
                    .a11y_hidden()
                    .on_mount_any(move |tx| {
                        if tx.focus_visible() && tx.focus_within(&from) {
                            tx.focus_next_in(&*lines, true);
                        }
                    })
                    .on_unmount_any(move |tx| {
                        if tx.focused_path().is_none() {
                            let ring = tx.focus_visible();
                            tx.return_focus(&*to, ring);
                        }
                    }),
            );
        }
        // Open, it is a round button that closes, in the strong colour.
        let numbers = FabSize::Baseline.numbers();
        let (role, corner) = if self.open {
            (Role::Primary, shape::full(numbers.side))
        } else {
            (Role::PrimaryContainer, numbers.corner)
        };
        let mut button = group
            .piece(&self.key, coloured(self.scheme, role))
            .size(numbers.side, numbers.side)
            .radius(corner)
            .label(&*self.label);
        if let Some(toggle) = &self.toggle {
            button = button.on_press(toggle.clone());
        }
        let sign = crossing(self.icon, numbers.icon, self.open, &button.ink());
        let button = button
            .child(sign)
            .el()
            .expanded(self.open)
            .has_popup(HasPopup::Menu)
            .help(self.label);
        whole = whole.child(rune::row().shrink().key(home).child(button));
        if let (true, Some(toggle)) = (self.open, self.toggle) {
            whole = whole.on_escape_handler(toggle);
        }
        whole
    }
}
