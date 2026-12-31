//! The font of the interface: Sung's own, or any family that is installed.
//!
//! What is chosen stands before Sung's own in the list the toolkit is given, so letters it does not
//! have, and a font that is gone, come from there.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

use rune::text::installed_families;
use rune::{El, HasPopup, TextEdit, Tx, col, el, icon};
use sung_assets::{CHECK, FONT_FAMILY};
use sung_language::{mark, tr, trn};
use sung_model::{Command, Setting, fold};
use sung_theme::{metrics, space};
use sung_ui::{Button, Field, Look, Row, dialog, message, scrolls};

use crate::App;
use crate::app::Overlay;
use crate::parts::mark;
use crate::settings::{Entry, entry};

/// What the setting is called.
pub(crate) const NAME: &str = mark!("Font");
/// The button in Settings.
const BUTTON: &str = "set Font";
/// What numbers in columns and codes are set in.
pub(crate) const MONO: &str = "ui-monospace";
/// The longest that is searched for.
const LONGEST: usize = 100;
/// How many families are in sight at once.
const ROWS: f32 = 7.0;

/// The families for the toolkit, the first one it has a letter in is taken.
pub(crate) fn families(font: Option<&str>) -> String {
    font.map_or_else(
        || FONT_FAMILY.to_owned(),
        |font| format!("\"{font}\", \"{FONT_FAMILY}\""),
    )
}

/// The font in use, and the ones there are.
#[derive(Debug, Default)]
pub(crate) struct Lettering {
    /// What the windows were told last.
    told: Option<Arc<str>>,
    /// Every family that has the letters of this interface, once somebody asked.
    all: Option<Arc<[Arc<str>]>>,
    /// They on their way: a computer may have a thousand, and each is looked into.
    coming: Option<Receiver<Arc<[Arc<str>]>>>,
}

/// Every family somebody can read Sung in. Fonts for signs or for one other script have no "a".
fn readable() -> Arc<[Arc<str>]> {
    let families = installed_families().iter();
    let families = families.filter(|family| family.maps('a') == Some(true));
    let names = families.map(rune::text::InstalledFamily::name);
    names
        .filter(|name| *name != FONT_FAMILY)
        .map(Arc::from)
        .collect()
}

/// The row in Settings.
pub(crate) fn row_of(app: &App) -> Entry {
    let font = app.now.settings.font.as_deref().unwrap_or(FONT_FAMILY);
    let choose = Button::new(&app.theme(), BUTTON, tr!("Choose"), Look::Tonal)
        .build()
        .has_popup(HasPopup::Dialog)
        .on_press(App::choose_font);
    entry(&app.theme(), NAME, Some(font), choose)
}

/// The families with what was typed in their names. The first is Sung's own.
fn found(all: &[Arc<str>], typed: &str) -> Vec<Option<Arc<str>>> {
    let typed = fold(typed);
    let has = |name: &str| fold(name).contains(typed.trim());
    let own = has(FONT_FAMILY).then_some(None);
    let others = all.iter().filter(|name| has(name)).cloned().map(Some);
    own.into_iter().chain(others).collect()
}

/// The dialog that lists them, each in its own letters.
pub(crate) fn dialog_of(app: &App, edit: &TextEdit) -> El {
    let t = &app.theme();
    let all = app.lettering.all.as_deref();
    let found: Arc<[Option<Arc<str>>]> = found(all.unwrap_or_default(), &edit.text).into();
    let count = found.len();
    let field = Field::new(t, "find font", edit, tr!("Find a font"))
        .glyph(&sung_assets::SEARCH)
        .found(
            count,
            tr!("No fonts"),
            trn!(count, "1 font", "{count} fonts"),
        )
        .build(|input| {
            input
                .autofocus()
                .max_len(LONGEST)
                .on_edit_opt(|app: &mut App| match &mut app.overlay {
                    Some(Overlay::Fonts(edit)) => Some(&mut **edit),
                    _ => None,
                })
        });
    let most = (app.layout.get().height * 0.5).round();
    let most = most.min(ROWS * metrics::ROW_DENSE);
    let inside = if count == 0 {
        let words = if all.is_some() {
            tr!("No font has this name")
        } else {
            tr!("Looking for fonts")
        };
        col()
            .w_full()
            .h_full()
            .center()
            .child(message(t, words, None, None))
    } else {
        let version = mark(found.iter());
        let (keys, labels) = (Arc::clone(&found), Arc::clone(&found));
        let name = |font: Option<&Option<Arc<str>>>| match font {
            Some(Some(font)) => font.to_string(),
            _ => FONT_FAMILY.to_owned(),
        };
        col()
            .key("fonts")
            .w_full()
            .role("list")
            .label(tr!("Fonts"))
            .focus_group()
            .focus_group_memory(true)
            .growth(rune::GrowthSpec::default())
            .virtual_rows(
                count,
                metrics::ROW_DENSE,
                move |_: &App, at: usize| format!("font {}", name(keys.get(at))).into(),
                move |app: &App, at: usize| {
                    found
                        .get(at)
                        .map_or_else(el, |font| line_of(app, font.as_ref()))
                },
            )
            .virtual_rows_version(version)
            .virtual_row_labels(move |_: &App, at: usize| name(labels.get(at)).into())
    };
    let list = col()
        .key("found fonts")
        .mx(-space::XL)
        .self_stretch()
        .h(most)
        .child(inside);
    let body = col()
        .w_full()
        .gap(space::M)
        .child(field)
        .child(scrolls(list));
    let done = Button::new(t, "done", tr!("Done"), Look::Text)
        .build()
        .on_press(|app: &mut App| app.overlay = None);
    dialog(t, "dialog", tr(NAME), body, vec![done]).modal(true, |app: &mut App| app.overlay = None)
}

