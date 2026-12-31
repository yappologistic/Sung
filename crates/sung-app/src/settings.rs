//! Settings: one page. The choices there are fit on it, so it has no categories. Who knows the
//! name of one, or what is written on it, finds it by that.

use rune::{El, Key, KeyEvent, TextEdit, Tx, col, el};
use sung_assets::{CLOSE, SEARCH};
use sung_model::{Command, Quality, Setting, Staged, fold, has_words};
use sung_theme::{Theme, metrics, motion, space};
use sung_ui::{Button, Field, IconButton, Look, group, message, segmented, switch, switch_decided};

use crate::App;
use crate::files;
use crate::level;
use crate::nav::Page;
use crate::parts::{page as frame, page_key};
use crate::search::put;
use crate::sections;
use crate::shelving;
use crate::sizing;
use crate::sliders::{self, Slid};
use crate::tuning;
use crate::verses;
use crate::wishes::DECIDED;

/// The button that opens the field to find a setting.
pub(crate) const FIND: &str = "find setting";
/// The field.
const FIELD: &str = "setting words";

/// One setting on the page, and what it can be found by.
pub(crate) struct Entry {
    /// All that is written on it.
    words: String,
    pub(crate) el: El,
}

impl Entry {
    /// One that is drawn as `el`.
    pub(crate) fn new(title: &str, detail: Option<&str>, el: El) -> Self {
        Self {
            words: format!("{title} {}", detail.unwrap_or_default()),
            el,
        }
    }

    /// It is found by the names of its choices too.
    pub(crate) fn with(mut self, names: &[&str]) -> Self {
        for name in names {
            self.words.push(' ');
            self.words.push_str(name);
        }
        self
    }
}

/// A row with its control at the end.
pub(crate) fn entry(t: &Theme, title: &str, detail: Option<&str>, control: El) -> Entry {
    let el = sung_ui::setting(t, title, detail, Some(control));
    Entry::new(title, detail, el.key(row_key(title)))
}

/// A row with its control under its name.
pub(crate) fn entry_over(t: &Theme, title: &str, detail: Option<&str>, control: El) -> Entry {
    let el = sung_ui::setting_over(t, title, detail, control);
    Entry::new(title, detail, el.key(row_key(title)))
}

/// Each row is itself among fewer rows, so that nothing in one becomes part of the next.
pub(crate) fn row_key(title: &str) -> String {
    format!("row {title}")
}

/// Settings that belong together.
pub(crate) struct Group {
    pub(crate) title: &'static str,
    pub(crate) rows: Vec<Entry>,
}

/// All there is on the page.
fn groups(app: &App, room: f32) -> [Group; 8] {
    [
        appearance(app, room),
        shelving::settings(app),
        playback(app, room),
        verses::settings(app, room),
        crate::sources::settings(app),
        library(app),
        crate::keeping::settings(app),
        crate::storage::settings(app),
    ]
}

/// Whether the window can let the desktop show through. Windows and macOS would do it in ways of
/// their own, which nobody has tried.
pub(crate) const CAN_BE_CLEAR: bool = cfg!(target_os = "linux");

