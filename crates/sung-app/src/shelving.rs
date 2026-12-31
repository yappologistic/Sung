//! What Home shows and in which order, and what Sung opens on.

use std::sync::Arc;

use rune::{Anim, Color, Drag, El, HasPopup, Key, KeyEvent, Phase, Tx, col, row};
use sung_language::{mark, tr};
use sung_model::{Command, Setting, Source, StartPage};
use sung_theme::{Theme, metrics, motion, shape, space};
use sung_ui::{Button, Look, dialog, scrolls, switch};

use crate::App;
use crate::app::{Overlay, liked};
use crate::nav::{Destination, Page, Way};
use crate::parts::grip;
use crate::settings::{Entry, Group, choice, choice_over, entry};
use crate::sources::views;
use crate::welcome::starts;
use crate::words;

/// A shelf that is held by its grip.
#[derive(Clone, Debug, PartialEq)]
struct Held {
    title: Arc<str>,
    /// Its place when it was picked up.
    from: usize,
    /// How far under its place it is held.
    by: f32,
}

/// The dialog that arranges Home. It has an order of its own, so that a shelf is where it was put
/// before the engine has said so.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Shelving {
    /// The titles in the order they were put in here. Empty until one was moved.
    order: Vec<Arc<str>>,
    held: Option<Held>,
}

impl Shelving {
    /// All of these titles in that order. Any that came since are last.
    fn sorted(&self, mut titles: Vec<Arc<str>>) -> Vec<Arc<str>> {
        let place = |title: &Arc<str>| {
            let place = self.order.iter().position(|other| other == title);
            place.unwrap_or(usize::MAX)
        };
        titles.sort_by_key(place);
        titles
    }

    /// Holds a shelf that far under where it was picked up, and lets those it has passed by half
    /// take its place.
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "between the first shelf and the last, of which there are a handful"
    )]
    fn carry(&mut self, titles: Vec<Arc<str>>, title: &Arc<str>, moved: f32) {
        let mut titles = self.sorted(titles);
        let Some(at) = titles.iter().position(|other| other == title) else {
            self.held = None;
            return;
        };
        let held = self.held.take().filter(|held| held.title == *title);
        let from = held.map_or(at, |held| held.from);
        let last = titles.len() - 1;
        let (above, under) = (from as f32, last.saturating_sub(from) as f32);
        let moved = (moved / metrics::ROW_DENSE).clamp(-above, under);
        let to = (from as f32 + moved).round().max(0.0) as usize;
        let one = titles.remove(at);
        titles.insert(to.min(last), one);
        self.order = titles;
        self.held = Some(Held {
            title: Arc::clone(title),
            from,
            by: (from as f32 + moved - to as f32) * metrics::ROW_DENSE,
        });
    }
}

/// The dialog.
pub(crate) fn dialog_of(app: &App, shelving: &Shelving) -> El {
    let t = &app.theme();
    let titles = shelving.sorted(app.shelf_titles());
    let count = titles.len();
    let rows = titles.iter().enumerate();
    let rows = rows.map(|(at, title)| line_of(app, t, shelving, title, (at, count)));
    let most = (app.layout.get().height - metrics::DIALOG_REST).max(metrics::DIALOG_REST);
    let list = col()
        .key("shelving")
        // To the edges of the dialog, so that nothing is cut off beside them.
        .w(crate::tuning::room(app) + 2.0 * space::XL)
        .mx(-space::XL)
        .max_h(most)
        .child(
            col()
                .w_full()
                .role("list")
                .label(tr!("Shelves"))
                .focus_group()
                .children(rows),
        );
    let settings = &app.now.settings;
    let is_own = !settings.home_order.is_empty() || !settings.home_hidden.is_empty();
    let reset = Button::new(t, "reset", tr!("Reset"), Look::Text)
        .enabled(is_own)
        .build();
    let reset = if is_own {
        reset.on_press(|app: &mut App, tx: &mut Tx| {
            app.overlay = Some(Overlay::Shelving(Shelving::default()));
            app.send(Command::Set(Setting::HomeReset));
            tx.animated();
        })
    } else {
        reset
    };
    let done = Button::new(t, "done", tr!("Done"), Look::Text)
        .build()
        .autofocus()
        .on_press(|app: &mut App| app.overlay = None);
    dialog(
        t,
        "dialog",
        tr!("Arrange Home"),
        scrolls(list),
        vec![reset, done],
    )
    .modal(true, |app: &mut App| app.overlay = None)
}

