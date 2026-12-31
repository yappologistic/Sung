//! The menus: lines on a piece of glass that opens out of what was pressed and goes back into it.
//! On a compact window the piece is a sheet at the bottom.
//!
//! A piece that is no longer written cannot go back, so a menu that was closed is drawn for a
//! moment longer from what it last showed ([`Standing`]). It answers nothing then.

use std::sync::Arc;

use rune::{Anim, Cx, El, Tx, col, el, row};
use rusty_glass::Env;
use sung_language::{Language, tr};
use sung_model::Art;
use sung_theme::{metrics, motion, shape, space, state, type_scale};
use sung_ui::{Inks, Item, heading, line, menu, menu_height_in, shade};

use crate::App;
use crate::app::{At, Overlay};
use crate::overlays::Act;
use crate::parts::cover;
use crate::player;

/// The space between a menu and what it belongs to, and the least there is to the window's edge:
/// the distance between any two pieces of glass.
const GAP: f32 = space::S;
/// How much of the window a sheet may take (M `/components/bottom-sheets`: it never covers all).
const SHEET_SHARE: f32 = 0.85;
/// How long a closed menu is drawn: the way back is over after 0.235 s.
const LEAVES: f64 = 0.25;

/// A place in the window: left, top, width and height.
type Rect = [f32; 4];

/// What a menu shows.
pub(crate) struct Lines {
    /// What it is about, for the sheet: over a list of words in the middle of the window nobody
    /// has to be told.
    pub title: Title,
    pub lines: Vec<(Item, Act)>,
}

/// What stands over the lines of a sheet.
#[derive(Clone, Debug)]
pub(crate) enum Title {
    None,
    Words(String),
    /// Something with a cover, its name and what else is known of it.
    About(Option<Art>, String, String),
}

impl Title {
    pub(crate) fn named(words: &str) -> Self {
        Self::Words(words.to_owned())
    }

    pub(crate) fn about(art: Option<&Art>, title: &str, detail: String) -> Self {
        Self::About(art.cloned(), title.to_owned(), detail)
    }

    /// What a screen reader calls the menu, also where the title is not on screen.
    fn name(&self) -> &str {
        match self {
            Self::None => tr!("Menu"),
            Self::Words(words) => words,
            Self::About(_, title, _) => title,
        }
    }

    fn high(&self) -> f32 {
        match self {
            Self::None => 0.0,
            Self::Words(_) => type_scale::TITLE_LARGE.line_height,
            Self::About(..) => metrics::ROW_COVER + space::S,
        }
    }

    fn el(&self, app: &App) -> El {
        let (_, t) = player::glass(app);
        match self {
            Self::None => el(),
            Self::Words(words) => heading(words, type_scale::TITLE_LARGE, 2, &t).px(space::L),
            Self::About(art, title, detail) => row()
                .w_full()
                .px(space::L)
                .pb(space::S)
                .gap(space::M)
                .center_y()
                .child(cover(app, art.as_ref(), metrics::ROW_COVER))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .child(line(title, type_scale::TITLE_MEDIUM, t.on_surface))
                        .child(line(detail, type_scale::BODY_MEDIUM, t.on_surface_variant)),
                ),
        }
    }
}

/// How a menu stands in the window.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    /// What it opens out of. Without that it is there at once, at the pointer.
    from: Option<Rect>,
    at: Rect,
}

/// The menu that was drawn last.
#[derive(Debug)]
pub(crate) struct Standing {
    place: Place,
    title: Title,
    lines: Vec<Item>,
    /// The number of menus before it. Each has a group of its own, so that one that opens while
    /// another goes back begins at its own beginning.
    number: u64,
    /// Whether it is a sheet.
    sheet: bool,
}

