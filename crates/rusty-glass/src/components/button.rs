//! Buttons, of glass or on it.

use std::f32::consts::PI;
use std::fmt;

use rune::{Color, El, HasPopup, Icon, IntoPressHandler, TextStyle, TxHandler};

use super::ground::coloured;
use super::symbol::changing;
use super::{Badge, Ground, RING, reach};
use crate::Group;
use crate::group::Piece;
use crate::material::Glass;
use crate::material3::{MotionScheme, Role, Scheme, shape, state, type_scale};

/// Material's five sizes of a button, by the height of what is seen of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Size {
    /// 32, in a target of 48.
    ExtraSmall,
    /// 40, in a target of 48.
    #[default]
    Small,
    /// 56.
    Medium,
    /// 96.
    Large,
    /// 136.
    ExtraLarge,
}

/// What a [`Size`] stands for, from `ButtonSmallTokens.kt`, `IconButtonSmallTokens.kt` and their
/// four siblings each.
struct Numbers {
    height: f32,
    /// Beside the icon of an icon button that is narrow, usual and wide.
    beside: [f32; 3],
    /// The icon of an icon button, and that of a button with words.
    icon: [f32; 2],
    /// At the ends of a button with words, and between its icon and the words.
    ends: f32,
    gap: f32,
    words: TextStyle,
    /// The corners of one that is chosen or square.
    square: f32,
    /// The corners of one that lies on glass, under a press.
    pressed: f32,
}

impl Size {
    const fn numbers(self) -> Numbers {
        match self {
            Self::ExtraSmall => Numbers {
                height: 32.0,
                beside: [4.0, 6.0, 10.0],
                icon: [20.0, 20.0],
                ends: 12.0,
                gap: 4.0,
                words: type_scale::LABEL_LARGE,
                square: shape::MEDIUM,
                pressed: shape::SMALL,
            },
            Self::Small => Numbers {
                height: 40.0,
                beside: [4.0, 8.0, 14.0],
                icon: [24.0, 20.0],
                ends: 16.0,
                gap: 8.0,
                words: type_scale::LABEL_LARGE,
                square: shape::MEDIUM,
                pressed: shape::SMALL,
            },
            Self::Medium => Numbers {
                height: 56.0,
                beside: [12.0, 16.0, 24.0],
                icon: [24.0, 24.0],
                ends: 24.0,
                gap: 8.0,
                words: type_scale::TITLE_MEDIUM,
                square: shape::LARGE,
                pressed: shape::MEDIUM,
            },
            Self::Large => Numbers {
                height: 96.0,
                beside: [16.0, 32.0, 48.0],
                icon: [32.0, 32.0],
                ends: 48.0,
                gap: 12.0,
                words: type_scale::HEADLINE_SMALL,
                square: shape::EXTRA_LARGE,
                pressed: shape::LARGE,
            },
            Self::ExtraLarge => Numbers {
                height: 136.0,
                beside: [32.0, 48.0, 72.0],
                icon: [40.0, 40.0],
                ends: 64.0,
                gap: 16.0,
                words: type_scale::HEADLINE_LARGE,
                square: shape::EXTRA_LARGE,
                pressed: shape::LARGE,
            },
        }
    }

    /// The corners of a square button.
    pub(super) const fn square(self) -> f32 {
        self.numbers().square
    }

    /// The height of the button in points.
    pub const fn height(self) -> f32 {
        self.numbers().height
    }
}

/// How wide an icon button is for its height.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Width {
    /// Higher than wide, for the quiet neighbours of the main one.
    Narrow,
    /// As wide as high.
    #[default]
    Uniform,
    /// Wider than high, for the main one of a row.
    Wide,
}

/// What a button is as one of a connected [`ButtonGroup`](super::ButtonGroup).
#[derive(Clone, Copy)]
pub(super) struct Joint {
    /// Its corners at the start and at the end, and what a press makes of them.
    pub(super) sides: [f32; 2],
    pub(super) pressed: [f32; 2],
    /// Whether there are words in the group: all of it is of one glass.
    pub(super) words: bool,
}