fn line_of(app: &App, font: Option<&Arc<str>>) -> El {
    let t = &app.theme();
    let name = font.map_or(FONT_FAMILY, |font| &**font);
    let used = app.now.settings.font.as_ref() == font;
    let font = font.cloned();
    let mut line = Row::new(t, format!("font {name}"), name)
        .dense()
        .set_in(name)
        .chosen(used);
    if used {
        let check = icon(CHECK.at(metrics::GLYPH), metrics::GLYPH);
        line = line.ending(check.color(t.on_surface));
    }
    line.build()
        .on_press(move |app: &mut App| app.send(Command::Set(Setting::Font(font.clone()))))
}

impl App {
    /// Opens the list, and has the families looked up if nobody did before.
    fn choose_font(&mut self) {
        self.overlay = Some(Overlay::Fonts(Box::default()));
        if self.lettering.all.is_none() {
            self.lettering.all = self.engine.fonts();
        }
        if self.lettering.all.is_some() || self.lettering.coming.is_some() {
            return;
        }
        let (give, take) = channel();
        let waker = self.bell().waker();
        let looking = std::thread::Builder::new().name("fonts".into());
        let looking = looking.spawn(move || {
            // The window may be gone.
            let _ = give.send(readable());
            waker();
        });
        self.lettering.coming = looking.is_ok().then_some(take);
    }

    /// Notes what the window begins with.
    pub(crate) fn begin_lettering(&mut self) -> String {
        self.lettering.told.clone_from(&self.now.settings.font);
        families(self.now.settings.font.as_deref())
    }

    /// Sets every window in the font that is chosen, and takes the list once it is there. Returns
    /// whether that changes anything.
    pub(crate) fn follow_font(&mut self, tx: &mut Tx) -> bool {
        let lettering = &mut self.lettering;
        let coming = lettering.coming.as_ref();
        let came = coming.and_then(|coming| coming.try_recv().ok());
        let mut changed = came.is_some();
        if came.is_some() {
            (lettering.all, lettering.coming) = (came, None);
        }
        let font = &self.now.settings.font;
        if lettering.told != *font {
            lettering.told.clone_from(font);
            tx.set_font_families(families(font.as_deref()), MONO);
            changed = true;
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_font_is_found_by_any_part_of_its_name() {
        let all: Vec<Arc<str>> = ["Alte Schrift", "DejaVu Sans", "Übung"]
            .map(Arc::from)
            .into();
        let names = |typed: &str| -> Vec<Option<String>> {
            let found = found(&all, typed).into_iter();
            found
                .map(|name| name.map(|name| name.to_string()))
                .collect()
        };
        assert_eq!(names("").len(), 4);
        assert_eq!(names(" SANS "), [None, Some("DejaVu Sans".into())]);
        assert_eq!(names("ubung"), [Some("Übung".into())]);
        assert_eq!(names("nowhere"), Vec::<Option<String>>::new());
    }

    #[test]
    fn letters_a_font_does_not_have_come_from_our_own() {
        assert_eq!(families(None), FONT_FAMILY);
        assert_eq!(families(Some("A, B")), "\"A, B\", \"Google Sans Flex\"");
    }
}