/// The menus of a window.
#[derive(Debug, Default)]
pub(crate) struct Menus {
    drawn: std::cell::RefCell<Option<Standing>>,
    opened: u64,
    open: bool,
    /// Until when the closed one is drawn.
    until: Option<f64>,
    /// How much farther from the corner of the window every place in it is, in points, since the
    /// menu with this number opened. The interface may be made larger under an open menu.
    moved: std::cell::Cell<(u64, f32)>,
    /// The menus it was opened from, each with the line that led on.
    outer: Vec<(Overlay, Option<String>)>,
}

impl Menus {
    /// Takes note that the interface is drawn at another size, so that a place in the window has
    /// `by` times the points it had.
    pub(crate) fn rescaled(&self, by: f32) {
        let before = self.since_opened();
        self.moved.set((self.opened, before * by));
        // One that is on its way back would go to where its button was.
        if !self.open {
            self.drawn.replace(None);
        }
    }

    /// By how much a place in the window that was taken when the menu opened has to be multiplied.
    fn since_opened(&self) -> f32 {
        let (number, by) = self.moved.get();
        if number == self.opened { by } else { 1.0 }
    }
}

impl Overlay {
    /// What had the keyboard before it, if that is known.
    pub(crate) fn before(self) -> Option<String> {
        match self {
            Self::Actions(acting) => acting.before(),
            _ => None,
        }
    }

    /// The same menu once more, for the way back to it from one that a line of it opened.
    pub(crate) fn again(&self) -> Option<Self> {
        match self {
            Self::Song {
                track,
                from,
                row,
                at,
            } => Some(Self::Song {
                track: Arc::clone(track),
                from: from.clone(),
                row: *row,
                at: at.clone(),
            }),
            Self::Part { part, track, at } => Some(Self::Part {
                part: *part,
                track: Arc::clone(track),
                at: at.clone(),
            }),
            _ => None,
        }
    }

    /// Whether it is a menu.
    fn is_menu(&self) -> bool {
        // Without a wildcard: a menu that is not named here would be gone at once when it closes.
        match self {
            Self::Song { .. }
            | Self::Sort(..)
            | Self::Columns(..)
            | Self::Size(_)
            | Self::Group { .. }
            | Self::Folder { .. }
            | Self::Outputs(_)
            | Self::Sleep(_)
            | Self::Part { .. }
            | Self::Film { .. }
            | Self::Verses { .. }
            | Self::Queue(_)
            | Self::Library(_)
            | Self::Session { .. }
            | Self::Source { .. }
            | Self::Rate { .. }
            | Self::Places => true,
            Self::Finds(asks) => asks.is_menu(),
            Self::Pick(_)
            | Self::Unwanted
            | Self::Resting(_)
            | Self::Earlier
            | Self::Proxy(_)
            | Self::Fonts(_)
            | Self::File(_)
            | Self::Name { .. }
            | Self::Tune(_)
            | Self::FindLine(_)
            | Self::Shelving(_)
            | Self::Tidy(_)
            | Self::Versions(_)
            | Self::Crop(_)
            | Self::Rules(_)
            | Self::Cover { .. }
            | Self::Connect(_)
            | Self::Colour(_)
            | Self::Folders
            | Self::Details(_)
            | Self::Asking(_)
            | Self::Closing
            | Self::Told(..)
            | Self::Actions(_)
            | Self::Keys(_) => false,
        }
    }
}

/// Where the menu of a song or a part of it was, for the menu that one of its lines opens in its
/// place.
pub(crate) fn instead_of(from: Option<Overlay>) -> At {
    match from {
        Some(Overlay::Song { at, .. } | Overlay::Part { at, .. }) => at,
        _ => At::Control("bar play".to_owned()),
    }
}

/// How wide a menu is. Its lines are written for that in English.
fn width() -> f32 {
    match sung_language::now() {
        Language::English => metrics::MENU,
        _ => metrics::MENU_WIDE,
    }
}

