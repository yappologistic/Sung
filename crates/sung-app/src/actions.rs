//! Quick actions: one field that finds whatever the application can do, and does it.
//!
//! The keyboard stays in the field. The arrows move a mark through what was found, and Enter does
//! what is marked, so a person types two letters and is done.

use rune::{El, Key, KeyEvent, TextEdit, Tx, col, icon};
use sung_assets::{
    HEART, HISTORY, HOME, LIBRARY, LYRICS, MINI, MOON, NEXT, PAUSE, PLAY, PREVIOUS, QUEUE, SEARCH,
    SETTINGS, SPEAKER,
};
use sung_language::{tr, trn};
use sung_model::{Command, Edit, Shortcut, Source, Status, fold, has_words};
use sung_theme::{metrics, space, type_scale};
use sung_ui::{Button, Field, Item, Look, Row, dialog, line, message, scrolls};

use crate::App;
use crate::app::{Face, Overlay, Side, liked};
use crate::nav::{Destination, Page};
use crate::overlays::{Act, library_lines, output_lines};
use crate::parts::id_key;
use crate::settings;
use crate::sizing;
use crate::sources;
use crate::taste;

/// How many are listed at most. Whoever has more playlists types another letter.
const MOST: usize = 100;

/// The rows that are in sight at once.
const SEEN: f32 = 7.0;

/// The field, and what is marked under it.
#[derive(Debug, Default)]
pub(crate) struct Acting {
    /// What is typed.
    pub edit: TextEdit,
    /// The words the mark was set for, and its place. Other words put it back to the first.
    marked: (String, usize),
    /// What had the keyboard before, for the way back from a page that is opened here.
    before: Option<String>,
}

impl Acting {
    /// An empty one, opened while `focus` had the keyboard.
    pub(crate) fn over(focus: Option<&str>) -> Self {
        Self {
            before: focus.map(str::to_owned),
            ..Self::default()
        }
    }

    /// What has the keyboard when it is closed.
    pub(crate) fn over_what(&self) -> Option<&str> {
        self.before.as_deref()
    }

    /// What had the keyboard before it.
    pub(crate) fn before(self) -> Option<String> {
        self.before
    }

    fn mark(&self) -> usize {
        let (words, at) = &self.marked;
        if *words == self.edit.text { *at } else { 0 }
    }
}

