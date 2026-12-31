//! The words of the song, following it when they carry times.

use rune::{
    Align, Color, El, PointerPress, ScrollPos, ScrollSource, Span, TextStyle, Tx, col, row, text,
};
use sung_language::tr;
use sung_model::{LineSpace, Loadable, Lyrics, LyricsSource};
use sung_theme::{Theme, metrics, motion, shape, space, state, type_scale};
use sung_ui::{line, loading, ring};

use crate::App;
use crate::app::{At, Overlay};
use crate::finds::Asks;
use crate::moving::Again;
use crate::parts::Room;
use crate::rising;
use crate::sweep::{self, Piece, Place, Setting, Voice, Which};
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
        .child(crate::queue::bar(t, tr!("Lyrics"), verses::more(app, t)))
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
        Loadable::Ready(None) => middle(verses::none(app, t, tr!("No lyrics for this song"))),
        Loadable::Failed(problem) => {
            middle(verses::none(app, t, &crate::words::page_problem(problem).0))
        }
        Loadable::Ready(Some(lyrics)) if lyrics.source == LyricsSource::Nobody => {
            middle(verses::silenced(app, t))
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

/// So many lines on either side of the sung one can be in sight in a window this high, with a few
/// to spare for those the list goes on by.
fn in_sight(height: f32, style: TextStyle) -> usize {
    const SPARE: usize = 4;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a window is never less than nothing and lines are never that many"
    )]
    let half = (height * 0.5 / style.line_height.max(1.0)).ceil() as usize;
    half + SPARE
}

/// About as wide as a space is in this typeface.
fn space_of(style: TextStyle) -> f32 {
    (style.size * 0.25).round()
}

/// The words of a line that is set like a poster: each has a look of its own. A line has the same
/// looks wherever it comes back.
fn looks_of(line: &str, style: TextStyle) -> impl Iterator<Item = Piece> {
    let begin = line.chars().fold(0_usize, |sum, letter| {
        sum.wrapping_mul(31).wrapping_add(letter as usize) % 997
    });
    let looks = LOOKS.iter().cycle().skip(begin % LOOKS.len());
    line.split_whitespace()
        .zip(looks)
        .map(move |(word, (weight, axes))| {
            // Where the word stands in the line.
            let from = word.as_ptr().addr() - line.as_ptr().addr();
            let look = TextStyle {
                weight: *weight,
                ..style
            };
            Piece {
                bytes: from..from + word.len(),
                style: look.variations(axes),
                gap: space_of(style),
            }
        })
}

/// Such a line. What was sung of it so far, in bytes, has the first ink and the rest the second,
/// and each word goes from one to the other as `turns` has it. `lifted` gets each word with its
/// place in the line.
fn poster(
    line: &str,
    style: TextStyle,
    sung: usize,
    [lit, quiet]: [Color; 2],
    turns: impl Fn(El) -> El,
    lifted: impl Fn(usize, El) -> El,
) -> El {
    let words = looks_of(line, style).enumerate().map(|(at, piece)| {
        let word = text(line.get(piece.bytes.clone()).unwrap_or_default())
            .font(piece.style)
            .color(if piece.bytes.start < sung { lit } else { quiet })
            .mr(piece.gap);
        lifted(at, turns(word))
    });
    row().flex_wrap().children(words)
}

/// How the Latin letters under a line are set: a step smaller, as those that explain a title are.
fn latin_style(above: TextStyle) -> TextStyle {
    const SHARE: f32 = 0.6;
    TextStyle {
        size: (above.size * SHARE).max(type_scale::BODY_SMALL.size),
        line_height: (above.line_height * SHARE)
            .max(type_scale::BODY_SMALL.line_height)
            .round(),
        ..type_scale::BODY_LARGE
    }
}

/// How the words of a second voice are set: a step smaller than the main ones and not bold, which
/// is what makes them quieter. Their ink is the same, or small letters would be too faint.
fn second_style(above: TextStyle) -> TextStyle {
    const SHARE: f32 = 0.72;
    TextStyle {
        size: (above.size * SHARE).max(type_scale::BODY_MEDIUM.size),
        line_height: (above.line_height * SHARE)
            .max(type_scale::BODY_MEDIUM.line_height)
            .round(),
        weight: type_scale::BODY_LARGE.weight,
        ..above
    }
}

/// Bold text is large from 14 pt on (WCAG 2.2, 1.4.3).
const LARGE: f32 = 14.0 * 4.0 / 3.0;

