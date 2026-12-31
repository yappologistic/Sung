//! That something waits, on an icon.

use rune::El;

use crate::material3::{Scheme, type_scale};

/// `BadgeTokens.kt`: `Size` and `LargeSize`.
const DOT: f32 = 6.0;
const HIGH: f32 = 16.0;
/// `Badge.kt`: `BadgeWithContentHorizontalPadding`.
const BESIDE: f32 = 4.0;
/// `Badge.kt`, how far it reaches over the icon from its upper corner: `BadgeOffset` on both axes,
/// `BadgeWithContentHorizontalOffset` and `BadgeWithContentVerticalOffset`.
const OVER: f32 = 6.0;
const OVER_COUNT: [f32; 2] = [12.0, 14.0];
/// A line around it in the colour of its number. Material has none: there it lies on a quiet
/// container. Here the marker under it can be as light, or as dark, as itself.
const LINE: f32 = 1.5;
/// The highest number that is written out.
const MOST: u32 = 99;

/// Says on an icon that something waits: a dot, or how many (`Badge.kt`, `BadgeTokens.kt`).
///
/// For a place of a [`NavigationBar`](super::NavigationBar) or a
/// [`NavigationRail`](super::NavigationRail), and for an [`IconButton`](super::IconButton). It is
/// solid, in the colour of errors, which nothing else in a bar has.
///
/// A screen reader says `words` after the name of what it stands on, and says no number by itself:
/// "3" alone does not tell what there are three of.
///
/// ```
/// use rune::{Color, El, Icon, row};
/// use rusty_glass::Stage;
/// use rusty_glass::components::{Badge, NavigationBar};
/// use rusty_glass::material3::Seed;
///
/// static HOME: Icon = Icon { name: "home", view: 24.0, body: "<path d='M4 11l8-7 8 7v9H4z'/>" };
///
/// struct App { glass: Stage, page: usize, unread: u32 }
///
/// fn navigation(app: &App) -> El {
///     let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
///     let mut group = app.glass.group("navigation");
///     let bar = NavigationBar::new(&scheme, "pages", "Pages", app.page)
///         .item(&HOME, &HOME, "Home")
///         .item(&HOME, &HOME, "Messages")
///         .badge(Badge::count(app.unread, format!("{} unread", app.unread)))
///         .on_choose(&mut group, |app: &mut App, page, _| app.page = page);
///     group.el(row().child(bar))
/// }
/// # let _ = navigation(&App { glass: Stage::new(), page: 0, unread: 3 });
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Badge {
    count: Option<u32>,
    words: String,
}

impl Badge {
    /// A dot: there is something.
    pub fn dot(words: impl Into<String>) -> Self {
        Self {
            count: None,
            words: words.into(),
        }
    }

    /// How many there are. More than 99 are "99+", and with none there is no badge.
    pub fn count(count: u32, words: impl Into<String>) -> Self {
        Self {
            count: Some(count),
            words: words.into(),
        }
    }

    fn there(&self) -> bool {
        self.count != Some(0)
    }

    /// `name` with what it says.
    pub(super) fn named(badge: Option<&Self>, name: &str) -> String {
        match badge.filter(|badge| badge.there() && !badge.words.is_empty()) {
            Some(badge) => format!("{name}, {}", badge.words),
            None => name.to_owned(),
        }
    }

    /// `icon`, which is `size` large and in the middle of what is `width` wide, with the badge on its
    /// upper corner at the end of the line.
    pub(super) fn on(
        badge: Option<&Self>,
        icon: El,
        [size, width]: [f32; 2],
        scheme: &Scheme,
    ) -> El {
        let Some(badge) = badge.filter(|badge| badge.there()) else {
            return icon;
        };
        let (high, [over, down]) = match badge.count {
            Some(_) => (HIGH, OVER_COUNT),
            None => (DOT, [OVER; 2]),
        };
        let number = badge.count.map(|count| {
            let number = if count > MOST {
                format!("{MOST}+")
            } else {
                count.to_string()
            };
            rune::text(number)
                .font(type_scale::LABEL_SMALL)
                .color(scheme.on_error)
        });
        let mut badge = rune::row()
            .h(high)
            .min_w(high)
            .center()
            .radius(high * 0.5)
            .fill(scheme.error)
            .children(number);
        if high > DOT {
            badge = badge.px(BESIDE);
        }
        let line = rune::row()
            .padding(LINE)
            .radius(high * 0.5 + LINE)
            .fill(scheme.on_error)
            .child(badge);
        // It begins at one place of the icon and grows away from it. Where it would leave what the
        // icon stands on it goes back over the icon, as Material's does.
        let before = rune::el().w(size - over - LINE).shrink();
        let room = ((width - size) * 0.5).max(0.0);
        let place = rune::row()
            .absolute(0.0, 0.0)
            .w(size + room)
            .offset(0.0, down - high - LINE)
            .inert()
            .a11y_hidden()
            .child(before)
            .child(line);
        rune::row().size(size, size).child(icon).child(place)
    }
}