/// What an icon button and one with words have in common.
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent wishes of the view, each with a method of its own"
)]
struct Common<'a> {
    scheme: &'a Scheme,
    key: String,
    label: String,
    size: Size,
    square: bool,
    /// Corners of its own at the start and at the end, for one that is a part of something.
    sides: Option<[f32; 2]>,
    joint: Option<Joint>,
    /// It is one of several of which one is on.
    choice: bool,
    color: Role,
    glass: Option<Glass>,
    adapts: Option<Glass>,
    checked: Option<bool>,
    expanded: Option<bool>,
    disabled: bool,
    behind: Option<String>,
    shown: bool,
    words: Option<Color>,
    press: Option<TxHandler>,
}

impl<'a> Common<'a> {
    fn new(scheme: &'a Scheme, key: &str, label: String) -> Self {
        Self {
            scheme,
            key: key.to_owned(),
            label,
            size: Size::default(),
            square: false,
            sides: None,
            joint: None,
            choice: false,
            color: Role::Surface,
            glass: None,
            adapts: None,
            checked: None,
            expanded: None,
            disabled: false,
            behind: None,
            shown: true,
            words: None,
            press: None,
        }
    }

    /// The role it has now. A switch that is off is quiet, and one that is on has a colour. One
    /// that cannot be used has none, or it would still look like the thing to press.
    ///
    /// On glass and on a bar what is on is `Secondary`, the `SelectedContainerColor` of
    /// `FilledTonalIconButtonTokens.kt`. Primary stays with the one main action (see `DESIGN.md`).
    fn role(&self) -> Role {
        if self.disabled {
            return Role::Surface;
        }
        match (self.checked, self.color) {
            (Some(false), _) => Role::Surface,
            (Some(true), Role::Surface) => Role::Secondary,
            (_, color) => color,
        }
    }

    /// Corners at rest. Material turns the shape round to show a choice: a round button gets
    /// corners, and a square one loses them.
    fn corners(&self) -> f32 {
        let numbers = self.size.numbers();
        if self.square == (self.checked == Some(true)) {
            shape::full(numbers.height)
        } else {
            numbers.square
        }
    }