/// How much of the words of a line is seen by how far it is from the one being sung, if the person
/// wants that. With high contrast every line is whole.
fn faint(app: &App, t: &Theme, line: usize, style: TextStyle) -> f32 {
    const STEP: f32 = 0.05;
    // Large text has to stand out from the ground at 3 to 1, and smaller text at 4.5 to 1, which
    // leaves nothing to fade (WCAG 2.2, 1.4.3).
    const LEAST: f32 = 0.8;
    let fades = app.now.settings.finds.looks.fade && !t.high_contrast && style.size >= LARGE;
    let sung = app.line.filter(|_| fades);
    let away = sung.map_or(0, |sung| sung.abs_diff(line).saturating_sub(1).min(8));
    #[expect(clippy::cast_precision_loss, reason = "at most eight")]
    let away = away as f32;
    (1.0 - away * STEP).max(LEAST)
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
    let looks = &settings.finds.looks;
    let lights_words = app.lights_words();
    let style = style(settings.lyrics_size, large);
    let inside = |el: El| {
        el.w_full()
            .px(space::S)
            .py(if large { space::S } else { space::XS })
    };
    // Where nothing is sung stand dots, and while that lasts the seconds that are left.
    let align = if looks.centred {
        Align::Center
    } else {
        Align::Start
    };
    let seen = in_sight(app.layout.get().height, style);
    let beneath = latin_style(style);
    let behind = second_style(style);
    let doubled = lyrics.lines.iter().any(|line| {
        let voices = looks.voices.then(|| line.voices(0)).flatten();
        line.latin.is_some() || voices.is_some_and(|said| !said.main.0.is_empty())
    });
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
            .align(align)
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
        let marked = app.marked.is_some_and(|marked| marked.lines().contains(&i));
        let ink = if marked {
            t.on_secondary_container
        } else {
            ink
        };
        // Light runs through the line that is sung. It takes the ink from the words that are not
        // sung yet, so they have the one of the others from the first picture on.
        let swept = now && !marked && app.is_swept(i);
        let turns = |words: El| {
            if swept {
                words
            } else {
                words.motion(motion::DEFAULT_EFFECTS)
            }
        };
        // What is not sung yet of it, where words are lit one after the other.
        let sung = if now && lights_words {
            words.sung(app.beat)
        } else {
            words.text.len()
        };
        let quiet = words.text.trim().is_empty();
        let faint = if app.reading {
            1.0
        } else {
            faint(app, t, i, style)
        };
        // The ink is that of what was sung, so that the first word lights up and the whole line
        // goes out as other lines do.
        let set = |words: &str, sung: usize, style: TextStyle| {
            // Nobody sings the same words in another language.
            let sung = if swept {
                sweep::sung(words).len()
            } else {
                sung
            };
            let still = Span::new(sung, words.len()).color(t.on_surface_variant);
            turns(text(words).font(style).color(ink))
                .spans(if sung < words.len() {
                    vec![still]
                } else {
                    Vec::new()
                })
                .align(align)
                .wrap()
        };
        // Lines out of sight stay in one piece: each word more is one more to look at in every frame.
        let near = app.line.unwrap_or(0).abs_diff(i) <= seen;
        let apart = looks.rise && near && !words.beats.is_empty();
        // The same word by word, where one of them may lift. `first` is the place of the first one.
        let part = |words: &str, sung: usize, style: TextStyle, first: usize| {
            let Some(pieces) = apart.then(|| rising::pieces(words)).flatten() else {
                return set(words, sung, style);
            };
            let pieces = pieces.into_iter().enumerate();
            let line = row()
                .flex_wrap()
                .children(pieces.map(|(at, (piece, spaced))| {
                    let word = words.get(piece.clone()).unwrap_or_default();
                    let sung = sung.saturating_sub(piece.start).min(word.len());
                    let word = set(word, sung, style).max_w_full();
                    let word = word.mr(if spaced { space_of(style) } else { 0.0 });
                    app.lifted(i, first + at, word)
                }));
            if looks.centred {
                line.justify_center()
            } else {
                line
            }
        };
        let voices = looks.voices.then(|| words.voices(sung)).flatten();
        let second = voices.as_ref().map(|said| &said.second);
        let (said, sung) = voices
            .as_ref()
            .map_or((&*words.text, sung), |said| (&*said.main.0, said.main.1));
        // The words as they are set, with the light on its way through them.
        let light = |said: &str, style: TextStyle, voice: Voice, el: El| {
            if !swept || said.trim().is_empty() {
                return el;
            }
            let which = Which {
                place: Place::List { full: large },
                line: i,
                voice: voices.is_some().then_some(voice),
            };
            let piece = |(bytes, spaced)| Piece {
                bytes,
                style,
                gap: if spaced { space_of(style) } else { 0.0 },
            };
            let pieces = if settings.lyrics_poster && voice == Voice::Main {
                Some(looks_of(said, style).collect())
            } else {
                let pieces = apart.then(|| rising::pieces(said)).flatten();
                pieces.map(|pieces| pieces.into_iter().map(piece).collect())
            };
            let whole = Setting::whole(said, style, looks.centred);
            let setting = match pieces {
                Some(pieces) => Setting { pieces, ..whole },
                None => whole,
            };
            app.swept(which, said, setting, [ink, t.on_surface_variant], el)
        };
        let main = if quiet {
            Some(dots(now))
        } else if said.is_empty() {
            None
        } else if settings.lyrics_poster {
            let inks = [ink, t.on_surface_variant];
            let lifted = |at, word| app.lifted(i, at, word);
            let poster = poster(said, style, sung, inks, turns, lifted);
            Some(if looks.centred {
                poster.justify_center()
            } else {
                poster
            })
        } else {
            Some(part(said, sung, style, 0))
        };
        let main = main.map(|main| light(said, style, Voice::Main, turns(main.opacity(faint))));
        let second = second.map(|(words, sung)| {
            let first = if apart {
                rising::parts(said, settings.lyrics_poster).len()
            } else {
                0
            };
            let words_el = part(words, *sung, behind, first);
            light(words, behind, Voice::Second, words_el)
        });
        let latin = words.latin.as_ref().map(|latin| {
            text(&**latin)
                .font(beneath)
                .color(if marked { ink } else { t.on_surface_variant })
                .align(align)
                .wrap()
                .a11y_hidden()
        });
        let under: Vec<El> = second.into_iter().chain(latin).collect();
        let words_el = match main {
            Some(main) if under.is_empty() => main.grow(1.0).min_w(0.0),
            main => {
                let all = main.into_iter().chain(under);
                let both = col().grow(1.0).min_w(0.0);
                both.children(all.map(El::w_full))
            }
        };
        let words_el = if app.shines() {
            let line = (!quiet && !marked).then_some(i);
            let lit =
                row()
                    .grow(1.0)
                    .min_w(0.0)
                    .child(app.lit(line, style.size >= LARGE, words_el));
            if looks.centred {
                lit.justify_center()
            } else {
                lit
            }
        } else {
            words_el
        };
        let time = words.start.filter(|_| looks.times).map(|start| {
            line(
                crate::words::time(start),
                type_scale::tabular(type_scale::BODY_SMALL),
                if marked { ink } else { t.on_surface_variant },
            )
            .a11y_hidden()
        });
        // As much room on the other side, or the middle would not be that of the page.
        let across = time.clone().filter(|_| looks.centred);
        let place = inside(row())
            .key(key(i, large))
            .min_h(metrics::TARGET)
            .center_y()
            .radius(shape::MEDIUM)
            .role("listitem")
            .label(if quiet {
                tr!("Pause in the singing")
            } else {
                &*words.text
            })
            .gap(space::S)
            .children(across.map(|time| time.opacity(0.0)))
            .child(words_el)
            .children(time.map(|time| time.group_opacity(0.0, 1.0)))
            .hover_group();
        // What belongs together stands closer than what does not.
        let place = if doubled {
            place.py(if large { space::M } else { space::S })
        } else {
            place
        };
        let place = if marked {
            place.fill(t.secondary_container).a11y_selected(true)
        } else {
            place
        };
        let place = place.on_secondary_press(move |app: &mut App, at: PointerPress, _: &mut Tx| {
            let at = At::Point([at.x, at.y]);
            app.overlay = Some(Overlay::Finds(Asks::Line { at, line: i }));
        });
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
                        if tx.mods().shift {
                            return app.mark(Some(i));
                        }
                        // Another line comes to lie where this one was.
                        app.guard(Again::Nothing, tx);
                        app.played_from = tx.by_keys().then_some(i);
                        app.seek_to(start, tx);
                    }),
            ),
            // It cannot be played from, but be marked and have its menu opened.
            None => ring(
                t,
                place
                    .focusable(true)
                    .on_press(move |app: &mut App, tx: &mut Tx| {
                        if tx.mods().shift {
                            app.mark(Some(i));
                        }
                    }),
            ),
        };
        let pause = pauses_after(lyrics, i).then(|| {
            let pause = inside(row()).key(format!("{} pause", key(i, large)));
            let now = now && app.silence.is_some();
            app.on_its_way(i, large, hidden(pause.child(dots(now)).a11y_hidden()))
        });
        [Some(app.in_place(i, large, hidden(place))), pause]
    });
    let from = match lyrics.source {
        LyricsSource::File => tr!("From a file"),
        LyricsSource::Server => tr!("From your server"),
        LyricsSource::YouTube => tr!("From YouTube Music"),
        LyricsSource::Nobody => "",
        LyricsSource::Lrclib | LyricsSource::Chosen => tr!("From lrclib.net"),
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
        .label(tr!("Lyrics"))
        .focus_group()
        .gap(match looks.space {
            LineSpace::Normal => 0.0,
            LineSpace::Wide => space::M,
            LineSpace::Wider => space::XL,
        })
        .child(col().w_full().h(own).justify_end().children(before))
        .children(lines.flatten())
        .child(
            if looks.centred {
                row().w_full().justify_center()
            } else {
                row()
            }
            .px(space::S)
            .py(space::L)
            .child(line(from, type_scale::BODY_SMALL, t.on_surface_variant)),
        );
    let list = app.unrolled(large, room.around(scroll_key(large), list));
    list.on_scroll_offset_state(|app: &mut App, at: ScrollPos, tx: &mut Tx| {
        // Scrolled by hand: leave the words where they were put for a while.
        if at.source == ScrollSource::Direct {
            app.in_words.touch(std::time::Instant::now());
        }
        tx.live_only();
    })
}
