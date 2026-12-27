//! The lines of a menu. What they stand on is the caller's.

use rune::{Color, El, HasPopup, ScrollFade, ScrollSpec, col, el, icon, row, text};
use sung_assets::{CHEVRON, Glyph};
use sung_theme::{metrics, shape, space, state, type_scale};

use crate::focus::told;
use crate::weight::weighed;

/// One line of a menu.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each says one thing about the line and none excludes another"
)]
#[derive(Clone, Debug)]
pub struct Item {
    /// The key of its element.
    pub key: String,
    /// Its glyph.
    pub glyph: Option<&'static Glyph>,
    /// What it says.
    pub label: String,
    /// How it is set now, at the end of the line.
    pub now: Option<String>,
    /// Whether it can be used now.
    pub enabled: bool,
    /// Whether a line is drawn above it, to start a new group.
    pub apart: bool,
    /// Whether it is the choice in force.
    pub checked: bool,
    /// Whether it opens another menu.
    pub leads: bool,
}

impl Item {
    /// An item with a glyph.
    pub fn new(key: impl Into<String>, glyph: &'static Glyph, label: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            glyph: Some(glyph),
            label: label.into(),
            now: None,
            enabled: true,
            apart: false,
            checked: false,
            leads: false,
        }
    }

    /// A line without a picture. Its words stand under those of the others.
    pub fn bare(key: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            glyph: None,
            ..Self::new(key, &sung_assets::CHECK, label)
        }
    }

    /// Says how it is set now, at the end of the line (T `ListTokens`, trailing supporting text).
    #[must_use]
    pub fn now(mut self, words: impl Into<String>) -> Self {
        self.now = Some(words.into());
        self
    }

    /// Starts a new group.
    #[must_use]
    pub fn apart(mut self) -> Self {
        self.apart = true;
        self
    }

    /// It opens another menu, and an arrow at its end says so (M `/components/menus`, submenu).
    #[must_use]
    pub fn leads(mut self) -> Self {
        self.leads = true;
        self
    }

    /// Whether it can be used now.
    #[must_use]
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

/// The colours of a menu. On glass they come from the glass and not from the page behind it.
#[derive(Clone, Copy, Debug)]
pub struct Inks {
    /// The words.
    pub full: Color,
    /// Glyphs, and what stands at the end of a line.
    pub quiet: Color,
    /// The line between two groups.
    pub line: Color,
    /// Under the line the pointer is on.
    pub hover: Color,
    /// Under the line being pressed, or the one the keyboard is on.
    pub press: Color,
    /// Under the choice in force, and what stands on it.
    pub chosen: (Color, Color),
    /// See [`Theme::shows_focus`](sung_theme::Theme::shows_focus).
    pub shows_focus: bool,
}

/// The space around the lines, which makes the corners of a line and of the menu one pair.
const AROUND: f32 = space::XS;
/// What a line between two groups takes with its spaces.
const APART: f32 = metrics::HAIRLINE + 2.0 * space::XS;

/// How high a menu of these lines is when it does not have to scroll.
pub fn menu_height(lines: &[Item], line: f32) -> f32 {
    let height = |item: &Item| line + if item.apart { APART } else { 0.0 };
    lines.iter().map(height).sum::<f32>() + 2.0 * AROUND
}

/// How much of the last line is seen where there are more: its words, under the fade.
const CUT: f32 = 0.75;

/// How high a menu of these lines is where there is no more than `room` for it. When they do not
/// all fit it ends in one of them, so that it can be seen that there are more.
pub fn menu_height_in(lines: &[Item], line: f32, room: f32) -> f32 {
    if menu_height(lines, line) <= room {
        return menu_height(lines, line);
    }
    let mut end = AROUND;
    let mut best = room;
    for item in lines {
        let start = end + if item.apart { APART } else { 0.0 };
        if start + CUT * line > room {
            break;
        }
        best = start + CUT * line;
        end = start + line;
    }
    best
}

/// The lines of a menu, each `height` high (T `MenuTokens`: 48 is also the least a target may
/// be), as a group the arrow keys and letters move in. Where there is no room for all of them
/// they scroll, and fade where they go on. `name` is what a screen reader calls it, and `press`
/// attaches the handler of line `i`.
pub fn menu(
    inks: &Inks,
    key: &str,
    name: &str,
    lines: Vec<Item>,
    height: f32,
    press: impl Fn(El, usize) -> El,
) -> El {
    let mut list = col()
        .key(key)
        .w_full()
        .role("menu")
        .label(name)
        .focus_group()
        .py(AROUND);
    // Where one line is the choice in force, they are choices, and which one it is is said.
    let choices = lines.iter().any(|item| item.checked);
    for (i, item) in lines.into_iter().enumerate() {
        if item.apart {
            list = list.child(
                el().h(metrics::HAIRLINE)
                    .mx(space::M)
                    .my(space::XS)
                    .fill(inks.line)
                    .a11y_hidden(),
            );
        }
        let (full, quiet) = if item.checked {
            (inks.chosen.1, inks.chosen.1)
        } else {
            (inks.full, inks.quiet)
        };
        let shade = |ink: Color| {
            if item.enabled {
                ink
            } else {
                state::disabled(ink)
            }
        };
        let mut line = row()
            .key(item.key)
            .h(height)
            .mx(AROUND)
            .px(space::M)
            .gap(space::M)
            .center_y()
            .radius(shape::MEDIUM)
            .role(if choices { "menuitemradio" } else { "menuitem" })
            .label(match &item.now {
                Some(now) => format!("{}, {now}", item.label),
                None => item.label.clone(),
            })
            .disabled(!item.enabled)
            .focusable(item.enabled)
            .focus_highlight(inks.press)
            .focus_ring(metrics::RING_OUTER, -metrics::RING_OUTER, inks.full)
            .child(match item.glyph {
                Some(glyph) => {
                    icon(glyph.at(metrics::GLYPH_SMALL), metrics::GLYPH_SMALL).color(shade(quiet))
                }
                None => el().size(metrics::GLYPH_SMALL, metrics::GLYPH_SMALL),
            })
            .child(
                text(&item.label)
                    .font(weighed(type_scale::BODY_LARGE))
                    .color(shade(full))
                    .truncate()
                    .grow(1.0),
            );
        if choices {
            line = line.checked(item.checked);
        }
        if item.checked {
            line = line.fill(inks.chosen.0);
        }
        if item.enabled {
            // One surface at a time: these take the place of the one under the choice.
            line = line.hover_fill(inks.hover).press_fill(inks.press);
            line = press(line, i);
        }
        if let Some(now) = item.now {
            line = line.child(
                text(now)
                    .font(weighed(type_scale::LABEL_LARGE))
                    .color(shade(quiet))
                    .a11y_hidden(),
            );
        }
        if item.leads {
            let arrow = CHEVRON.at(metrics::GLYPH_SMALL);
            line = line
                .has_popup(HasPopup::Menu)
                .child(icon(arrow, metrics::GLYPH_SMALL).color(shade(quiet)));
        }
        list = list.child(told(inks.shows_focus, line));
    }
    col()
        .w_full()
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .scroll_fade(ScrollFade::strength(space::XL))
        .child(list)
}