    /// The piece of glass, without what stands on it.
    fn piece<'g>(&self, group: &'g mut Group, words: bool) -> Piece<'g> {
        let role = self.role();
        let words = self.joint.map_or(words, |joint| joint.words);
        let glass = self.glass.unwrap_or_else(|| {
            // Thin glass has more of the colours behind it than of its own. A colour says the same
            // under a symbol as under words, so there is as much of it.
            match (role, words) {
                (Role::Surface, true) => self.scheme.glass(),
                (Role::Surface, false) => self.scheme.glass_icon(),
                _ => coloured(self.scheme, role),
            }
        });
        let sides = self.joint.map(|joint| joint.sides).or(self.sides);
        let mut piece = group
            .piece(&self.key, glass)
            .sides(sides.unwrap_or([self.corners(); 2]))
            .label(&*self.label)
            .shown(self.shown)
            .disabled(self.disabled);
        if let Some(joint) = self.joint {
            piece = piece.pressed_sides(joint.pressed);
        }
        if let Some(other) = self.adapts {
            piece = piece.adapts(other);
        }
        if let Some(parent) = &self.behind {
            piece = piece.behind(parent);
        }
        if let Some(press) = &self.press {
            piece = piece.on_press(press.clone());
        }
        piece
    }

    /// What it says of itself beside its name.
    fn describe(&self, mut el: El) -> El {
        if let Some(checked) = self.checked {
            el = el.checked(checked);
        }
        if self.choice {
            el = el.role("radio").focus_selected(self.checked == Some(true));
        }
        if let Some(open) = self.expanded {
            el = el.expanded(open).has_popup(HasPopup::Menu);
        }
        el
    }

    /// The solid button that lies on a piece. `content` gets the ink.
    fn on(self, ground: &Ground<'_>, width: f32, content: impl FnOnce(Ink<'_>) -> El) -> El {
        let numbers = self.size.numbers();
        let (height, role) = (numbers.height, self.role());
        let own = (role != Role::Surface).then(|| ground.chosen(role));
        let line = own.map_or_else(|| ground.line(), |(_, ink)| ink);
        // A fill of its own changes, and on bare glass a film lies over it.
        let [hover, pressed] = match own {
            Some(own) => Ground::answers(own),
            None => [ground.hovered(), ground.pressed()],
        };
        // `DisabledContainerOpacity`: what had a fill keeps a grey one.
        let filled = self.color != Role::Surface || self.checked == Some(true);
        let rest = match own {
            Some((fill, _)) => fill,
            None if self.disabled && filled => ground.film(state::DISABLED_CONTAINER),
            None => Color::TRANSPARENT,
        };
        let radius = self.corners();
        let mut face = rune::row()
            .h(height)
            .center()
            .radius(radius)
            .motion(MotionScheme::EXPRESSIVE.fast_spatial)
            .fill(rest);
        face = if width > 0.0 {
            face.w(width)
        } else {
            face.shrink()
        };
        // The ring lies over the border, where it changes little. It is as much wider.
        let border = if ground.env().show_borders { 1.0 } else { 0.0 };
        if border > 0.0 {
            face = ground.edged(face, border, ground.quiet());
        }
        face = face.focus_ring(RING[0] + border, RING[1] - border, line);
        if !self.disabled {
            face = face
                .group_fill(hover)
                // The shape a press takes: the same size with tighter corners. It lies under what
                // stands on the button and over its fill.
                .child(
                    rune::el()
                        .absolute(0.0, 0.0)
                        .w_full()
                        .h_full()
                        .radius(numbers.pressed)
                        .a11y_hidden()
                        .fill(Color::TRANSPARENT)
                        .group_press()
                        .press_fill(pressed),
                );
        }
        let content = content(match (own, self.words) {
            (Some((_, ink)), _) => Ink::Filled(ink),
            (None, Some(words)) => Ink::Bare(ground, words),
            (None, None) => Ink::Glass(ground),
        });
        let content = if self.disabled {
            content.opacity(state::DISABLED)
        } else {
            content
        };
        let mut button = rune::row()
            .key(&*self.key)
            .min_h(super::TARGET)
            .min_w(super::TARGET)
            .center()
            .role("button")
            .label(&*self.label)
            .disabled(self.disabled)
            .focusable(true)
            .press_on_return()
            .no_focus_ring()
            .hover_group()
            .press_group()
            .child(ground.paced(face.child(content)));
        if width <= 0.0 {
            // On a bar it keeps as far from its neighbours and from the end as an icon button does,
            // whose target is wider than what is seen of it.
            let room = if ground.glazed() {
                ((super::TARGET - height) * 0.5).max(0.0)
            } else {
                0.0
            };
            button = button.px(room).shrink();
        }
        button = self.describe(button);
        match self.press {
            Some(press) => button.on_press(press),
            None => button,
        }
    }
}

/// The ink on a button that lies on glass: that of the glass, which can change, or of its fill.
#[derive(Clone, Copy)]
enum Ink<'a> {
    Glass(&'a Ground<'a>),
    /// Another colour on the bare glass.
    Bare(&'a Ground<'a>, Color),
    Filled(Color),
}

impl Ink<'_> {
    fn paint(self, el: El) -> El {
        match self {
            Self::Glass(ground) => el.live_text_color(ground.ink()),
            Self::Bare(ground, ink) => ground.written(el, ink),
            Self::Filled(ink) => el.color(ink),
        }
    }
}

