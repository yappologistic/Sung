//! The words of the song, following it when they carry times.

use rune::{Color, El, ScrollPos, ScrollSource, TextStyle, Tx, col, row, text};
use sung_model::{Loadable, Lyrics, LyricsSource};
use sung_theme::{Theme, metrics, motion, shape, space, state, type_scale};
use sung_ui::{line, loading, ring};

use crate::App;
use crate::moving::Again;
use crate::parts::Room;
use crate::verses;

/// The key of a line, on the now playing page if `full`, which slides over a pane that may show
/// the same words.
pub(crate) fn key(line: usize, full: bool) -> String {
    let page = if full { "page " } else { "" };
    format!("{page}lyric {line}")
}

/// The key of what scrolls them.
pub(crate) fn scroll_key(full: bool) -> &'static str {
    if full { "page lyrics" } else { "lyrics" }
}

/// The pane beside the page.
pub(crate) fn pane(app: &App) -> El {
    let t = &app.theme();
    col()
        .w_full()
        .h_full()
        .child(crate::queue::bar(t, "Lyrics", verses::more(app, t)))
        .child(content(app, t, false, Room::default()))
}

/// The words. `large` is for the now playing page, `room` what they leave free for glass.
pub(crate) fn content(app: &App, t: &Theme, large: bool, room: Room) -> El {
    let middle = |child: El| {
        col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .center()
            .pt(room.top)
            .pb(room.bottom)
            .child(child)
    };
    match &*app.now.lyrics {
        Loadable::Loading => middle(loading(t)),
        Loadable::Ready(None) => middle(verses::none(app, t, "No lyrics for this song")),
        Loadable::Failed(problem) => {
            middle(verses::none(app, t, &crate::words::page_problem(problem).0))
        }
        Loadable::Ready(Some(lyrics)) => words(app, t, lyrics, large, room),
    }
}

/// The size in Settings at which a line is as large as [`type_scale`] has it.
pub(crate) const USUAL: f32 = 25.0;

/// The looks a word can have in the poster style: heavy, wide and round, light and narrow, slanted,
/// and narrow and round. A poster mixes the weights, widths and corners of one typeface
/// (design.google, "Google Sans Flex"). Each is a face of its own that is kept once it was drawn,
/// so there are only these.
const LOOKS: [(f32, &str); 4] = [
    (850.0, "'wdth' 120, 'ROND' 100"),
    (300.0, "'wdth' 70"),
    (650.0, "'wdth' 95, 'slnt' -10"),
    (450.0, "'wdth' 55, 'ROND' 100"),
];

/// How the lines are set. Every line is as bold as the one being sung. If only that one were,
/// lines would change their width and wrap anew as the song goes on.
fn style(size: u8, large: bool) -> TextStyle {
    let usual = if large {
        type_scale::LYRIC
    } else {
        type_scale::LYRIC_SMALL
    };
    let share = f32::from(size) / USUAL;
    TextStyle {
        size: usual.size * share,
        line_height: (usual.line_height * share).round(),
        ..usual
    }
}

/// A line set like a poster: each word in a look of its own. A line has the same looks wherever it
/// comes back.
fn poster(line: &str, style: TextStyle, ink: Color) -> El {
    let begin = line.chars().fold(0_usize, |sum, letter| {
        sum.wrapping_mul(31).wrapping_add(letter as usize) % 997
    });
    let words = line
        .split_whitespace()
        .zip(LOOKS.iter().cycle().skip(begin % LOOKS.len()));
    row()
        .flex_wrap()
        .grow(1.0)
        .min_w(0.0)
        .children(words.map(|(word, (weight, axes))| {
            let look = TextStyle {
                weight: *weight,
                ..style
            };
            text(word)
                .font(look.variations(axes))
                .color(ink)
                .motion(motion::DEFAULT_EFFECTS)
                // About as wide as a space is in this typeface.
                .mr((style.size * 0.25).round())
        }))
}

/// Whether nothing is sung for a while after a line, before the next one. Lyrics that write such
/// a pause down have a line of its own for it.
fn pauses_after(lyrics: &Lyrics, at: usize) -> bool {
    let sung = |at: usize| {
        let line = lyrics.lines.get(at);
        line.filter(|line| !line.text.trim().is_empty())
    };
    let Some(end) = sung(at).and_then(|line| line.end) else {
        return false;
    };
    sung(at + 1).is_some() && lyrics.line_at(end) == Some(at) && lyrics.gap_at(end).is_some()
}