/// Where a menu of this size stands: under what it belongs to with their right edges in line, or
/// over it where there is more room there. `over` is what it may not cover, if that is more, and
/// `high` how high it is in so much room.
fn beside(from: Rect, over: Option<Rect>, high: impl Fn(f32) -> f32, [w, h]: [f32; 2]) -> Rect {
    let wide = width();
    let keep = over.unwrap_or(from);
    let left = (keep[0] + keep[2] - wide).min(w - GAP - wide).max(GAP);
    let below = h - GAP - (keep[1] + keep[3] + GAP);
    let above = keep[1] - 2.0 * GAP;
    if high(f32::INFINITY) <= below || (below >= above && over.is_none()) {
        [left, keep[1] + keep[3] + GAP, wide, high(below)]
    } else {
        let high = high(above);
        [left, keep[1] - GAP - high, wide, high]
    }
}

/// Where a menu of this size stands that opens at the pointer: its corner is there, and it
/// turns to the side where there is room. Over the player bar it stands on the bar's edge, for
/// glass does not lie on glass.
fn at_point(
    [x, y]: [f32; 2],
    bar: Option<Rect>,
    high: impl Fn(f32) -> f32,
    [w, h]: [f32; 2],
) -> Rect {
    let wide = width();
    let on_bar = bar.filter(|bar| {
        (bar[0]..bar[0] + bar[2]).contains(&x) && (bar[1]..bar[1] + bar[3]).contains(&y)
    });
    let left = if x + wide > w - GAP { x - wide } else { x };
    let left = left.min(w - GAP - wide).max(GAP);
    if let Some(bar) = on_bar {
        let high = high(bar[1] - 2.0 * GAP);
        return [left, bar[1] - GAP - high, wide, high];
    }
    let high = high(h - 2.0 * GAP);
    let top = if y + high > h - GAP { y - high } else { y };
    [left, top.min(h - GAP - high).max(GAP), wide, high]
}

/// The colours of the lines on this glass.
fn inks(app: &App) -> Inks {
    let (glass, t) = player::glass(app);
    let env: Env = app.glass.env();
    Inks {
        full: t.on_surface,
        quiet: t.on_surface_variant,
        line: env.fill(&glass, state::SELECTED),
        hover: env.fill(&glass, state::HOVER),
        press: env.fill(&glass, state::PRESS),
        chosen: env.chosen(&glass, state::SELECTED),
        shows_focus: t.shows_focus,
    }
}

/// Draws the menu that is open, or the one that is going back.
pub(crate) fn draw(app: &App, cx: &Cx<App>, open: Option<(&At, Lines)>) -> Option<Vec<El>> {
    let Some((at, shown)) = open else {
        app.menus.until?;
        let drawn = app.menus.drawn.borrow();
        let standing = drawn.as_ref()?;
        let lines = standing.lines.clone();
        return Some(vec![glass(app, standing, lines, &[], None)]);
    };
    let (w, h) = cx.window_size();
    let window = [w, h];
    let sheet = app.layout.get().compact();
    let (items, acts): (Vec<Item>, Vec<Act>) = shown.lines.into_iter().unzip();
    let place = if sheet {
        let wide = w - 2.0 * GAP;
        let grip = metrics::SHEET_GRIP.1 + 2.0 * space::M;
        let above = grip + shown.title.high();
        let room = (h * SHEET_SHARE).round() - above;
        let high = above + menu_height_in(&items, metrics::ROW_DENSE, room);
        Place {
            // It rises out of the edge of the window.
            from: Some([GAP, h + GAP, wide, high]),
            at: [GAP, h - GAP - high, wide, high],
        }
    } else {
        let high = |room: f32| menu_height_in(&items, metrics::MENU_ITEM, room);
        let from = match at {
            At::Point(_) => None,
            At::Control(key) => Some(cx.window_layout(key).unwrap_or([w * 0.5, 0.0, 0.0, 0.0])),
        };
        let at = match (at, from) {
            (At::Point(point), _) => {
                let point = point.map(|at| at * app.menus.since_opened());
                at_point(point, cx.window_layout("player"), high, window)
            }
            (At::Control(key), Some(from)) => {
                // The volume it was opened from is glass and stays in sight.
                let over = (key == "bar outputs").then(|| cx.window_layout("volume panel"));
                let mut at = beside(from, over.flatten(), high, window);
                if key == crate::discover::COUNTRY {
                    // The button says what was chosen, so the list stands under its words.
                    at[0] = from[0].min(w - GAP - at[2]).max(GAP);
                }
                at
            }
            (At::Control(_), None) => [GAP, GAP, width(), high(h - 2.0 * GAP)],
        };
        Place { from, at }
    };
    let standing = Standing {
        place,
        title: shown.title,
        lines: items.clone(),
        number: app.menus.opened,
        sheet,
    };
    let piece = glass(app, &standing, items, &acts, Some(at));
    app.menus.drawn.replace(Some(standing));
    let shade = sheet.then(|| shade(&app.theme()));
    Some(shade.into_iter().chain([piece]).collect())
}

