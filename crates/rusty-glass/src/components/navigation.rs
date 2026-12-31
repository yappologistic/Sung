//! Where in the app one is, as a bar and as a rail.

use std::fmt;

use rune::{Direction, El, Icon, Live, Tx};

use super::{Badge, Ground};
use crate::material3::{Role, Scheme, type_scale};
use crate::piece::length;
use crate::{Group, Selection};

/// `NavigationBarTokens.kt`: `ContainerHeight` and `ItemIconSize`; the space between icon and label
/// is `ItemActiveIndicatorIconLabelSpace`, less what the marker takes at its ends.
const BAR: f32 = 64.0;
const ICON: f32 = 24.0;
const GAP: f32 = 2.0;
/// `NavigationRailCollapsedTokens.kt`, `NarrowContainerWidth`, and
/// `NavigationRailBaselineItemTokens.kt`, `ContainerHeight`.
const RAIL: f32 = 80.0;
const RAIL_ITEM: f32 = 64.0;
/// Room between the glass and the marker, so that their corners turn around one centre.
const AROUND: f32 = 4.0;

struct Item {
    icon: &'static Icon,
    chosen: &'static Icon,
    label: String,
    badge: Option<Badge>,
}

/// What a bar and a rail have in common.
struct Places<'a> {
    scheme: &'a Scheme,
    key: String,
    label: String,
    selected: Option<usize>,
    items: Vec<Item>,
}

impl<'a> Places<'a> {
    fn new(scheme: &'a Scheme, key: &str, label: String, selected: Option<usize>) -> Self {
        Self {
            scheme,
            key: key.to_owned(),
            label,
            selected,
            items: Vec::new(),
        }
    }

    /// Glass with a marker that glides from place to place. `lengths` are those of a place along
    /// and across the bar.
    fn el<S: 'static>(
        self,
        group: &mut Group,
        vertical: bool,
        direction: Option<Direction>,
        [length, thickness]: [f32; 2],
        choose: impl Fn(&mut S, usize, &mut Tx) + 'static,
    ) -> El {
        let count = self.items.len();
        let glass = self.scheme.glass();
        let (stage, known) = (group.stage().clone(), group.scoped(&self.key));
        let radius = length.min(thickness) * 0.5;
        #[expect(clippy::cast_precision_loss, reason = "a handful of places")]
        let along = length * count as f32 + 2.0 * AROUND;
        let across = thickness + 2.0 * AROUND;
        let (width, height) = if vertical {
            (across, along)
        } else {
            (along, across)
        };
        #[expect(clippy::cast_precision_loss, reason = "a handful of places")]
        let least = length.min(super::TARGET) * count as f32 + 2.0 * AROUND;
        let piece = group
            .piece(&self.key, glass)
            .size(width, height)
            .yields(vertical, least)
            .radius(radius + AROUND);
        let ground = Ground::new(self.scheme, &stage, glass, &piece.ink());
        // `ItemActiveIndicatorColor` is the container of the secondary accent. In the dark that is a
        // deep tone for an opaque bar. Glass over a bright page is lighter, and there the container
        // had to be a middle grey. The accent itself is what the other choices on glass have.
        let role = if self.scheme.dark {
            Role::Secondary
        } else {
            Role::SecondaryContainer
        };
        let (fill, ink) = ground.chosen(role);
        let selected = self.selected.filter(|index| *index < count);
        let mut marks = Selection::new(&stage, &self.key, selected, ground.ink())
            .known_as(known)
            .places()
            .yields()
            .label(&*self.label)
            .thickness(thickness)
            .marker(fill, ink)
            .hover(ground.hovered())
            .ring(ground.line());
        // Under each other they stand as they do, and only the badge on each changes sides.
        marks = marks.follows_direction();
        if vertical {
            marks = marks.vertical();
        }
        // The words stay clear of the round ends of the marker.
        let ends = AROUND
            + if vertical {
                (thickness - length) * 0.5
            } else {
                0.0
            };
        for (index, item) in self.items.into_iter().enumerate() {
            let icon = if selected == Some(index) {
                item.chosen
            } else {
                item.icon
            };
            let (name, badge) = (item.label, item.badge);
            let (scheme, spoken) = (*self.scheme, Badge::named(badge.as_ref(), &name));
            marks = marks.cell(length, spoken, move |ink| {
                let icon = rune::icon(icon, ICON).live_text_color(ink);
                let icon = Badge::on(badge.as_ref(), icon, [ICON, length], &scheme);
                place(icon, &name, ends, ink)
            });
        }
        let marks = rune::row()
            .role("navigation")
            .label(self.label)
            .w_full()
            .h_full()
            .padding(AROUND)
            .child(marks.on_choose(choose));
        piece.child(directed(marks, direction)).el()
    }
}