fn line_of(
    app: &App,
    t: &Theme,
    shelving: &Shelving,
    title: &Arc<str>,
    (at, count): (usize, usize),
) -> El {
    let hidden = app.now.settings.home_hidden.contains(title);
    let held = shelving.held.as_ref().filter(|held| held.title == *title);
    let grip = {
        let title = Arc::clone(title);
        grip(t, &format!("shelf {title}"), words::shelf(&title)).on_drag(
            move |app: &mut App, drag: &mut Drag, tx: &mut Tx| {
                app.carry_shelf(&title, drag);
                // Rune applies what a drag changes at once, and here the others are to step aside.
                tx.animated();
            },
        )
    };
    // Exactly under the pointer while it is held.
    let moves = if held.is_some() {
        Anim::INSTANT
    } else {
        motion::DEFAULT_SPATIAL.into()
    };
    let (shown, moved) = (Arc::clone(title), Arc::clone(title));
    let shown = switch(
        t,
        &format!("shelf {title}"),
        words::shelf(title),
        None,
        !hidden,
    )
    .on_press(move |app: &mut App| {
        let set = Setting::HomeHidden(Arc::clone(&shown), !hidden);
        app.send(Command::Set(set));
    })
    .on_key(move |app: &mut App, key: &KeyEvent, tx: &mut Tx| {
        app.shelf_key(&moved, (at, count), key, tx)
    });
    // Held, it is lifted off the list like a song in the queue (`Row::lifted`).
    let (ground, corner, shade) = if held.is_some() {
        (t.surface_container_highest, shape::LARGE, 0.24)
    } else {
        (t.surface_container_high, shape::MEDIUM, 0.0)
    };
    let face = row()
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .pl(space::M - space::S)
        .center_y()
        .radius(corner)
        .shadow(4.0, 12.0, Color::BLACK.alpha(shade))
        .motion(motion::FAST_EFFECTS)
        .fill(ground)
        .child(grip)
        .child(
            // As high as the row it is in, where in Settings it is one itself.
            shown
                .grow(1.0)
                .min_w(0.0)
                .min_h(metrics::ROW_DENSE)
                .py(0.0)
                .pl(space::XS),
        );
    row()
        .key(format!("shelf row {title}"))
        .w_full()
        .h(metrics::ROW_DENSE)
        .px(space::S)
        .role("listitem")
        .child(face)
        .offset(0.0, held.map_or(0.0, |held| held.by))
        .frame_motion(moves)
        .offset_motion(moves)
        .paint_order(i16::from(held.is_some()))
}

/// The settings for it.
pub(crate) fn settings(app: &App) -> Group {
    let t = &app.theme();
    let arrange = Button::new(t, "arrange home", tr!("Arrange"), Look::Tonal)
        .build()
        .label(tr!("Arrange Home"))
        .has_popup(HasPopup::Dialog)
        .on_press(|app: &mut App| app.overlay = Some(Overlay::Shelving(Shelving::default())));
    let shelves = entry(t, mark!("Shelves"), None, arrange);
    // There is nothing to choose while Home is all there is.
    let start = has_start(app).then(|| start(app));
    Group {
        title: mark!("Home"),
        rows: start.into_iter().chain([shelves]).collect(),
    }
}

/// Whether there is more than one page to open on.
pub(crate) fn has_start(app: &App) -> bool {
    starts(app).len() > 1
}

/// Where Sung opens.
pub(crate) fn start(app: &App) -> Entry {
    let all = starts(app);
    let now = app.now.settings.start;
    let names: Vec<&str> = all.iter().map(|(_, name)| tr(name)).collect();
    let chosen = all.iter().position(|(page, _)| *page == now).unwrap_or(0);
    let pages: Vec<StartPage> = all.iter().map(|(page, _)| *page).collect();
    let to = move |i| Setting::Start(pages.get(i).copied().unwrap_or_default());
    if names.len() > 3 {
        // Beside the title four names of this length would be cut.
        choice_over(app, mark!("Start page"), &names, chosen, to)
    } else {
        choice(app, mark!("Start page"), &names, chosen, to)
    }
}

impl App {
    /// The titles of all shelves there are, those that are hidden too, in the order they have.
    fn shelf_titles(&self) -> Vec<Arc<str>> {
        let all = self.all_shelves();
        let order = self.shelf_order(&all);
        let titles = order.into_iter().filter_map(|(at, _)| all.get(at));
        titles.map(|shelf| Arc::clone(&shelf.title)).collect()
    }