/// The names of all settings, for quick actions. The page has more to it than names, so they are
/// told here once more, and a test holds the two together.
pub(crate) fn titles(app: &App) -> Vec<&'static str> {
    use crate::connect::Kind;
    let mut all = vec![
        "Theme",
        sizing::NAME,
        "Colour",
        "Liquid glass",
        "Compact rows",
        "High contrast",
        "Reduce motion",
        crate::lifting::NAME,
        "Moving covers",
        "Album covers for music videos",
        "Stage",
        "Backdrop",
        "Open filling the screen",
        "Glow behind the cover",
        "Wave follows the music",
        "Songs fly to their place",
        "Bold text",
        "Always show the focus",
        "Weather",
        "Mini player",
    ];
    all.extend(CAN_BE_CLEAR.then_some(sliders::TRANSPARENCY));
    let moves = app.now.settings.moving_covers;
    all.extend(moves.then_some(crate::stage::MINI_MOVES));
    let pictured = app.now.settings.stage.backdrop == sung_model::Backdrop::Picture;
    all.extend(pictured.then_some("Backdrop darkness"));
    if app.now.settings.stage.backdrop.is_of_cover() {
        all.extend(["Backdrop colours", "Behind every page"]);
    }
    all.extend(shelving::has_start(app).then_some("Start page"));
    all.extend([
        "Shelves",
        "Quality",
        "Even loudness",
        "Sound",
        "Crossfade",
        "Blend by ear",
        "Keep playing",
        "Speed",
        "Volume step",
        "Fade out before sleep",
        "Pause when the output disconnects",
        "Resume long recordings",
        "Announce songs",
        "Private listening",
        "Find lyrics online",
        "Text size",
        "Hide lines that were sung",
        "Poster style",
    ]);
    all.extend(verses::LOOKS);
    all.extend(["Music folders"]);
    all.extend([Kind::Server, Kind::Cider, Kind::Listens].map(Kind::title));
    all.extend(["YouTube cookies", "Export library", "Import library"]);
    let old = app.now.library.importable.is_some();
    all.extend(old.then_some("Copy from the old Sung"));
    all.extend(crate::taste::TITLES);
    all.extend(crate::earlier::TITLES);
    all.extend(crate::keeping::TITLES);
    if app.engine.has_discord() {
        all.push(crate::keeping::DISCORD);
    }
    all.extend([
        "Keep songs for playing offline",
        "Kept songs",
        "Pictures",
        "Played lately",
    ]);
    all
}

/// The page.
pub(crate) fn page(app: &App) -> El {
    let t = &app.theme();
    let layout = app.layout.get();
    let margin = layout.class.margin();
    let beside = sections::room(app);
    let room = (layout.main.width - 2.0 * margin - beside).min(metrics::SETTINGS_MAX);
    let words = app.seeking.as_ref().map(|edit| fold(&edit.text));
    let words = words.unwrap_or_default();
    let mut count = 0;
    let groups: Vec<El> = groups(app, room)
        .into_iter()
        .filter_map(|Group { title, mut rows }| {
            // The name of a group finds all that is in it.
            rows.retain(|row| has_words(&fold(&format!("{title} {}", row.words)), &words));
            count += rows.len();
            let rows: Vec<El> = rows.into_iter().map(|row| row.el).collect();
            (!rows.is_empty())
                .then(|| sections::followed(app, title, group(t, title, rows).key(title)))
        })
        .collect();
    let none = (count == 0)
        .then(|| message(t, "No settings with these words", None, None).py(space::HUGE));
    let content = col()
        .w_full()
        .pl(margin + beside)
        .pr(margin)
        .pt(space::S)
        .gap(space::XXL)
        .items_center()
        .children(app.seeking.as_ref().map(|edit| field(t, edit, count)))
        .children(groups)
        .children(none);
    el().w_full()
        .h_full()
        .child(frame(app, content))
        .children(sections::list(app))
}

/// The field to find a setting, over the `count` it found.
fn field(t: &Theme, edit: &TextEdit, count: usize) -> El {
    let close = IconButton::new(t, "stop seeking", &CLOSE, "Close")
        .build()
        .on_press(|app: &mut App, tx: &mut Tx| {
            app.stop_seeking(tx);
        });
    let field = Field::new(t, FIELD, edit, "Find a setting")
        .glyph(&SEARCH)
        .trailing(Some(close))
        .found(count, "setting")
        .build(|input| {
            input
                .on_edit_opt(|app: &mut App| app.seeking.as_mut())
                // By itself a field only lets go of the keyboard.
                .on_key_preview(|app: &mut App, key: &KeyEvent, tx: &mut Tx| {
                    key.key == Key::Escape && app.stop_seeking(tx)
                })
        });
    el().key("seek row")
        .w_full()
        .max_w(metrics::SETTINGS_MAX)
        .child(field)
        .transition(motion::through())
}

