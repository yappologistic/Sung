//! What can be done with the words of a song: words of one's own, their timing, and finding a
//! line among them.

use std::sync::Arc;

use rune::{El, HasPopup, TextEdit, Tx, col, row};
use sung_language::{mark, tr, trn};
use sung_model::{
    Command, Find, LightUp, LineSpace, Loadable, LyricLine, Lyrics, LyricsSource, Setting, Track,
};
use sung_theme::{Theme, metrics, space};
use sung_ui::{Button, Field, IconButton, Item, Look, Row, dialog, message, scrolls};

use crate::App;
use crate::app::{At, Overlay, Side};
use crate::files::{Purpose, choose};
use crate::marking;
use crate::menus;
use crate::overlays::Act;
use crate::settings::{Group, choice, toggle};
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
    let button = IconButton::new(t, MORE, &sung_assets::MORE, tr!("More for the lyrics"))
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
    let line = Item::new("menu lyrics", &sung_assets::LYRICS, tr!("Lyrics")).leads();
    (line, Act::Verses(Arc::clone(track)))
}

/// What there is to do with them.
pub(crate) fn lines(app: &App, track: &Arc<Track>) -> Vec<(Item, Act)> {
    let mut lines = Vec::new();
    let words = words(app).filter(|words| !words.lines.is_empty());
    if let Some(words) = words {
        lines.push((
            Item::new("words find", &sung_assets::SEARCH, tr!("Find a line")),
            Act::FindLine,
        ));
        let mut timing =
            Item::new("words timing", &sung_assets::TIMER, tr!("Timing")).enabled(words.timed());
        if words.shift != 0 {
            timing = timing.now(shift_words(seconds(words.shift)));
        }
        lines.push((timing, Act::Tune(Tune::Shift(Arc::clone(track)))));
    } else if !matches!(*app.now.lyrics, Loadable::Loading) && !is_silenced(app) {
        lines.push((
            Item::new("words again", &sung_assets::REFRESH, tr!("Look again")),
            Act::Send(Command::RetryLyrics),
        ));
    }
    lines.push(crate::sounds::singer_line(app, track));
    if let Some(words) = words {
        lines.push((
            Item::new("words copy", &sung_assets::COPY, tr!("Copy all lyrics")),
            Act::Copy(marking::all(words)),
        ));
    }
    let mut others = Vec::new();
    if app.now.settings.online_lyrics {
        let other = Item::new("words others", &sung_assets::LYRICS, tr!("Other lyrics"));
        others.push((other, Act::Others(Arc::clone(track))));
    }
    let file = Item::new("words file", &sung_assets::FOLDER, tr!("Choose a file"));
    others.push((file, Act::File(Purpose::Words(Arc::clone(track)))));
    if !is_silenced(app) {
        others.push((
            Item::new(
                "words none",
                &sung_assets::CLOSE,
                tr!("No lyrics for this song"),
            ),
            Act::Send(Command::TakeLyrics(Arc::clone(track), "".into())),
        ));
    }
    if let (Some((item, _)), Some(_)) = (others.first_mut(), words) {
        *item = item.clone().apart();
    }
    lines.extend(others);
    if is_chosen(app) {
        lines.push((
            Item::new(
                "words original",
                &sung_assets::UNDO,
                tr!("Use the original"),
            ),
            Act::Send(Command::ForgetLyrics(track.id.clone())),
        ));
    }
    lines
}

/// Whether the person wants no words for this song.
fn is_silenced(app: &App) -> bool {
    words(app).is_some_and(|words| words.source == LyricsSource::Nobody)
}

/// Whether the person chose something else than what there would be by itself.
fn is_chosen(app: &App) -> bool {
    let own = [
        LyricsSource::File,
        LyricsSource::Chosen,
        LyricsSource::Nobody,
    ];
    words(app).is_some_and(|words| own.contains(&words.source) || words.shift != 0)
}

/// By how many seconds words were moved.
pub(crate) fn seconds(shift: i32) -> f32 {
    #[expect(clippy::cast_precision_loss, reason = "at most ten thousand")]
    let shift = shift as f32;
    shift / 1000.0
}

/// What the page says for a song that is to have no words, with the way back.
pub(crate) fn silenced(app: &App, t: &Theme) -> El {
    let back = app.now.player.track.clone().map(|track| {
        Button::new(t, "lyrics original", tr!("Use the original"), Look::Text)
            .build()
            .on_press(move |app: &mut App| app.send(Command::ForgetLyrics(track.id.clone())))
    });
    message(t, tr!("You chose no lyrics for this song"), None, back)
}

