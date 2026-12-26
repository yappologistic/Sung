//! What can be done with the words of a song: words of one's own, their timing, and finding a
//! line among them.

use std::sync::Arc;

use rune::{El, HasPopup, TextEdit, Tx, col, row};
use sung_model::{Command, Loadable, Lyrics, LyricsSource, Setting, Track};
use sung_theme::{Theme, metrics, space};
use sung_ui::{Button, Field, IconButton, Item, Look, Row, dialog, message, scrolls};

use crate::App;
use crate::app::{At, Overlay, Side};
use crate::files::{Purpose, choose};
use crate::menus;
use crate::overlays::Act;
use crate::settings::{Group, toggle};
use crate::sliders::{self, Slid};
use crate::tuning::{Tune, shift_words};

/// The button in the pane.
const MORE: &str = "lyrics more";
/// More than a line has.
const LONGEST: usize = 200;

/// The words, if there are some.
pub(crate) fn words(app: &App) -> Option<&Lyrics> {
    match &*app.now.lyrics {
        Loadable::Ready(Some(lyrics)) => Some(lyrics),
        _ => None,
    }
}

/// The button for them over the pane, while a song is on.
pub(crate) fn more(app: &App, t: &Theme) -> Option<El> {
    let track = Arc::clone(app.now.player.track.as_ref()?);
    let button = IconButton::new(t, MORE, &sung_assets::MORE, "More for the lyrics")
        .build()
        .has_popup(HasPopup::Menu)
        .on_press(move |app: &mut App| {
            app.overlay = Some(Overlay::Verses {
                track: Arc::clone(&track),
                at: At::Control(MORE.to_owned()),
            });
        });
    Some(button)
}

/// The line in the menu of the song that is on.
pub(crate) fn line(track: &Arc<Track>) -> (Item, Act) {
    let line = Item::new("menu lyrics", &sung_assets::LYRICS, "Lyrics").leads();
    (line, Act::Verses(Arc::clone(track)))
}

/// What there is to do with them.
pub(crate) fn lines(app: &App, track: &Arc<Track>) -> Vec<(Item, Act)> {
    let mut lines = Vec::new();
    let words = words(app);
    if let Some(words) = words {
        lines.push((
            Item::new("words find", &sung_assets::SEARCH, "Find a line"),
            Act::FindLine,
        ));
        let mut timing =
            Item::new("words timing", &sung_assets::TIMER, "Timing").enabled(words.timed());
        if words.shift != 0 {
            timing = timing.now(shift_words(seconds(words.shift)));
        }
        lines.push((timing, Act::Tune(Tune::Shift(Arc::clone(track)))));
    } else if !matches!(*app.now.lyrics, Loadable::Loading) {
        lines.push((
            Item::new("words again", &sung_assets::REFRESH, "Look again"),
            Act::Send(Command::RetryLyrics),
        ));
    }
    let file = Item::new("words file", &sung_assets::FOLDER, "Choose a file");
    let file = if words.is_some() { file.apart() } else { file };
    lines.push((file, Act::File(Purpose::Words(Arc::clone(track)))));
    if words.is_some_and(|words| words.source == LyricsSource::File || words.shift != 0) {
        lines.push((
            Item::new("words original", &sung_assets::UNDO, "Use the original"),
            Act::Send(Command::ForgetLyrics(track.id.clone())),
        ));
    }
    lines
}

/// By how many seconds words were moved.
pub(crate) fn seconds(shift: i32) -> f32 {
    #[expect(clippy::cast_precision_loss, reason = "at most ten thousand")]
    let shift = shift as f32;
    shift / 1000.0
}

/// What a page without words says, with what can be done about it.
pub(crate) fn none(app: &App, t: &Theme, title: &str) -> El {
    let again = Button::new(t, "lyrics again", "Look again", Look::Text)
        .build()
        .on_press(|app: &mut App| app.send(Command::RetryLyrics));
    let file = app.now.player.track.clone().map(|track| {
        Button::new(t, "lyrics file", "Choose a file", Look::Text)
            .build()
            .on_press(move |_: &mut App, tx: &mut Tx| {
                choose(Purpose::Words(Arc::clone(&track)), tx);
            })
    });
    let ways = row().gap(space::S).child(again).children(file);
    message(t, title, None, Some(ways))
}