/// The glass with the lines on it. Closed, it stays where it was and says nothing.
fn glass(
    app: &App,
    standing: &Standing,
    items: Vec<Item>,
    acts: &[Act],
    opened: Option<&At>,
) -> El {
    let open = opened.is_some();
    let (glass, t) = player::glass(app);
    let Standing { place, sheet, .. } = *standing;
    let each = if sheet {
        metrics::ROW_DENSE
    } else {
        metrics::MENU_ITEM
    };
    let name = standing.title.name();
    let lines = menu(
        &inks(app),
        "menu",
        name,
        items,
        each,
        |el: El, i| match acts.get(i).cloned() {
            Some(act) => el.on_press(move |app: &mut App, tx: &mut Tx| app.act(act.clone(), tx)),
            None => el,
        },
    );
    let (wide, high) = metrics::SHEET_GRIP;
    let grip = sheet.then(|| {
        el().size(wide, high)
            .my(space::M)
            .self_center()
            .radius(shape::full(high))
            .fill(t.on_surface_variant)
            .a11y_hidden()
    });
    let content = col()
        .w_full()
        .h_full()
        .children(grip)
        .children(sheet.then(|| standing.title.el(app)))
        .child(lines);
    let radius = if sheet {
        shape::EXTRA_LARGE
    } else {
        shape::LARGE
    };
    let mut group = app.glass.group(&format!("menu {}", standing.number));
    let from = place.from.map(|[x, y, w, h]| {
        let from = group.piece("menu from", glass).size(w, h);
        // A sheet comes out of one like itself, and a menu out of a round button.
        let from = if sheet {
            from.radius(radius)
        } else {
            from.pill()
        };
        from.shown(false).el().absolute(x, y)
    });
    let [left, top, wide, high] = place.at;
    let piece = group
        .piece("menu glass", glass)
        .size(wide, high)
        .radius(radius)
        .arrives()
        .shown(open);
    let piece = if from.is_some() {
        piece.behind("menu from").opens()
    } else {
        piece.quick()
    };
    let piece = piece
        .child(content)
        .el()
        // The lines are the menu. This would be told as a dialog around them, without a name.
        .role("none")
        .absolute(left, top)
        .frame_motion(motion::DEFAULT_SPATIAL);
    let piece = match opened {
        Some(At::Control(button)) => {
            let to = button.clone();
            piece.focus_return(button.clone())
            // A menu opened by a click has no focus to give back, and the next Tab would begin at
            // the top of the window.
            .modal_tx(true, move |app: &mut App, tx: &mut Tx| {
                if !app.leave_menu(tx) {
                    tx.focus(to.clone(), tx.by_keys());
                }
            })
        }
        Some(At::Point(_)) => piece.modal_tx(true, |app: &mut App, tx: &mut Tx| {
            app.leave_menu(tx);
        }),
        None => piece,
    };
    let window = el()
        .key(format!("menu window {}", standing.number))
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .children(from)
        .child(piece);
    // Glass is never faded, and neither is what stands on it: it does both itself.
    group
        .el(window)
        .mount_whole()
        .transition_motion(Anim::INSTANT, Anim::INSTANT)
}