/// `el` in a direction of its own, if it was given one.
pub(super) fn directed(el: El, direction: Option<Direction>) -> El {
    match direction {
        Some(direction) => el.dir(direction),
        None => el,
    }
}

/// The direction that `right_to_left` asks for.
pub(super) fn direction(backward: bool) -> Direction {
    if backward {
        Direction::Rtl
    } else {
        Direction::Ltr
    }
}

/// An icon over its name.
fn place(icon: El, name: &str, ends: f32, ink: &Live<rune::Color>) -> El {
    rune::col()
        .w_full()
        .px(ends)
        .items_center()
        .gap(GAP)
        .child(icon)
        .child(
            rune::text(name.to_owned())
                .font(type_scale::LABEL_MEDIUM)
                .max_w_full()
                .truncate()
                .live_text_color(ink),
        )
}

macro_rules! places {
    ($name:ident) => {
        impl<'a> $name<'a> {
            /// No places yet, `selected` counted from 0, and `label` for screen readers.
            pub fn new(
                scheme: &'a Scheme,
                key: &str,
                label: impl Into<String>,
                selected: usize,
            ) -> Self {
                Self::made(Places::new(scheme, key, label.into(), Some(selected)))
            }

            /// Adds a place. `chosen` is its icon while one is there, which Material fills.
            #[must_use]
            pub fn item(
                mut self,
                icon: &'static Icon,
                chosen: &'static Icon,
                label: impl Into<String>,
            ) -> Self {
                self.places.items.push(Item {
                    icon,
                    chosen,
                    label: label.into(),
                    badge: None,
                });
                self
            }

            /// Says on the icon of the place that was added last that something waits there.
            #[must_use]
            pub fn badge(mut self, badge: Badge) -> Self {
                if let Some(item) = self.places.items.last_mut() {
                    item.badge = Some(badge);
                }
                self
            }
        }

        impl fmt::Debug for $name<'_> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_struct(stringify!($name))
                    .field("key", &self.places.key)
                    .field("selected", &self.places.selected)
                    .field("items", &self.places.items.len())
                    .finish_non_exhaustive()
            }
        }
    };
}

/// A navigation bar for three to five places, for the foot of a narrow window
/// (`NavigationBarTokens.kt`).
///
/// Material's bar goes from edge to edge. On glass it floats: content runs past it on all sides.
/// The marker is Material's indicator, large enough for the name as well, and glides over the
/// icons, which change colour exactly where it covers them. Tab goes to the bar, and the arrow keys
/// go from place to place.
///
/// ```
/// use rune::{Color, El, Icon, row};
/// use rusty_glass::Stage;
/// use rusty_glass::components::NavigationBar;
/// use rusty_glass::material3::Seed;
///
/// static HOME: Icon = Icon { name: "home", view: 24.0, body: "<path d='M4 11l8-7 8 7v9H4z'/>" };
///
/// struct App { glass: Stage, page: usize }
///
/// fn navigation(app: &App) -> El {
///     let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
///     let mut group = app.glass.group("navigation");
///     let bar = NavigationBar::new(&scheme, "pages", "Pages", app.page)
///         .item(&HOME, &HOME, "Home")
///         .item(&HOME, &HOME, "Search")
///         .on_choose(&mut group, |app: &mut App, page, _| app.page = page);
///     group.el(row().child(bar))
/// }
/// # let _ = navigation(&App { glass: Stage::new(), page: 0 });
/// ```
pub struct NavigationBar<'a> {
    places: Places<'a>,
    item_width: f32,
    direction: Option<Direction>,
}