/// The methods that both buttons have.
macro_rules! common {
    ($name:ident) => {
        impl $name<'_> {
            /// The key of its piece.
            pub(super) fn key(&self) -> &str {
                &self.common.key
            }

            /// Its name for screen readers.
            pub(super) fn name(&self) -> &str {
                &self.common.label
            }

            /// Whether it is there.
            pub(super) fn is_shown(&self) -> bool {
                self.common.shown
            }

            /// Whether it is on, and whether it has corners in place of round ends.
            pub(super) fn shape(&self) -> [bool; 2] {
                [self.common.checked == Some(true), self.common.square]
            }

            /// Makes it one of a connected group.
            pub(super) fn joint(mut self, joint: Joint) -> Self {
                self.common.joint = Some(joint);
                self
            }

            /// Makes it one of several of which one is on.
            pub(super) fn choice(mut self) -> Self {
                self.common.choice = true;
                self
            }

            /// How large it is.
            #[must_use]
            pub fn size(mut self, size: Size) -> Self {
                self.common.size = size;
                self
            }

            /// Corners in place of round ends.
            #[must_use]
            pub fn square(mut self) -> Self {
                self.common.square = true;
                self
            }

            /// Its colour, or the one it has while it is [`checked`](Self::checked).
            #[must_use]
            pub fn color(mut self, role: Role) -> Self {
                self.common.color = role;
                self
            }

            /// Glass of the app's own instead of one from the scheme, such as
            /// [`Glass::clear`] over a picture.
            #[must_use]
            pub fn glass(mut self, glass: Glass) -> Self {
                self.common.glass = Some(glass);
                self
            }

            /// It turns light and dark with what is behind it, and wears `other` where that
            /// suits the page better than its own glass: see [`Piece::adapts`]. For a button of
            /// glass by itself over a page that scrolls. Its icon and words turn along with it,
            /// at every moment of the change.
            ///
            /// One that lies on a bar has the colours of the bar, which does not turn: the solid
            /// colours of what is on it, under the pointer too, are made with the view and could
            /// not be seen for some frames.
            ///
            /// ```
            /// # use rune::{Color, El, Icon, row};
            /// # use rusty_glass::Stage;
            /// use rusty_glass::components::IconButton;
            /// use rusty_glass::material3::{Role, Seed};
            ///
            /// # static UP: Icon = Icon { name: "up", view: 24.0, body: "<path d='M4 16l8-8 8 8z'/>" };
            /// # struct App { glass: Stage }
            /// fn to_the_top(app: &App, dark: bool) -> El {
            ///     let seed = Seed::new(Color::srgb(0x0067_50a4));
            ///     let (scheme, other) = (seed.scheme(dark), seed.scheme(!dark));
            ///     let mut group = app.glass.group("top");
            ///     let button = IconButton::new(&scheme, "top", &UP, "To the top")
            ///         .adapts(other.fill(Role::Surface).glass_icon())
            ///         .on_press(|_: &mut App| {})
            ///         .el(&mut group);
            ///     group.el(row().child(button))
            /// }
            /// # let _ = to_the_top(&App { glass: Stage::new() }, false);
            /// ```
            #[must_use]
            pub fn adapts(mut self, other: Glass) -> Self {
                self.common.adapts = Some(other);
                self
            }

            /// Makes it a switch and says whether it is on. One that is on has corners where the
            /// others are round, and the colour of [`Role::Secondary`], on a bar and on its own.
            /// [`color`](Self::color) gives it another.
            #[must_use]
            pub fn checked(mut self, checked: bool) -> Self {
                self.common.checked = Some(checked);
                self
            }

            /// It opens a menu, and says whether that is open.
            #[must_use]
            pub fn expanded(mut self, open: bool) -> Self {
                self.common.expanded = Some(open);
                self
            }

            /// Greys it out and stops it from answering.
            #[must_use]
            pub fn disabled(mut self, disabled: bool) -> Self {
                self.common.disabled = disabled;
                self
            }

            /// It comes out from behind the piece `parent` of the same group: see
            /// [`Piece::behind`].
            #[must_use]
            pub fn behind(mut self, parent: &str) -> Self {
                self.common.behind = Some(parent.to_owned());
                self
            }

            /// Whether it is there: see [`Piece::shown`]. For one of glass.
            #[must_use]
            pub fn shown(mut self, shown: bool) -> Self {
                self.common.shown = shown;
                self
            }

            /// What a press does. Any handler that [`El::on_press`](rune::El::on_press) takes.
            #[must_use]
            pub fn on_press<M>(mut self, handler: impl IntoPressHandler<M>) -> Self {
                self.common.press = Some(handler.into_tx_handler());
                self
            }
        }

        impl fmt::Debug for $name<'_> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_struct(stringify!($name))
                    .field("key", &self.common.key)
                    .field("size", &self.common.size)
                    .field("checked", &self.common.checked)
                    .finish_non_exhaustive()
            }
        }
    };
}