/// The dialog that finds a line. Before anything is typed it lists them all.
pub(crate) fn find(app: &App, edit: &TextEdit) -> El {
    let t = &app.theme();
    let words = words(app);
    let found = words.map_or_else(Vec::new, |words| found(words, &edit.text));
    let field = Field::new(t, "find line", edit, "Words")
        .glyph(&sung_assets::SEARCH)
        .found(found.len(), "line")
        .build(|input| {
            input
                .autofocus()
                .max_len(LONGEST)
                .on_edit_opt(|app: &mut App| match &mut app.overlay {
                    Some(Overlay::FindLine(edit)) => Some(&mut **edit),
                    _ => None,
                })
                .on_submit(App::first_found)
        });
    let rows = found.iter().filter_map(|at| {
        let at = *at;
        let line = words?.lines.get(at)?;
        let row = Row::new(t, format!("found {at}"), &*line.text).dense();
        let to = move |app: &mut App, tx: &mut Tx| app.go_to_line(at, tx);
        Some(row.build().on_press(to))
    });
    // As high whatever is found, so that the field stays where it is typed in.
    let most = (app.layout.get().height * 0.5).round();
    let most = most.min(6.0 * metrics::ROW_DENSE);
    let inside = if found.is_empty() {
        let none = message(t, "No line has these words", None, None);
        col().w_full().h_full().center().child(none)
    } else {
        col()
            .w_full()
            .role("list")
            .label("Lines")
            .focus_group()
            .children(rows)
    };
    let list = col()
        .key("found lines")
        .mx(-space::XL)
        .self_stretch()
        .h(most)
        .child(inside);
    let body = col()
        .w_full()
        .gap(space::M)
        .child(field)
        .child(scrolls(list));
    let close = Button::new(t, "cancel", "Cancel", Look::Text)
        .build()
        .on_press(|app: &mut App| app.overlay = None);
    dialog(t, "dialog", "Find a line", body, vec![close])
        .modal(true, |app: &mut App| app.overlay = None)
}

/// The lines for what was typed.
fn found(words: &Lyrics, typed: &str) -> Vec<usize> {
    if typed.trim().is_empty() {
        let lines = words.lines.iter().enumerate();
        let said = lines.filter(|(_, line)| !line.text.trim().is_empty());
        said.map(|(at, _)| at).collect()
    } else {
        words.find(typed)
    }
}

/// The settings for them.
pub(crate) fn settings(app: &App, room: f32) -> Group {
    let now = &app.now.settings;
    let rows = vec![
        toggle(
            app,
            "Find lyrics online",
            Some("Asks lrclib.net when a song brings none"),
            now.online_lyrics,
            Setting::OnlineLyrics,
        ),
        sliders::row_of(app, Slid::LyricsSize, room),
        toggle(
            app,
            "Hide lines that were sung",
            None,
            now.lyrics_hide_sung,
            Setting::LyricsHideSung,
        ),
        toggle(
            app,
            "Poster style",
            None,
            now.lyrics_poster,
            Setting::LyricsPoster,
        ),
    ];
    Group {
        title: "Lyrics",
        rows,
    }
}

impl App {
    /// Says what can be done with the words, in place of the menu it was asked for in.
    pub(crate) fn verses_menu(&mut self, track: Arc<Track>, from: Option<Overlay>) {
        let at = menus::instead_of(from);
        self.overlay = Some(Overlay::Verses { track, at });
    }

    /// Goes to the first line that has the words that were typed. An empty field has none.
    fn first_found(&mut self, tx: &mut Tx) {
        let typed = match &self.overlay {
            Some(Overlay::FindLine(edit)) => edit.text.clone(),
            _ => return,
        };
        let first = words(self).and_then(|words| words.find(&typed).first().copied());
        if let Some(line) = first {
            self.go_to_line(line, tx);
        }
    }

    /// Plays from a line. If nobody knows when it is sung, shows it.
    fn go_to_line(&mut self, line: usize, tx: &mut Tx) {
        self.overlay = None;
        if !self.lyrics_shown() {
            self.toggle_side(Side::Lyrics, tx);
        }
        let start = words(self).and_then(|words| words.lines.get(line)?.start);
        self.read_at = None;
        if let Some(start) = start {
            self.seek_to(start, tx);
        }
        tx.scroll_center(crate::lyrics::key(line, self.full.is_some()));
    }
}