impl App {
    /// Remembers the menu that a line has just opened another in place of, if it did.
    pub(crate) fn go_inside(&mut self, outer: Option<Overlay>, line: Option<String>) {
        let inside = self.overlay.as_ref().is_some_and(Overlay::is_menu);
        match outer.filter(|_| inside) {
            Some(outer) => self.menus.outer.push((outer, line)),
            None => self.menus.outer.clear(),
        }
    }

    /// Whether the menu that is open was opened from another.
    pub(crate) fn is_inside(&self) -> bool {
        !self.menus.outer.is_empty()
    }

    /// Goes back to the menu this one was opened from, with the keyboard on the line that led here
    /// (W3C, menu and menubar pattern: Escape and Left). A press beside it closes them all.
    /// Returns whether there is one to go back to.
    pub(crate) fn leave_menu(&mut self, tx: &mut Tx) -> bool {
        let Some((outer, line)) = self.menus.outer.pop().filter(|_| tx.by_keys()) else {
            self.menus.outer.clear();
            self.overlay = None;
            return false;
        };
        self.overlay = Some(outer);
        if let Some(line) = line {
            tx.focus_when_shown(line, true);
        }
        true
    }

    /// Notices a menu opening and closing. Returns whether one that went back is to be drawn no
    /// longer.
    pub(crate) fn follow_menus(&mut self, clock: f64, key: rune::WakeKey, tx: &mut Tx) -> bool {
        let open = self.overlay.as_ref().is_some_and(Overlay::is_menu);
        let was = std::mem::replace(&mut self.menus.open, open);
        if !open {
            self.menus.outer.clear();
        }
        if open && !was {
            self.menus.opened += 1;
            self.menus.until = None;
        } else if was && !open {
            self.menus.until = Some(clock + LEAVES);
        }
        let Some(until) = self.menus.until else {
            return false;
        };
        if clock < until {
            tx.wake_at_key(key, until);
            return false;
        }
        self.menus.until = None;
        self.menus.drawn.replace(None);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: [f32; 2] = [1200.0, 800.0];

    /// Nothing leaves the window and nothing lies on what it belongs to.
    #[test]
    fn a_menu_stands_in_the_window_beside_its_button() {
        for high in [100.0_f32, 300.0, 560.0, 2000.0] {
            // The last one stands on the edge itself.
            for x in [8.0, 300.0, 1144.0, 1152.0] {
                for y in [8.0, 200.0, 420.0, 744.0] {
                    let from = [x, y, 48.0, 48.0];
                    let [left, top, wide, tall] = beside(from, None, |room| high.min(room), WINDOW);
                    assert!(left >= 8.0 && left + wide <= 1192.0, "{from:?} {high}");
                    assert!(top >= 8.0 && top + tall <= 792.0, "{from:?} {high}");
                    assert!(top >= y + 56.0 || top + tall <= y - 8.0, "{from:?} {high}");
                    assert!(tall >= high.min(300.0), "{from:?} {high} got {tall}");
                }
            }
        }
    }

    #[test]
    fn a_menu_at_the_pointer_has_a_corner_there_and_leaves_the_bar_free() {
        let bar = Some([96.0, 712.0, 1080.0, 64.0]);
        assert_eq!(
            at_point([300.0, 200.0], bar, |room| room.min(300.0), WINDOW),
            [300.0, 200.0, 248.0, 300.0]
        );
        assert_eq!(
            at_point([1100.0, 700.0], bar, |room| room.min(300.0), WINDOW),
            [852.0, 400.0, 248.0, 300.0]
        );
        assert_eq!(
            at_point([300.0, 740.0], bar, |room| room.min(300.0), WINDOW),
            [300.0, 404.0, 248.0, 300.0]
        );
    }
}