/// Everything there is to do now, the most used first.
fn all(app: &App) -> Vec<(Item, Act)> {
    let line = |key: &str, glyph, words: &str, keys: &str, act| {
        let item = Item::new(format!("act {key}"), glyph, words);
        (
            if keys.is_empty() {
                item
            } else {
                item.now(keys)
            },
            act,
        )
    };
    let told = |shortcut| app.now.settings.desk.keys.told(shortcut);
    let mut all = Vec::new();
    let player = &app.now.player;
    if player.track.is_none() && app.now.library.has_music() {
        // The bar with its button comes with the song.
        all.push(line(
            "play",
            &PLAY,
            tr!("Play"),
            &told(Shortcut::PlayPause),
            Act::Send(Command::Toggle),
        ));
    }
    if let Some(track) = &player.track {
        let plays = matches!(player.status, Status::Playing | Status::Loading);
        let (glyph, words) = if plays {
            (&PAUSE, tr!("Pause"))
        } else {
            (&PLAY, tr!("Play"))
        };
        let on = app.now.likes(&track.id);
        let like = if on {
            tr!("Remove from liked")
        } else {
            tr!("Add to liked")
        };
        let edit = Command::Edit(Edit::Like(std::sync::Arc::clone(track), !on));
        all.extend([
            line(
                "play",
                glyph,
                words,
                &told(Shortcut::PlayPause),
                Act::Send(Command::Toggle),
            ),
            line(
                "next",
                &NEXT,
                tr!("Next song"),
                &told(Shortcut::Next),
                Act::Send(Command::Next),
            ),
            line(
                "previous",
                &PREVIOUS,
                tr!("Previous song"),
                &told(Shortcut::Previous),
                Act::Send(Command::Previous),
            ),
            line("like", &HEART, like, &told(Shortcut::Like), Act::Send(edit)),
            line(
                "full",
                &sung_assets::EXPAND,
                tr!("Now playing"),
                &told(Shortcut::NowPlaying),
                Act::Full(Face::Cover),
            ),
        ]);
    }
    let go = |key: &str, glyph, to: Destination, keys: &str| {
        line(key, glyph, tr(to.name()), keys, Act::Go(to))
    };
    all.extend([
        go("home", &HOME, Destination::Home, &told(Shortcut::Home)),
        go(
            "search",
            &SEARCH,
            Destination::Search,
            &told(Shortcut::Search),
        ),
        go(
            "library",
            &LIBRARY,
            Destination::Library,
            &told(Shortcut::Library),
        ),
        go(
            "discover",
            &sung_assets::DISCOVER,
            Destination::Discover,
            &told(Shortcut::Discover),
        ),
        line(
            "liked",
            &HEART,
            tr!("Liked songs"),
            "",
            Act::Open(Page::Collection(liked())),
        ),
        line(
            "queue",
            &QUEUE,
            tr!("Queue"),
            &told(Shortcut::Queue),
            Act::Show(Side::Queue),
        ),
        line(
            "lyrics",
            &LYRICS,
            tr!("Lyrics"),
            &told(Shortcut::Lyrics),
            Act::Show(Side::Lyrics),
        ),
        line(
            "mini",
            &MINI,
            tr!("Mini player"),
            &told(Shortcut::MiniPlayer),
            Act::Mini,
        ),
        line(
            "settings",
            &SETTINGS,
            tr!("Settings"),
            &told(Shortcut::Settings),
            Act::Open(Page::Settings),
        ),
        line(
            "keys",
            &HISTORY,
            tr!("Keys"),
            &told(Shortcut::Keys),
            Act::Keys,
        ),
    ]);
    all.extend(crate::inside::action(app));
    all.extend(taste::actions(app));
    all.push(line(
        "sleep",
        &MOON,
        tr!("Sleep timer: minutes or a time of day"),
        "",
        Act::Rest,
    ));
    all.extend(sizing::actions());
    all.extend(crate::sounds::actions());
    all.extend(crate::stage::actions(app));
    all.extend(library_lines(app));
    all.extend(sources::lines(app, Source::Local));
    let devices = output_lines(app);
    if devices.len() > 2 {
        all.extend(devices.into_iter().map(|(item, act)| {
            let words = tr!("Output: {device}", device = item.label);
            (Item::new(item.key, &SPEAKER, words), act)
        }));
    }
    let playlists = app.now.library.playlists.iter();
    all.extend(playlists.map(|playlist| {
        let key = format!("act {}", id_key(&playlist.id));
        let item = Item::new(key, &QUEUE, &*playlist.title).now(tr!("Playlist"));
        (item, Act::Open(Page::Collection(playlist.id.clone())))
    }));
    all.extend(settings::titles(app).into_iter().map(|title| {
        let item = Item::new(format!("act set {title}"), &SETTINGS, tr(title)).now(tr!("Settings"));
        (item, Act::Setting(title))
    }));
    all.retain(|(item, _)| item.enabled && !item.leads);
    all
}

/// Those that have all the words, first those that begin with them. A setting is found by its English
/// name as well, which is what most of what is written about Sung has.
fn found(app: &App, words: &str) -> Vec<(Item, Act)> {
    let words = fold(words);
    let mut found: Vec<_> = all(app)
        .into_iter()
        .map(|line| (fold(&line.0.label), line))
        .filter(|(title, (_, act))| {
            let english = matches!(act, Act::Setting(name) if has_words(&fold(name), &words));
            english || has_words(title, &words)
        })
        .collect();
    found.sort_by_key(|(title, _)| !title.starts_with(&words));
    found.truncate(MOST);
    found.into_iter().map(|(_, line)| line).collect()
}

