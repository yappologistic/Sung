//! The other words there are for a song, each to be looked at before it is taken.

use std::sync::Arc;

use rune::{El, Tx, col, icon, text};
use sung_assets::CHECK;
use sung_language::tr;
use sung_model::{Command, Fact, LyricLine, OtherWords, Question, Track};
use sung_theme::{metrics, shape, space, type_scale};
use sung_ui::{Button, Look, Row, dialog, line, scrolls, weighed};

use crate::App;
use crate::app::Overlay;
use crate::finds::Asks;
use crate::{tending, words};

/// How many of them are in sight at once.
const IN_SIGHT: f32 = 3.0;

/// The dialog. `shown` is the one that is looked at.
pub(crate) fn dialog_of(app: &App, track: &Arc<Track>, shown: usize) -> El {
    let t = &app.theme();
    let question = Question::Words(track.id.clone());
    let mut buttons = vec![tending::close(app, "cancel", tr!("Cancel"))];
    let body = match app.fact(&question) {
        Some(Fact::Words(all)) if all.is_empty() => {
            tending::said(app, tr!("lrclib.net has no other lyrics for this song."))
        }
        Some(Fact::Words(all)) => {
            if let Some(chosen) = all.get(shown) {
                let (track, text) = (Arc::clone(track), Arc::clone(&chosen.text));
                let take = Button::new(t, "others take", tr!("Use these"), Look::Filled).build();
                buttons.push(take.on_press(move |app: &mut App| {
                    app.overlay = None;
                    app.send(Command::TakeLyrics(Arc::clone(&track), Arc::clone(&text)));
                }));
            }
            compared(app, track, all, shown)
        }
        _ => tending::unknown(app, &question),
    };
    dialog(t, "dialog", tr!("Other lyrics"), body, buttons)
        .modal(true, |app: &mut App| app.overlay = None)
}

/// All of them, and the words of the one that is looked at.
fn compared(app: &App, track: &Arc<Track>, all: &[OtherWords], shown: usize) -> El {
    let t = &app.theme();
    let rows = all.iter().enumerate().map(|(at, other)| {
        let track = Arc::clone(track);
        let row = Row::new(t, format!("other {at}"), &*other.title)
            .detail(about(other))
            .margin(space::XL)
            .selected(at == shown);
        let row = if at == shown {
            // On the ground of a dialog the fill alone is hard to see.
            let check = icon(CHECK.at(metrics::GLYPH), metrics::GLYPH).color(t.on_surface);
            row.trailing(check.mr(space::S))
        } else {
            row
        };
        row.build().role("radio").checked(at == shown).on_press(
            move |app: &mut App, tx: &mut Tx| {
                let track = Arc::clone(&track);
                app.overlay = Some(Overlay::Finds(Asks::Others { track, shown: at }));
                // The words of another one are read from the beginning.
                tx.scroll_to("other words", 0.0, 0.0);
            },
        )
    });
    let room = (app.layout.get().height - metrics::DIALOG_REST).max(metrics::DIALOG_REST);
    #[expect(clippy::cast_precision_loss, reason = "at most thirty")]
    let sight = IN_SIGHT.min(all.len() as f32) * metrics::ROW;
    let list = scrolls(
        col()
            .key("others")
            .w(crate::tuning::room(app) + 2.0 * space::XL)
            .mx(-space::XL)
            .h(sight.min((room * 0.5).round()))
            .child(
                col()
                    .w_full()
                    .role("radiogroup")
                    .label(tr!("Lyrics there are"))
                    .focus_group()
                    .children(rows),
            ),
    );
    let lines = all.get(shown).map_or(&[][..], |other| &*other.lines);
    let sung = lines.iter().filter(|line| !line.text.trim().is_empty());
    let look = scrolls(
        col()
            .key("other words")
            .w_full()
            .h((room - sight.min(room * 0.5) - space::L).clamp(metrics::ROW, metrics::ROW * 4.0))
            .radius(shape::MEDIUM)
            .fill(t.surface_container_highest)
            .child(
                col()
                    .w_full()
                    .px(space::L)
                    .py(space::M)
                    .gap(space::XS)
                    .role("list")
                    .label(tr!("These lyrics"))
                    .children(sung.map(|words| said(t, words))),
            ),
    );
    col().w_full().gap(space::L).child(list).child(look)
}

/// A line of them, with the time it is sung at.
fn said(t: &sung_theme::Theme, words: &LyricLine) -> El {
    let time = words.start.map(|start| {
        line(
            words::time(start),
            type_scale::tabular(type_scale::BODY_SMALL),
            t.on_surface_variant,
        )
        .w(metrics::TARGET)
    });
    rune::row()
        .w_full()
        .items_baseline()
        .role("listitem")
        .children(time)
        .child(
            text(&*words.text)
                .font(weighed(type_scale::BODY_MEDIUM))
                .color(t.on_surface)
                .wrap()
                .grow(1.0)
                .min_w(0.0),
        )
}

/// What tells it from the others: who sings it on what, how long that is, and what times it has.
fn about(other: &OtherWords) -> String {
    let times = if other.lines.iter().any(|line| !line.beats.is_empty()) {
        tr!("word by word")
    } else if other.lines.iter().any(|line| line.start.is_some()) {
        tr!("with times")
    } else {
        tr!("without times")
    };
    let length = words::time(other.length);
    let parts = [&length, times, &*other.artist, &*other.album];
    let parts: Vec<&str> = parts.into_iter().filter(|part| !part.is_empty()).collect();
    parts.join(" · ")
}