/// A button with one symbol (`IconButtonSmallTokens.kt` and the other four).
///
/// ```
/// use rune::{Color, El, Icon, row};
/// use rusty_glass::Stage;
/// use rusty_glass::components::{IconButton, Size, Width};
/// use rusty_glass::material3::{Role, Seed};
///
/// static PLAY: Icon = Icon { name: "play", view: 24.0, body: "<path d='M8 5v14l11-7z'/>" };
/// static NEXT: Icon = Icon { name: "next", view: 24.0, body: "<path d='M6 6l9 6-9 6z'/>" };
///
/// struct Player { glass: Stage, playing: bool }
///
/// /// The next button comes out of the play button while something plays.
/// fn transport(player: &Player) -> El {
///     let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(true);
///     let mut group = player.glass.group("transport");
///     let play = IconButton::new(&scheme, "play", &PLAY, "Play")
///         .size(Size::Large)
///         .width(Width::Wide)
///         .color(Role::Primary)
///         .square()
///         .on_press(|player: &mut Player| player.playing = !player.playing)
///         .el(&mut group);
///     let next = IconButton::new(&scheme, "next", &NEXT, "Next")
///         .size(Size::Large)
///         .width(Width::Narrow)
///         .behind("play")
///         .shown(player.playing)
///         .on_press(|_: &mut Player| {})
///         .el(&mut group);
///     group.el(row().gap(8.0).child(play).child(next))
/// }
/// # let _ = transport(&Player { glass: Stage::new(), playing: true });
/// ```
pub struct IconButton<'a> {
    common: Common<'a>,
    icon: &'static Icon,
    icon_checked: Option<&'static Icon>,
    badge: Option<Badge>,
    width: Width,
    /// How wide it is and how large its icon, for one that is a part of something.
    part: Option<[f32; 2]>,
    /// Its icon stands on its head.
    turned: bool,
}

common!(IconButton);

impl<'a> IconButton<'a> {
    /// A button that does something each time. `label` is its name, and its tooltip. `key` tells it
    /// from the others in its group.
    pub fn new(
        scheme: &'a Scheme,
        key: &str,
        icon: &'static Icon,
        label: impl Into<String>,
    ) -> Self {
        Self {
            common: Common::new(scheme, key, label.into()),
            icon,
            icon_checked: None,
            badge: None,
            width: Width::default(),
            part: None,
            turned: false,
        }
    }

    /// How wide it is for its height.
    #[must_use]
    pub fn width(mut self, width: Width) -> Self {
        self.width = width;
        self
    }

    /// The icon while it is [`checked`](Self::checked). Material shows the filled one there.
    #[must_use]
    pub fn icon_checked(mut self, icon: &'static Icon) -> Self {
        self.icon_checked = Some(icon);
        self
    }

    /// Says on its icon that something waits. Its tooltip stays its name.
    #[must_use]
    pub fn badge(mut self, badge: Badge) -> Self {
        self.badge = Some(badge);
        self
    }

    /// The second part of a [`SplitButton`](super::SplitButton): `[width, icon]`, corners at the
    /// start and the end, and an icon that turns round while its menu is open.
    pub(super) fn part(mut self, part: [f32; 2], sides: [f32; 2]) -> Self {
        self.turned = self.common.expanded == Some(true);
        self.part = Some(part);
        self.common.sides = Some(sides);
        self
    }