/// The dialog.
pub(crate) fn draw(app: &App, acting: &Acting) -> El {
    let t = &app.theme();
    let found = found(app, &acting.edit.text);
    let mark = acting.mark().min(found.len().saturating_sub(1));
    let marked = found.get(mark).map(|(item, _)| item.key.clone());
    let field = Field::new(t, "find action", &acting.edit, tr!("Action or playlist"))
        .glyph(&SEARCH)
        .found(
            found.len(),
            tr!("No actions"),
            trn!(found.len(), "1 action", "{count} actions"),
        )
        .build(|input| {
            input
                .autofocus()
                .active_descendant(marked.unwrap_or_default())
                .on_edit_opt(|app: &mut App| match &mut app.overlay {
                    Some(Overlay::Actions(acting)) => Some(&mut acting.edit),
                    _ => None,
                })
                .on_key_preview(|app: &mut App, key: &KeyEvent, tx: &mut Tx| {
                    app.mark_action(&key.key, tx)
                })
                .on_submit(App::do_marked)
        });
    let narrow = app.layout.get().width < metrics::GRIP_BESIDE_TIME;
    let rows = found.iter().enumerate().map(|(i, (item, act))| {
        let glyph = item.glyph.unwrap_or(&SETTINGS);
        let mut row = Row::new(t, &*item.key, &*item.label)
            .dense()
            .asking(i == mark)
            .leading(icon(glyph.at(metrics::GLYPH), metrics::GLYPH).color(t.on_surface_variant));
        let mut spoken = item.label.clone();
        if let Some(keys) = &item.now {
            // On the mark the quiet ink would be too pale to read in the dark (3.3:1).
            let ink = if i == mark {
                t.on_surface
            } else {
                t.on_surface_variant
            };
            // On a narrow window it would cut the name of a setting, which the glyph tells as well.
            if !(narrow && matches!(act, Act::Setting(_))) {
                row = row.ending(line(keys, type_scale::LABEL_MEDIUM, ink));
            }
            spoken = format!("{spoken}, {keys}");
        }
        let act = act.clone();
        row.build()
            .role("option")
            .label(spoken)
            .a11y_selected(i == mark)
            .on_press(move |app: &mut App, tx: &mut Tx| app.act(act.clone(), tx))
            .focusable(false)
    });
    // As high whatever is found, so that the field stays where it is typed in.
    let most = (app.layout.get().height * 0.5).round();
    let inside = if found.is_empty() {
        let none = message(t, tr!("Nothing has these words"), None, None);
        col().w_full().h_full().center().child(none)
    } else {
        col()
            .w_full()
            .role("listbox")
            .label(tr!("Actions"))
            .children(rows)
    };
    let list = col()
        .key("found actions")
        .mx(-space::XL)
        .self_stretch()
        .h(most.min(SEEN * metrics::ROW_DENSE))
        .child(inside);
    let body = col()
        .w_full()
        .gap(space::M)
        .child(field)
        .child(scrolls(list));
    let close = Button::new(t, "cancel", tr!("Cancel"), Look::Text)
        .build()
        .on_press(|app: &mut App| app.overlay = None);
    dialog(t, "dialog", tr!("Quick actions"), body, vec![close])
        .modal(true, |app: &mut App| app.overlay = None)
}

impl App {
    /// Moves the mark. Returns whether the key was one for that.
    fn mark_action(&mut self, key: &Key, tx: &mut Tx) -> bool {
        let Some(Overlay::Actions(acting)) = &self.overlay else {
            return false;
        };
        let found = found(self, &acting.edit.text);
        let last = found.len().saturating_sub(1);
        let at = acting.mark().min(last);
        let at = match key {
            Key::Down => (at + 1).min(last),
            Key::Up => at.saturating_sub(1),
            _ => return false,
        };
        if let Some((item, _)) = found.get(at) {
            tx.scroll_into_view(&*item.key);
        }
        if let Some(Overlay::Actions(acting)) = &mut self.overlay {
            acting.marked = (acting.edit.text.clone(), at);
        }
        true
    }

    /// Does what is marked. With nothing found there is nothing to do.
    fn do_marked(&mut self, tx: &mut Tx) {
        let Some(Overlay::Actions(acting)) = &self.overlay else {
            return;
        };
        let mut found = found(self, &acting.edit.text);
        let at = acting.mark().min(found.len().saturating_sub(1));
        if at < found.len() {
            let (_, act) = found.swap_remove(at);
            self.act(act, tx);
        }
    }
}