impl App {
    /// Opens the field to find a setting, or closes it with what was typed.
    pub(crate) fn toggle_seeking(&mut self, tx: &mut Tx) {
        if !self.stop_seeking(tx) {
            self.seek_setting("", tx);
        }
    }

    /// Shows the settings with these words, from wherever.
    pub(crate) fn seek_setting(&mut self, words: &str, tx: &mut Tx) {
        if *self.nav.page() != Page::Settings {
            self.open(Page::Settings, tx);
        }
        let mut edit = TextEdit::default();
        put(&mut edit, words, true);
        self.seeking = Some(edit);
        self.full = None;
        // The field is the first thing on the page.
        tx.scroll_to_instant(page_key(self.nav.number()), 0.0, 0.0);
        tx.focus_when_shown(FIELD, false);
    }

    /// Closes the field, and all settings are there again. Returns whether it was open.
    pub(crate) fn stop_seeking(&mut self, tx: &mut Tx) -> bool {
        let open = self.seeking.take().is_some();
        if open {
            tx.focus_when_shown(FIND, tx.by_keys());
        }
        open
    }

    /// The field is gone with the page. Returns whether that changes anything.
    pub(crate) fn follow_seeking(&mut self) -> bool {
        *self.nav.page() != Page::Settings && self.seeking.take().is_some()
    }
}

/// A switch that sends the setting it stands for.
pub(crate) fn toggle(
    app: &App,
    title: &str,
    detail: Option<&str>,
    on: bool,
    to: fn(bool) -> Setting,
) -> Entry {
    let switch = switch(&app.theme(), &format!("set {title}"), title, detail, on)
        .on_press(move |app: &mut App| app.send(Command::Set(to(!on))));
    Entry::new(title, detail, switch)
}

/// The same of what the desktop may ask for. While it does it holds, whatever is chosen here.
fn toggle_under(app: &App, title: &str, wished: bool, on: bool, to: fn(bool) -> Setting) -> Entry {
    if !wished {
        return toggle(app, title, None, on, to);
    }
    let key = format!("set {title}");
    let switch = switch_decided(&app.theme(), &key, title, DECIDED, true);
    Entry::new(title, Some(DECIDED), switch)
}

/// The same with its choices always under its name: there are too many to stand beside it.
pub(crate) fn choice_over(
    app: &App,
    title: &str,
    names: &[&str],
    chosen: usize,
    to: impl Fn(usize) -> Setting + Clone + 'static,
) -> Entry {
    let buttons = buttons(app, title, names, chosen, to);
    entry_over(&app.theme(), title, None, buttons).with(names)
}

fn buttons(
    app: &App,
    title: &str,
    names: &[&str],
    chosen: usize,
    to: impl Fn(usize) -> Setting + Clone + 'static,
) -> El {
    let t = &app.theme();
    let key = format!("set {title}");
    segmented(t, &key, title, names, chosen, |el, i| {
        let to = to.clone();
        el.on_press(move |app: &mut App| app.send(Command::Set(to(i))))
    })
}

/// A setting with a few choices, under its name where there is no room beside it.
pub(crate) fn choice(
    app: &App,
    title: &str,
    names: &[&str],
    chosen: usize,
    to: impl Fn(usize) -> Setting + Clone + 'static,
) -> Entry {
    if app.layout.get().compact() {
        return choice_over(app, title, names, chosen, to);
    }
    let t = &app.theme();
    let buttons = buttons(app, title, names, chosen, to);
    // Four share the room of three, or the title beside them would have none.
    #[expect(clippy::cast_precision_loss, reason = "two or three")]
    let width = metrics::FACES * names.len().min(3) as f32;
    entry(t, title, None, buttons.w(width)).with(names)
}

