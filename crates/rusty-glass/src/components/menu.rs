//! A menu that opens out of its button.

use std::fmt;
use std::rc::Rc;

use rune::{Align, Color, El, Icon, IntoPressHandler, ScrollSpec, Side, Tx, TxHandler};

use super::{Button, Ground, IconButton, RING, SplitButton};
use crate::Group;
use crate::material3::{Role, Scheme, shape, state, type_scale};
use crate::piece::length;

/// Makes the handler of choice number so and so.
pub(super) type Choose = Rc<dyn Fn(usize) -> TxHandler>;

pub(super) fn chooser<S: 'static>(choose: impl Fn(&mut S, usize, &mut Tx) + 'static) -> Choose {
    let choose = Rc::new(choose);
    Rc::new(move |index| {
        let choose = Rc::clone(&choose);
        (move |state: &mut S, tx: &mut Tx| choose(state, index, tx)).into_tx_handler()
    })
}

/// One line of a [`Menu`].
#[derive(Clone, Debug)]
pub struct MenuItem {
    label: String,
    icon: Option<&'static Icon>,
    hint: Option<String>,
    checked: Option<bool>,
    disabled: bool,
    apart: bool,
}

impl MenuItem {
    /// A line that says `label`.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            icon: None,
            hint: None,
            checked: None,
            disabled: false,
            apart: false,
        }
    }

    /// An icon before the words. The words of lines without one stand under those of the others.
    #[must_use]
    pub fn icon(mut self, icon: &'static Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// A few quiet words at its end, such as the key that does the same.
    #[must_use]
    pub fn hint(mut self, words: impl Into<String>) -> Self {
        self.hint = Some(words.into());
        self
    }

    /// Makes it one of several choices, and says whether it is the one in force. That one has a
    /// check in place of its icon.
    #[must_use]
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = Some(checked);
        self
    }

    /// Greys it out and stops it from answering.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Starts a new part of the menu, with a line above it.
    #[must_use]
    pub fn apart(mut self) -> Self {
        self.apart = true;
        self
    }

    fn height(&self) -> f32 {
        let apart = if self.apart { LINE + 2.0 * APART } else { 0.0 };
        apart + super::TARGET
    }
}

/// What a [`Menu`] comes out of: an [`IconButton`], a [`Button`] or a [`SplitButton`], each of
/// which turns into one.
pub struct Opener<'a>(Kind<'a>);

enum Kind<'a> {
    Icon(IconButton<'a>),
    Words(Button<'a>),
    Split(SplitButton<'a>),
}

impl fmt::Debug for Opener<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Kind::Icon(button) => button.fmt(f),
            Kind::Words(button) => button.fmt(f),
            Kind::Split(button) => button.fmt(f),
        }
    }
}

impl<'a> From<IconButton<'a>> for Opener<'a> {
    fn from(button: IconButton<'a>) -> Self {
        Self(Kind::Icon(button))
    }
}

impl<'a> From<Button<'a>> for Opener<'a> {
    fn from(button: Button<'a>) -> Self {
        Self(Kind::Words(button))
    }
}

impl<'a> From<SplitButton<'a>> for Opener<'a> {
    fn from(button: SplitButton<'a>) -> Self {
        Self(Kind::Split(button))
    }
}

impl Opener<'_> {
    /// The key of the piece that the drop leaves and goes back to.
    fn key(&self) -> String {
        match &self.0 {
            Kind::Icon(button) => button.key().to_owned(),
            Kind::Words(button) => button.key().to_owned(),
            Kind::Split(button) => button.more_key(),
        }
    }

    /// What a screen reader calls it, and the menu as well.
    fn name(&self) -> String {
        match &self.0 {
            Kind::Icon(button) => button.name().to_owned(),
            Kind::Words(button) => button.name().to_owned(),
            Kind::Split(button) => button.more_name().to_owned(),
        }
    }

    fn el(self, open: bool, group: &mut Group) -> El {
        let home = home(group, &self.key());
        let button = match self.0 {
            Kind::Icon(button) => button.expanded(open).el(group),
            Kind::Words(button) => button.expanded(open).el(group),
            // The keyboard goes back to its second part, which has its home there.
            Kind::Split(button) => return button.expanded(open).el(group),
        };
        rune::row().shrink().key(home).child(button)
    }
}

/// The key of what stands around the button `key` alone, where the keyboard goes back to.
pub(super) fn home(group: &Group, key: &str) -> String {
    group.scoped(&format!("{key}/home"))
}