    /// The icon it has now, coloured by `paint`.
    fn icon(&self) -> impl FnOnce(&dyn Fn(El) -> El) -> El + use<> {
        let [size, _] = self.common.size.numbers().icon;
        let chosen = self
            .icon_checked
            .filter(|_| self.common.checked == Some(true));
        let icon = chosen.unwrap_or(self.icon);
        let (part, turned) = (self.part, self.turned);
        move |paint| match part {
            Some([_, size]) => paint(rune::icon(icon, size))
                .rotate(if turned { PI } else { 0.0 })
                .rotate_motion(MotionScheme::EXPRESSIVE.fast_spatial)
                .frame_motion(MotionScheme::EXPRESSIVE.fast_spatial),
            None => changing(icon, size, paint),
        }
    }

    /// Has its name say what the badge says too, and returns the name for the tooltip.
    fn spoken(&mut self) -> String {
        let spoken = Badge::named(self.badge.as_ref(), &self.common.label);
        std::mem::replace(&mut self.common.label, spoken)
    }

    /// `icon`, which has its ink, where it looks centred.
    fn centred(sides: Option<[f32; 2]>, icon: El) -> El {
        let Some(sides) = sides else {
            return icon;
        };
        let off = 2.0 * optical(sides);
        rune::row().pl(off.max(0.0)).pr((-off).max(0.0)).child(icon)
    }

    /// How wide it is, without the room of its target.
    pub(super) fn across(&self) -> f32 {
        if let Some([width, _]) = self.part {
            return width;
        }
        let Numbers { beside, icon, .. } = self.common.size.numbers();
        let ([narrow, uniform, wide], [icon, _]) = (beside, icon);
        let beside = match self.width {
            Width::Narrow => narrow,
            Width::Uniform => uniform,
            Width::Wide => wide,
        };
        let width = icon + 2.0 * beside;
        // In a connected group there is no room beside it, so it is as wide as its target.
        match self.common.joint {
            Some(_) => width.max(super::TARGET),
            None => width,
        }
    }

    /// The button as a piece of glass in `group`.
    #[must_use = "an element is there only where the view lays it out"]
    pub fn el(mut self, group: &mut Group) -> El {
        let (width, height) = (self.across(), self.common.size.height());
        let calm = group.stage().env().reduced_motion;
        let help = self.spoken();
        let piece = self.common.piece(group, false).size(width, height);
        let ink = piece.ink();
        let [size, _] = self.common.size.numbers().icon;
        let icon = self.icon()(&|icon| icon.live_text_color(&ink));
        let icon = Badge::on(
            self.badge.as_ref(),
            icon,
            [size, width.max(super::TARGET)],
            self.common.scheme,
        );
        let mut icon = Self::centred(self.common.sides, icon);
        if calm {
            // It turns, and what centres it changes with that.
            icon = icon.instant_changes();
        }
        reach(piece.child(icon), [width, height], |button| {
            self.common.describe(button).help(help)
        })
    }

    /// The button on a piece of glass, in the way of an ordinary Material button.
    #[must_use = "an element is there only where the view lays it out"]
    pub fn on(mut self, ground: &Ground<'_>) -> El {
        let (icon, width, sides) = (self.icon(), self.across(), self.common.sides);
        let help = self.spoken();
        let (badge, size, scheme) = (self.badge, self.common.size, *self.common.scheme);
        self.common
            .on(ground, width, move |ink| {
                let [size, _] = size.numbers().icon;
                let icon = Badge::on(
                    badge.as_ref(),
                    icon(&|icon| ink.paint(icon)),
                    [size, width.max(super::TARGET)],
                    &scheme,
                );
                Self::centred(sides, icon)
            })
            .help(help)
    }
}