/// What a page without words says, with what can be done about it.
pub(crate) fn none(app: &App, t: &Theme, title: &str) -> El {
    let again = Button::new(t, "lyrics again", tr!("Look again"), Look::Text)
        .build()
        .on_press(|app: &mut App| app.send(Command::RetryLyrics));
    let file = app.now.player.track.clone().map(|track| {
        Button::new(t, "lyrics file", tr!("Choose a file"), Look::Text)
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
    let field = Field::new(t, "find line", edit, tr!("Words"))
        .glyph(&sung_assets::SEARCH)
        .found(
            found.len(),
            tr!("No lines"),
            trn!(found.len(), "1 line", "{count} lines"),
        )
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
        let none = message(t, tr!("No line has these words"), None, None);
        col().w_full().h_full().center().child(none)
    } else {
        col()
            .w_full()
            .role("list")
            .label(tr!("Lines"))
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
    let close = Button::new(t, "cancel", tr!("Cancel"), Look::Text)
        .build()
        .on_press(|app: &mut App| app.overlay = None);
    dialog(t, "dialog", tr!("Find a line"), body, vec![close])
        .modal(true, |app: &mut App| app.overlay = None)
}

/// Whether two sets of words have the same lines, whatever the times of their words are.
pub(crate) fn are_same(
    one: &Arc<Loadable<Option<Lyrics>>>,
    other: &Arc<Loadable<Option<Lyrics>>>,
) -> bool {
    let place = |line: &LyricLine| (Arc::clone(&line.text), line.start);
    Arc::ptr_eq(one, other)
        || match (&**one, &**other) {
            (Loadable::Ready(Some(one)), Loadable::Ready(Some(other))) => one
                .lines
                .iter()
                .map(place)
                .eq(other.lines.iter().map(place)),
            _ => false,
        }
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

/// The names of the settings for how the lines look, for whoever searches for one.
pub(crate) const LOOKS: [&str; 10] = [
    mark!("Light up"),
    mark!("Centre the lines"),
    mark!("Fade lines that are far"),
    mark!("Times beside the pointer"),
    mark!("Latin letters underneath"),
    mark!("Second voices underneath"),
    mark!("Lines follow one another"),
    mark!("Light on the sung line"),
    mark!("The sung word rises"),
    mark!("Space between lines"),
];

/// The settings for them.
pub(crate) fn settings(app: &App, room: f32) -> Group {
    let now = &app.now.settings;
    let looks = &now.finds.looks;
    let rows = vec![
        toggle(
            app,
            mark!("Find lyrics online"),
            Some(tr!(
                "Asks lrclib.net for lyrics and for the time of each word"
            )),
            now.online_lyrics,
            Setting::OnlineLyrics,
        ),
        sliders::row_of(app, Slid::LyricsSize, room),
        toggle(
            app,
            mark!("Hide lines that were sung"),
            None,
            now.lyrics_hide_sung,
            Setting::LyricsHideSung,
        ),
        toggle(
            app,
            mark!("Poster style"),
            None,
            now.lyrics_poster,
            Setting::LyricsPoster,
        ),
        choice(
            app,
            mark!("Light up"),
            &[tr!("Each letter"), tr!("Each word"), tr!("Whole line")],
            LightUp::ALL
                .iter()
                .position(|lit| *lit == looks.light_up)
                .unwrap_or(0),
            |at| {
                Setting::Finds(Find::LightUp(
                    LightUp::ALL.get(at).copied().unwrap_or_default(),
                ))
            },
        ),
        toggle(app, mark!("Centre the lines"), None, looks.centred, |on| {
            Setting::Finds(Find::Centred(on))
        }),
        toggle(
            app,
            mark!("Fade lines that are far"),
            None,
            looks.fade,
            |on| Setting::Finds(Find::Fade(on)),
        ),
        toggle(
            app,
            mark!("Times beside the pointer"),
            None,
            looks.times,
            |on| Setting::Finds(Find::Times(on)),
        ),
        toggle(
            app,
            mark!("Latin letters underneath"),
            Some(tr!("For Korean, Russian, Greek and Japanese without kanji")),
            looks.latin,
            |on| Setting::Finds(Find::Latin(on)),
        ),
        toggle(
            app,
            mark!("Second voices underneath"),
            Some(tr!("The words in round brackets, a size smaller")),
            looks.voices,
            |on| Setting::Finds(Find::Voices(on)),
        ),
        toggle(
            app,
            mark!("Lines follow one another"),
            None,
            looks.follow,
            |on| Setting::Finds(Find::Follow(on)),
        ),
        toggle(
            app,
            mark!("Light on the sung line"),
            None,
            looks.light,
            |on| Setting::Finds(Find::Light(on)),
        ),
        toggle(
            app,
            mark!("The sung word rises"),
            Some(tr!("Where words have times of their own")),
            looks.rise,
            |on| Setting::Finds(Find::Rise(on)),
        ),
        choice(
            app,
            mark!("Space between lines"),
            &[tr!("Normal"), tr!("Wide"), tr!("Wider")],
            LineSpace::ALL
                .iter()
                .position(|space| *space == looks.space)
                .unwrap_or(0),
            |at| {
                Setting::Finds(Find::Space(
                    LineSpace::ALL.get(at).copied().unwrap_or_default(),
                ))
            },
        ),
    ];
    Group {
        title: mark!("Lyrics"),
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
        self.in_words.leave();
        if let Some(start) = start {
            self.seek_to(start, tx);
        }
        tx.scroll_center(crate::lyrics::key(line, self.full.is_some()));
    }
}