/// `SegmentedMenuTokens.kt`: `GroupPadding`, `ItemLeadingSpace`, `ItemBetweenSpace`,
/// `ItemLeadingIconSize`. The space around the lines takes away from the one at their ends.
const AROUND: f32 = 4.0;
const ENDS: f32 = 12.0;
const BETWEEN: f32 = 12.0;
const ICON: f32 = 20.0;
/// The line between two parts, and the space on both sides of it.
const LINE: f32 = 1.0;
const APART: f32 = 4.0;
/// How much of the line at the edge a menu that scrolls shows, and how far its lines fade there. Its
/// words are cut through: a whole line, or the empty space above one, would look like the end.
const CUT: f32 = 31.0;
const FADE: f32 = 16.0;
/// How strong that line is in the ink of the glass. It is no control, and needs no contrast.
const LINE_SHARE: f32 = 0.24;

/// Material's `check`, drawn as a line like [`CLOSE`](super::fab::CLOSE).
static CHECK: Icon = Icon {
    name: "check",
    view: 24.0,
    body: r#"<path d="M5.5 12.5l4.2 4.2L18.5 7.8" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// A menu of glass that comes out of its button, a drop that lets go and spreads, and goes back
/// into it (`SegmentedMenuTokens.kt`).
///
/// It takes the keyboard while it is open: the arrow keys go from line to line, letters jump, and
/// Escape or a press beside it calls [`on_dismiss`](Self::on_dismiss). Keep it in the view while it
/// is closed, or it cannot go back.
///
/// The element has the size of its button, in a row with others too. The menu lies over what is near
/// it, 8 points under the button, and turns by itself where the window ends: over the button if there
/// is no room below, and to its other end if there is none beside it. In a window lower than its
/// lines it scrolls, and opens at the line in force. [`at_start`](Self::at_start) and
/// [`above`](Self::above) say where it goes when there is room on both sides.
///
/// While it is open its group lies over what comes after it in the same parent. What comes later
/// elsewhere in the view lies over the menu, as over all glass, so write the content first. Glass of
/// its own group is in one layer with it: where it would open over other pieces, give it another
/// group than theirs. What scrolls or clips cuts it off, as everything else in it: a menu belongs on
/// a bar beside a list, and neither in the list nor in a [`Dialog`](super::Dialog).
///
/// Lines are 48 high and not Material's 44, so that each is a full target, and their hints are in
/// `label_medium` and not in `label_small`, which is thin for words on glass.
///
/// ```
/// use rune::{Color, El, Icon, row};
/// use rusty_glass::Stage;
/// use rusty_glass::components::{IconButton, Menu, MenuItem};
/// use rusty_glass::material3::Seed;
///
/// static MORE: Icon = Icon { name: "more", view: 24.0, body: "<path d='M10 10h4v4h-4z'/>" };
///
/// struct Files { glass: Stage, open: bool }
///
/// fn more(files: &Files) -> El {
///     let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
///     let mut group = files.glass.group("more");
///     let button = IconButton::new(&scheme, "more", &MORE, "More")
///         .on_press(|files: &mut Files| files.open = true);
///     let menu = Menu::new(&scheme, "file menu", button, files.open)
///         .item(MenuItem::new("Rename").hint("F2"))
///         .item(MenuItem::new("Delete").apart())
///         .on_choose(|files: &mut Files, _index, _| files.open = false)
///         .on_dismiss(|files: &mut Files| files.open = false)
///         .el(&mut group);
///     group.el(row().child(menu))
/// }
/// # let _ = more(&Files { glass: Stage::new(), open: true });
/// ```
pub struct Menu<'a> {
    scheme: &'a Scheme,
    key: String,
    button: Opener<'a>,
    open: bool,
    width: f32,
    most: f32,
    start: bool,
    above: bool,
    items: Vec<MenuItem>,
    choose: Option<Choose>,
    dismiss: Option<TxHandler>,
}

impl fmt::Debug for Menu<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Menu")
            .field("key", &self.key)
            .field("open", &self.open)
            .field("items", &self.items)
            .finish_non_exhaustive()
    }
}

impl<'a> Menu<'a> {
    /// A menu that comes out of `button` and is `open` or not.
    pub fn new(scheme: &'a Scheme, key: &str, button: impl Into<Opener<'a>>, open: bool) -> Self {
        Self {
            scheme,
            key: key.to_owned(),
            button: button.into(),
            open,
            width: 224.0,
            most: f32::INFINITY,
            start: false,
            above: false,
            items: Vec::new(),
            choose: None,
            dismiss: None,
        }
    }