/// A button with words, and an icon before them if it has one (`ButtonSmallTokens.kt` and the other
/// four).
///
/// ```
/// use rune::{Color, El, row};
/// use rusty_glass::Stage;
/// use rusty_glass::components::{Button, Size};
/// use rusty_glass::material3::{Role, Seed};
///
/// struct App { glass: Stage }
///
/// fn actions(app: &App) -> El {
///     let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
///     let mut group = app.glass.group("actions");
///     let save = Button::new(&scheme, "save", "Save")
///         .size(Size::Medium)
///         .color(Role::Primary)
///         .on_press(|_: &mut App| {})
///         .el(&mut group);
///     group.el(row().child(save))
/// }
/// # let _ = actions(&App { glass: Stage::new() });
/// ```
pub struct Button<'a> {
    common: Common<'a>,
    icon: Option<&'static Icon>,
    /// Room at its end, for one that is a part of something.
    end: Option<f32>,
}

common!(Button);

impl<'a> Button<'a> {
    /// A button named by what it says. `key` tells it from the others in its group.
    pub fn new(scheme: &'a Scheme, key: &str, label: impl Into<String>) -> Self {
        Self {
            common: Common::new(scheme, key, label.into()),
            icon: None,
            end: None,
        }
    }

    /// An icon before the words.
    #[must_use]
    pub fn icon(mut self, icon: &'static Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The first part of a [`SplitButton`](super::SplitButton), with corners at the start and
    /// the end, and `end` points between its words and the second part.
    pub(super) fn part(mut self, sides: [f32; 2], end: f32) -> Self {
        self.common.sides = Some(sides);
        self.end = Some(end);
        self
    }

    /// Room before what stands on it and after.
    fn ends(&self) -> [f32; 2] {
        let start = self.common.size.numbers().ends;
        let off = self.common.sides.map_or(0.0, optical);
        [start + off, self.end.unwrap_or(start) - off]
    }

    /// An ink of its own for one that lies on glass and has no colour.
    pub(super) fn words(mut self, ink: Color) -> Self {
        self.common.words = Some(ink);
        self
    }

    /// The button as a piece of glass in `group`.
    #[must_use = "an element is there only where the view lays it out"]
    pub fn el(self, group: &mut Group) -> El {
        let height = self.common.size.height();
        let piece = self.common.piece(group, true);
        let ink = piece.ink();
        let ends = self.ends();
        let (icon, label, size) = (self.icon, &self.common.label, self.common.size);
        let content = content(icon, label, size, ends, |el| el.live_text_color(&ink));
        reach(piece.child(content), [0.0, height], |button| {
            let button = button.h(height).min_w(super::TARGET).shrink();
            self.common.describe(button)
        })
    }

    /// The button on a piece of glass, in the way of an ordinary Material button. Without a
    /// [`color`](Self::color) it is a text button: on a page or a dialog its words are in the
    /// accent (`TextButtonTokens.kt`, `DialogTokens.kt`), and on glass in the ink of the glass.
    #[must_use = "an element is there only where the view lays it out"]
    pub fn on(mut self, ground: &Ground<'_>) -> El {
        if self.common.checked.is_none() && !self.common.disabled {
            self.common.words = self.common.words.or_else(|| ground.text_button());
        }
        let (icon, words, size) = (self.icon, self.common.label.clone(), self.common.size);
        let ends = self.ends();
        self.common.on(ground, 0.0, move |ink| {
            content(icon, &words, size, ends, |el| ink.paint(el))
        })
    }
}

/// How far toward its end what stands between two different `sides` looks centred: away from the
/// rounder one (`HorizontalCenterOptically.kt`, `CenterOpticallyCoefficient`).
fn optical([start, end]: [f32; 2]) -> f32 {
    0.11 * (start - end)
}

/// What stands on a button with words, with room before it and after.
fn content(
    icon: Option<&'static Icon>,
    words: &str,
    size: Size,
    [before, after]: [f32; 2],
    ink: impl Fn(El) -> El,
) -> El {
    let numbers = size.numbers();
    let [_, side] = numbers.icon;
    rune::row()
        .shrink()
        .items_center()
        .gap(numbers.gap)
        .pl(before)
        .pr(after)
        .children(icon.map(|icon| changing(icon, side, &ink)))
        // Where a button gets less room than it asks for, its words end with dots.
        .child(ink(rune::text(words.to_owned())
            .font(numbers.words)
            .truncate()
            .shrink()))
}