    fn carry_shelf(&mut self, title: &Arc<str>, drag: &Drag) {
        let titles = self.shelf_titles();
        let Some(Overlay::Shelving(shelving)) = &mut self.overlay else {
            return;
        };
        let moved = if drag.cancelled() { 0.0 } else { drag.dy };
        shelving.carry(titles, title, moved);
        if drag.phase == Phase::Up {
            shelving.held = None;
            self.keep_order();
        }
    }

    /// Alt with an arrow moves a shelf.
    fn shelf_key(
        &mut self,
        title: &Arc<str>,
        (at, count): (usize, usize),
        key: &KeyEvent,
        tx: &mut Tx,
    ) -> bool {
        let by = match (&key.key, key.mods.alt) {
            (Key::Up, true) if at > 0 => -metrics::ROW_DENSE,
            (Key::Down, true) if at + 1 < count => metrics::ROW_DENSE,
            (Key::Up | Key::Down, true) => return true,
            _ => return false,
        };
        let titles = self.shelf_titles();
        if let Some(Overlay::Shelving(shelving)) = &mut self.overlay {
            shelving.carry(titles, title, by);
            shelving.held = None;
        }
        self.keep_order();
        tx.animated();
        tx.scroll_into_view(format!("shelf row {title}"));
        true
    }

    /// Asks the engine for the order in the dialog, if that is another one.
    fn keep_order(&self) {
        if let Some(Overlay::Shelving(shelving)) = &self.overlay {
            let titles = self.shelf_titles();
            let order = shelving.sorted(titles.clone());
            if order != titles {
                self.send(Command::Set(Setting::HomeOrder(order)));
            }
        }
    }

    /// Opens on the page that was chosen for the start, if it is there. The way back from it is
    /// the library.
    pub(crate) fn begin(&mut self) {
        let start = self.now.settings.start;
        let page = match start {
            StartPage::Home => None,
            StartPage::Liked => {
                (!self.now.library.liked.is_empty()).then(|| Page::Collection(liked()))
            }
            StartPage::Files | StartPage::Server => {
                let files = start == StartPage::Files;
                let mut sources = self.sources().into_iter();
                let source = sources.find(|source| match source {
                    Source::Local => files,
                    Source::Subsonic | Source::Jellyfin => !files,
                    _ => false,
                });
                source.and_then(|source| {
                    let (view, _) = *views(source).first()?;
                    Some(Page::Source { source, view })
                })
            }
        };
        if let Some(page) = page {
            self.nav.go(Destination::Library, false);
            self.nav.open(page, Way::default());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(names: &[&str]) -> Vec<Arc<str>> {
        names.iter().map(|name| Arc::from(*name)).collect()
    }

    /// The one that is held stays under the pointer, wherever the others are by then.
    #[test]
    fn a_held_shelf_is_where_the_pointer_is() {
        let all = titles(&["a", "b", "c", "d"]);
        let mut shelving = Shelving::default();
        for (moved, order, at) in [
            (0.0, ["a", "b", "c", "d"], 56.0),
            (27.0, ["a", "b", "c", "d"], 83.0),
            (30.0, ["a", "c", "b", "d"], 86.0),
            (110.0, ["a", "c", "d", "b"], 166.0),
            (1e6, ["a", "c", "d", "b"], 168.0),
            (-1e6, ["b", "a", "c", "d"], 0.0),
            (5.0, ["a", "b", "c", "d"], 61.0),
        ] {
            shelving.carry(all.clone(), &all[1], moved);
            assert_eq!(shelving.order, titles(&order), "{moved}");
            let place = shelving.order.iter().position(|title| *title == all[1]);
            #[expect(clippy::cast_precision_loss, reason = "four")]
            let stands = place.unwrap() as f32 * metrics::ROW_DENSE;
            let by = shelving.held.as_ref().unwrap().by;
            assert!((stands + by - at).abs() < 0.01, "{moved}: {stands} + {by}");
        }
    }

    #[test]
    fn a_shelf_that_comes_while_the_dialog_is_open_is_last_and_one_that_goes_is_let_go() {
        let mut shelving = Shelving::default();
        let all = titles(&["a", "b"]);
        shelving.carry(all.clone(), &all[1], -56.0);
        assert_eq!(
            shelving.sorted(titles(&["a", "new", "b"])),
            titles(&["b", "a", "new"])
        );
        shelving.carry(titles(&["a"]), &all[1], -56.0);
        assert_eq!(shelving.held, None);
    }
}