    /// How wide it is, in points: 224 without this. Material goes from 112 to 280. Its lines are
    /// [`TARGET`](super::TARGET) wide at least.
    #[must_use]
    pub fn width(mut self, points: f32) -> Self {
        self.width = length(points).max(super::TARGET + 2.0 * AROUND);
        self
    }

    /// The menu begins where its button begins. Without this both end together, for a button at
    /// the end of a bar.
    #[must_use]
    pub fn at_start(mut self) -> Self {
        self.start = true;
        self
    }

    /// It opens upward where there is room, for a button at the foot of a window. Without this it does
    /// so where there is none below.
    #[must_use]
    pub fn above(mut self) -> Self {
        self.above = true;
        self
    }

    /// How high it can get, in points, where that is less than the window has room for. One with more
    /// lines scrolls, and opens at the line in force. It takes as much of that height as ends in the
    /// middle of a line, which says that there are more.
    #[must_use]
    pub fn max_height(mut self, points: f32) -> Self {
        self.most = points.max(super::TARGET);
        self
    }

    /// Adds a line.
    #[must_use]
    pub fn item(mut self, item: MenuItem) -> Self {
        self.items.push(item);
        self
    }

    /// A line was pressed: which one, counted from 0.
    #[must_use]
    pub fn on_choose<S: 'static>(
        mut self,
        choose: impl Fn(&mut S, usize, &mut Tx) + 'static,
    ) -> Self {
        self.choose = Some(chooser(choose));
        self
    }

    /// Escape, or a press beside the open menu.
    #[must_use]
    pub fn on_dismiss<S: 'static>(mut self, dismiss: impl Fn(&mut S) + 'static) -> Self {
        self.dismiss = Some(dismiss.into_tx_handler());
        self
    }

    /// The button and its menu, as pieces of glass in `group`.
    #[must_use = "an element is there only where the view lays it out"]
    pub fn el(self, group: &mut Group) -> El {
        let glass = self.scheme.glass();
        let stage = group.stage().clone();
        let (parent, name) = (self.button.key(), self.button.name());
        let button = self.button.el(self.open, group);
        // The key of the button is its own in the group alone. These are so in the window.
        let home = home(group, &parent);
        let lines = group.scoped(&format!("{}/lines", self.key));
        // How far down the end of the last line is, and which one is in force.
        let (mut end, mut force, mut cut) = (AROUND, None, None);
        for (index, item) in self.items.iter().enumerate() {
            end += item.height();
            let ends = end - super::TARGET + CUT;
            cut = Some(ends)
                .filter(|ends| (super::TARGET..=self.most).contains(ends))
                .or(cut);
            if item.checked == Some(true) {
                force = Some(format!("{}/{index}", self.key));
            }
        }
        let whole = end + AROUND;
        let height = if whole > self.most {
            cut.unwrap_or(self.most)
        } else {
            whole
        };
        let piece = group
            .piece(&self.key, glass)
            .size(self.width, height)
            .radius(shape::LARGE)
            .behind(&parent)
            .opens()
            .shown(self.open);
        let ground = Ground::new(self.scheme, &stage, glass, &piece.ink());
        let mut list = rune::col().w_full().padding(AROUND);
        let icons = (self.items.iter()).any(|item| item.icon.is_some() || item.checked.is_some());
        for (index, item) in self.items.into_iter().enumerate() {
            if item.apart {
                list = list.child(
                    rune::el()
                        .h(LINE)
                        .mx(ENDS)
                        .my(APART)
                        .fill(ground.line().alpha(LINE_SHARE))
                        .a11y_hidden(),
                );
            }
            let press = self.choose.as_ref().map(|choose| choose(index));
            list = list.child(line(
                &ground,
                &format!("{}/{index}", self.key),
                item,
                icons,
                press,
            ));
        }
        if self.open {
            // The panel stays in the view when it closes. This comes and goes: one that scrolls
            // begins at the line in force, and the button gets the keyboard back.
            let scrolled = lines.clone();
            list = list.child(
                rune::el()
                    .key(format!("{}/open", self.key))
                    .absolute(0.0, 0.0)
                    .a11y_hidden()
                    .on_mount_any(move |tx| {
                        if let Some(force) = &force {
                            tx.scroll_center_in_instant(&*scrolled, &**force);
                        }
                    })
                    .on_unmount_any(move |tx| {
                        let ring = tx.focus_visible();
                        tx.return_focus(&*home, ring);
                    }),
            );
        }
        // Where there is room for all of it nothing scrolls. The window may have less than that.
        let list = rune::col()
            .key(lines)
            .w_full()
            .h_full()
            .scroll(ScrollSpec::default())
            .scroll_edge_fade(FADE)
            .child(list.shrink_by(0.0));
        // The panel is what is modal, and without a role of its own a dialog without a name.
        let panel = piece.child(list).el();
        let mut panel = panel.role("menu").label(name).focus_group();
        if let (true, Some(dismiss)) = (self.open, self.dismiss) {
            panel = panel.modal_handler(true, dismiss);
        }
        // It takes no room in the layout, and Rune turns it to where the window has some.
        let anchor = group.scoped(&format!("{}/anchor", self.key));
        let side = if self.above { Side::Top } else { Side::Bottom };
        let align = if self.start { Align::Start } else { Align::End };
        let panel = panel.anchored_fit(&*anchor, side, align, super::GAP);
        if self.open {
            // Not while it goes: a dialog that one of its lines has opened comes over it.
            group.lies_over();
        }
        if group.shows(&self.key) {
            group.reaches([self.width, height + super::GAP]);
        }
        let button = rune::row().key(anchor).shrink().child(button);
        let whole = rune::col().shrink().child(button).child(panel);
        if self.start {
            whole.items_start()
        } else {
            whole.items_end()
        }
    }
}