fn appearance(app: &App, room: f32) -> Group {
    let now = &app.now.settings;
    let wishes = app.wishes.get();
    let mut rows = vec![
        crate::themes::row_of(app, room),
        sizing::row_of(app),
        crate::colour::setting(app),
        level::row_of(app, room),
    ];
    rows.extend(CAN_BE_CLEAR.then(|| sliders::row_of(app, Slid::Transparency, room)));
    rows.extend([
        toggle(app, "Compact rows", None, now.compact, Setting::Compact),
        toggle_under(
            app,
            "High contrast",
            wishes.more_contrast,
            now.high_contrast,
            Setting::HighContrast,
        ),
        toggle(app, "Bold text", None, now.stage.bold_text, |on| {
            Setting::Stage(Staged::BoldText(on))
        }),
        toggle(
            app,
            "Always show the focus",
            Some("Also after a click, on what was clicked"),
            now.stage.focus_ring,
            |on| Setting::Stage(Staged::FocusRing(on)),
        ),
        toggle_under(
            app,
            "Reduce motion",
            wishes.less_motion,
            now.reduce_motion,
            Setting::ReduceMotion,
        ),
        crate::lifting::setting(app),
        toggle(
            app,
            "Moving covers",
            Some("From a file beside the music, or from Apple Music"),
            now.moving_covers,
            Setting::MovingCovers,
        ),
        toggle(
            app,
            "Album covers for music videos",
            Some("Looked up at Apple Music"),
            now.album_covers,
            Setting::AlbumCovers,
        ),
    ]);
    rows.extend(crate::stage::rows(app, room));
    Group {
        title: "Appearance",
        rows,
    }
}

fn playback(app: &App, room: f32) -> Group {
    let now = &app.now.settings;
    let mut rows = vec![
        choice(
            app,
            "Quality",
            &["Best", "Data saver"],
            usize::from(now.quality == Quality::Saver),
            |i| {
                Setting::Quality(if i == 1 {
                    Quality::Saver
                } else {
                    Quality::Best
                })
            },
        ),
        toggle(
            app,
            "Even loudness",
            Some("Quiet and loud songs play about equally loud"),
            now.even_loudness,
            Setting::EvenLoudness,
        ),
        crate::sounds::row_of(app),
        sliders::row_of(app, Slid::Crossfade, room),
        crate::sounds::by_ear(app),
        toggle(
            app,
            "Keep playing",
            Some("Similar songs follow when the queue ends"),
            now.autoplay,
            Setting::Autoplay,
        ),
    ];
    rows.extend(tuning::rows(app));
    rows.push(toggle(
        app,
        "Resume long recordings",
        Some("Those of 20 minutes or more go on where they stopped"),
        now.resume_long,
        Setting::ResumeLong,
    ));
    rows.push(toggle(
        app,
        "Announce songs",
        Some("The system shows each song as it begins"),
        now.notifications,
        Setting::Notifications,
    ));
    rows.push(crate::renewing::row_of(app));
    rows.push(private(app));
    Group {
        title: "Playback",
        rows,
    }
}

/// Whether anything is remembered of what is played. No setting: it ends with the application.
fn private(app: &App) -> Entry {
    let on = app.now.player.private;
    let title = "Private listening";
    let detail = Some("No history, statistics or reports until Sung closes");
    let switch = switch(&app.theme(), "set Private listening", title, detail, on)
        .on_press(move |app: &mut App| app.send(Command::Private(!on)));
    Entry::new(title, detail, switch)
}

/// The library in a file, and the old one while there is one that was not copied.
fn library(app: &App) -> Group {
    let rows = files::rows(app).into_iter().chain(old_library(app));
    let rows = rows.chain(crate::earlier::rows(app));
    let rows = rows.chain(crate::taste::settings(app));
    Group {
        title: "Library",
        rows: rows.collect(),
    }
}

/// The old library, while there is one that was not copied.
pub(crate) fn old_library(app: &App) -> Option<Entry> {
    let t = &app.theme();
    let path = app.now.library.importable.clone()?;
    let copy = Button::new(t, "settings import", "Copy", Look::Tonal)
        .build()
        .on_press(move |app: &mut App| app.send(Command::ImportOld(path.to_path_buf())));
    let detail = Some("Likes, playlists and history");
    Some(entry(t, "Copy from the old Sung", detail, copy))
}