fn words(app: &App, t: &Theme, lyrics: &Lyrics, large: bool, room: Room) -> El {
    let timed = lyrics.timed();
    let settings = &app.now.settings;
    let style = style(settings.lyrics_size, large);
    let inside = |el: El| {
        el.w_full()
            .px(space::S)
            .py(if large { space::S } else { space::XS })
    };
    // Where nothing is sung stand dots, and while that lasts the seconds that are left.
    let dots = |now: bool| {
        let left = app.silence.filter(|_| now);
        let words = left.map_or_else(
            || "\u{2022} \u{2022} \u{2022}".to_owned(),
            |left| left.to_string(),
        );
        let ink = if now {
            t.on_surface
        } else {
            t.on_surface_variant
        };
        text(words)
            .font(type_scale::tabular(style))
            .color(ink)
            .motion(motion::DEFAULT_EFFECTS)
    };
    let lines = lyrics.lines.iter().enumerate().flat_map(|(i, words)| {
        let now = app.line == Some(i);
        // Lines that were sung keep their place: without it all others would jump.
        let gone =
            settings.lyrics_hide_sung && !app.reading && app.line.is_some_and(|line| i < line);
        let ink = if now || !timed {
            t.on_surface
        } else {
            t.on_surface_variant
        };
        let quiet = words.text.trim().is_empty();
        let words_el = if quiet {
            dots(now).grow(1.0)
        } else if settings.lyrics_poster {
            poster(&words.text, style, ink)
        } else {
            text(&*words.text)
                .font(style)
                .color(ink)
                .motion(motion::DEFAULT_EFFECTS)
                .wrap()
                .grow(1.0)
                .min_w(0.0)
        };
        let place = inside(row())
            .key(key(i, large))
            .min_h(metrics::TARGET)
            .center_y()
            .radius(shape::MEDIUM)
            .role("listitem")
            .label(if quiet {
                "Pause in the singing"
            } else {
                &*words.text
            })
            .child(words_el);
        let hidden = |el: El| {
            el.opacity(if gone { 0.0 } else { 1.0 })
                .motion(motion::DEFAULT_EFFECTS)
        };
        let place = match words.start {
            Some(_) if gone => place.a11y_hidden(),
            Some(start) => ring(
                t,
                place
                    .focusable(true)
                    .hover_fill(state::hover(t.on_surface))
                    .press_fill(state::press(t.on_surface))
                    .on_press(move |app: &mut App, tx: &mut Tx| {
                        // Another line comes to lie where this one was.
                        app.guard(Again::Nothing, tx);
                        app.seek_to(start, tx);
                    }),
            ),
            None => place,
        };
        let pause = pauses_after(lyrics, i).then(|| {
            let pause = inside(row()).key(format!("{} pause", key(i, large)));
            let now = now && app.silence.is_some();
            hidden(pause.child(dots(now)).a11y_hidden())
        });
        [Some(hidden(place)), pause]
    });
    let from = match lyrics.source {
        LyricsSource::File => "From a file",
        LyricsSource::Server => "From your server",
        LyricsSource::YouTube => "From YouTube Music",
        LyricsSource::Lrclib => "From lrclib.net",
    };
    // Half a page above and below lets the first and the last line stand in the middle.
    let height = app.layout.get().height;
    let own = if timed {
        ((height * 0.35).round() - room.top).max(space::M)
    } else {
        space::M
    };
    // The seconds before the first words stand right over them, in that room.
    let before = app
        .silence
        .filter(|_| timed && app.line.is_none() && own >= metrics::TARGET);
    let before = before.map(|_| inside(row()).a11y_hidden().child(dots(true)));
    let list = col()
        .w_full()
        .max_w(metrics::LYRICS_MAX)
        .px(space::S)
        .pb(own)
        .role("list")
        .label("Lyrics")
        .focus_group()
        .child(col().w_full().h(own).justify_end().children(before))
        .children(lines.flatten())
        .child(
            line(from, type_scale::BODY_SMALL, t.on_surface_variant)
                .px(space::S)
                .py(space::L),
        );
    room.around(scroll_key(large), list).on_scroll_offset_state(
        |app: &mut App, at: ScrollPos, tx: &mut Tx| {
            // Scrolled by hand: leave the words where they were put for a while.
            if at.source == ScrollSource::Direct {
                app.read_at = Some(std::time::Instant::now());
            }
            tx.live_only();
        },
    )
}