/// A line of the menu.
fn line(
    ground: &Ground<'_>,
    key: &str,
    item: MenuItem,
    icons: bool,
    press: Option<TxHandler>,
) -> El {
    let chosen = (item.checked == Some(true)).then(|| ground.chosen(Role::TertiaryContainer));
    let paint = |el: El, quiet: bool| match (chosen, quiet) {
        (Some((_, ink)), _) => el.color(ink),
        (None, true) => ground.written(el, ground.quiet()),
        (None, false) => el.live_text_color(ground.ink()),
    };
    let [hover, pressed] = match chosen {
        Some(chosen) => Ground::answers(chosen),
        None => [ground.hovered(), ground.pressed()],
    };
    let ring = chosen.map_or_else(|| ground.quiet(), |(_, ink)| ink);
    // A line that is in force says so with a sign as well as with its colour (`Menu.kt`,
    // `selectedLeadingIcon`), in place of an icon of its own.
    let icon = chosen.map(|_| &CHECK).or(item.icon);
    let sign = match icon {
        Some(icon) => Some(paint(rune::icon(icon, ICON), true)),
        None => icons.then(|| rune::el().size(ICON, ICON)),
    };
    // Read after the name, and not as a part of it.
    let more = item.hint.clone();
    let mut content = rune::row()
        .w_full()
        .items_center()
        .gap(BETWEEN)
        .children(sign)
        .child(paint(
            rune::text(&*item.label)
                .font(type_scale::BODY_LARGE)
                .truncate()
                .grow(1.0),
            false,
        ))
        .children(item.hint.map(|hint| {
            paint(
                rune::text(hint)
                    .font(type_scale::LABEL_MEDIUM)
                    .nowrap()
                    .a11y_hidden(),
                true,
            )
        }));
    if item.disabled {
        content = content.opacity(state::DISABLED);
    }
    let mut line = rune::row()
        .key(key.to_owned())
        .w_full()
        .h(super::TARGET)
        .px(ENDS)
        .items_center()
        .radius(shape::inside(shape::LARGE, AROUND))
        .fill(match chosen {
            // `ItemSelectedDisabledContainerOpacity` of `StandardMenuTokens.kt`.
            Some((fill, _)) if item.disabled => fill.alpha(state::DISABLED),
            Some((fill, _)) => fill,
            None => Color::TRANSPARENT,
        })
        .role(if item.checked.is_some() {
            "menuitemradio"
        } else {
            "menuitem"
        })
        .label(item.label)
        .disabled(item.disabled)
        .focusable(true)
        .press_on_return()
        .focus_ring(RING[0], RING[1], ring)
        .child(content);
    if let Some(more) = more {
        line = line.description(more);
    }
    if let Some(checked) = item.checked {
        line = line.checked(checked).focus_selected(checked);
    }
    if item.disabled {
        return line;
    }
    line = line.hover_fill(hover).press_fill(pressed);
    match press {
        Some(press) => line.on_press(press),
        None => line,
    }
}