places!(NavigationBar);

impl<'a> NavigationBar<'a> {
    fn made(places: Places<'a>) -> Self {
        Self {
            places,
            item_width: 80.0,
            direction: None,
        }
    }

    /// How wide each place is where there is room for all, in points: 80 without this, and
    /// [`TARGET`](super::TARGET) at least.
    ///
    /// Four places want 328 points, which a narrow window with large text may not have. The places
    /// share what the parent of the bar has then, as Material's do, down to a `TARGET` each, and
    /// long names end in an ellipsis. In a row with others the bar takes what it wants unless it is
    /// told to give way: [`shrink`](rune::El::shrink) on what [`on_choose`](Self::on_choose)
    /// returns.
    #[must_use]
    pub fn item_width(mut self, points: f32) -> Self {
        self.item_width = length(points).max(super::TARGET);
        self
    }

    /// Whether the first place is at the right, whatever is around the bar. Without this it is where
    /// the [`El::dir`](rune::El::dir) that the bar is laid out in begins, as with everything else in
    /// this module.
    #[must_use]
    pub fn right_to_left(mut self, backward: bool) -> Self {
        self.direction = Some(direction(backward));
        self
    }

    /// The bar as a piece of glass in `group`. `choose` is told which place was pressed.
    #[must_use = "an element is there only where the view lays it out"]
    pub fn on_choose<S: 'static>(
        self,
        group: &mut Group,
        choose: impl Fn(&mut S, usize, &mut Tx) + 'static,
    ) -> El {
        let place = [self.item_width, BAR - 2.0 * AROUND];
        self.places.el(group, false, self.direction, place, choose)
    }
}

/// A navigation rail for three to seven places, for the side of a window from
/// [`WindowClass::Medium`](crate::material3::WindowClass::Medium) on
/// (`NavigationRailCollapsedTokens.kt`, `NavigationRailBaselineItemTokens.kt`).
///
/// The same as a [`NavigationBar`], with its places under each other. It floats beside the content,
/// 80 wide. In a low window the places come closer together, down to a
/// [`TARGET`](super::TARGET) each.
///
/// ```
/// use rune::{Color, El, Icon, row};
/// use rusty_glass::Stage;
/// use rusty_glass::components::NavigationRail;
/// use rusty_glass::material3::Seed;
///
/// static HOME: Icon = Icon { name: "home", view: 24.0, body: "<path d='M4 11l8-7 8 7v9H4z'/>" };
///
/// struct App { glass: Stage, page: usize }
///
/// fn navigation(app: &App) -> El {
///     let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
///     let mut group = app.glass.group("navigation");
///     let rail = NavigationRail::new(&scheme, "pages", "Pages", app.page)
///         .item(&HOME, &HOME, "Home")
///         .item(&HOME, &HOME, "Search")
///         .on_choose(&mut group, |app: &mut App, page, _| app.page = page);
///     group.el(row().child(rail))
/// }
/// # let _ = navigation(&App { glass: Stage::new(), page: 0 });
/// ```
pub struct NavigationRail<'a> {
    places: Places<'a>,
}

places!(NavigationRail);

impl<'a> NavigationRail<'a> {
    fn made(places: Places<'a>) -> Self {
        Self { places }
    }

    /// The rail as a piece of glass in `group`. `choose` is told which place was pressed.
    #[must_use = "an element is there only where the view lays it out"]
    pub fn on_choose<S: 'static>(
        self,
        group: &mut Group,
        choose: impl Fn(&mut S, usize, &mut Tx) + 'static,
    ) -> El {
        let place = [RAIL_ITEM, RAIL - 2.0 * AROUND];
        self.places.el(group, true, None, place, choose)
    }
}
