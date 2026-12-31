//! What was listened to: how much, on which days, and what most.

use std::sync::Arc;

use rune::{El, Key, KeyEvent, Shape, canvas, col, el, row, text};
use sung_language::{mark, tr, trn};
use sung_model::{
    Calendar, Collection, Date, Day, Fact, Heard, Origin, Question, Span, Statistics, Track,
};
use sung_theme::{Theme, metrics, motion, space, state, type_scale};
use sung_ui::{Row, blank, heading, line, playing_bars, ring_on, segmented, weighed};

use sung_assets::CHART;

use crate::App;
use crate::app::{At, Overlay};
use crate::parts::{captions_of, card, cover, page, shelf_size, waiting};
use crate::sinking::sinks;
use crate::words;

const SPANS: [(Span, &str); 4] = [
    (Span::Week, mark!("Week")),
    (Span::Month, mark!("Month")),
    (Span::Year, mark!("Year")),
    (Span::All, mark!("All")),
];

/// What the page was asked to show.
#[derive(Debug, Default)]
pub(crate) struct Listening {
    /// Which of [`SPANS`].
    span: usize,
    /// A day picked in the calendar, which is shown in place of the span.
    day: Option<Date>,
    /// The day under the pointer.
    over: Option<Date>,
    /// The last answer, for the moment until the next one is here.
    last: Option<Statistics>,
}

impl Listening {
    /// The time that is counted in.
    pub(crate) fn span(&self) -> Span {
        let of = SPANS.get(self.span).map_or(Span::Week, |(span, _)| *span);
        self.day.map_or(of, Span::Day)
    }
}

/// Remembers the answer that is on screen, while there is a page for it.
pub(crate) fn keep(app: &mut App) {
    if *app.nav.page() != crate::nav::Page::Statistics {
        app.listening = Listening {
            span: app.listening.span,
            ..Listening::default()
        };
        return;
    }
    let question = Question::Statistics(app.listening.span());
    if let Some(Fact::Statistics(new)) = app.fact(&question) {
        let new = new.clone();
        app.listening.last = Some(new);
    }
}

/// Whether there is anything to count.
pub(crate) fn any(app: &App) -> bool {
    calendar(app).is_some_and(|all| all.days.iter().any(|day| day.plays > 0))
        || app
            .listening
            .last
            .as_ref()
            .is_some_and(|last| last.plays > 0)
}

/// The page.
pub(crate) fn statistics(app: &App) -> El {
    let t = &app.theme();
    let margin = app.layout.get().class.margin();
    let width = app.layout.get().main.width;
    let question = Question::Statistics(app.listening.span());
    let now = match app.fact(&question) {
        Some(Fact::Statistics(now)) => Some(now),
        _ => app.listening.last.as_ref(),
    };
    let Some(now) = now else {
        return page(app, waiting(app));
    };
    if !any(app) {
        let none = blank(
            t,
            &CHART,
            tr!("Nothing played yet"),
            Some(tr!("What you listen to is counted here")),
            None,
        );
        return page(app, none);
    }
    let spans = SPANS.map(|(_, name)| tr(name));
    let chosen = app.listening.day.map_or(app.listening.span, |_| usize::MAX);
    let choice = segmented(
        t,
        "span",
        tr!("Time"; "of the statistics"),
        &spans,
        chosen,
        |el, i| {
            el.on_press(move |app: &mut App| {
                app.listening.span = i;
                app.listening.day = None;
            })
        },
    );
    #[expect(clippy::cast_precision_loss, reason = "four choices")]
    let choice = choice.max_w(metrics::FACES * SPANS.len() as f32);
    let head = col()
        .w_full()
        .px(margin)
        .pt(space::S)
        .gap(space::XL)
        .child(choice)
        .child(totals(app, now))
        .children(calendar(app).map(|all| days(app, all, width - 2.0 * margin)));
    let content = col()
        .w_full()
        .child(head)
        .children(songs(app, &now.songs, margin))
        .children(strip(app, mark!("Albums"), &now.albums, margin))
        .children(strip(app, mark!("Artists"), &now.artists, margin));
    page(app, content)
}

fn calendar(app: &App) -> Option<&Calendar> {
    match app.fact(&Question::Calendar) {
        Some(Fact::Calendar(calendar)) => Some(calendar),
        _ => None,
    }
}

/// How much it was.
fn totals(app: &App, now: &Statistics) -> El {
    let t = &app.theme();
    let when = match app.listening.day {
        Some(day) => date_words(day, weekday_of(app, day)),
        None => match app.listening.span() {
            Span::Week => tr!("In 7 days").to_owned(),
            Span::Month => tr!("In 30 days").to_owned(),
            Span::Year => tr!("In 365 days").to_owned(),
            Span::All | Span::Day(_) => tr!("Since the beginning").to_owned(),
        },
    };
    let songs = if now.plays == 0 {
        tr!("No songs").to_owned()
    } else {
        words::songs(now.plays as usize)
    };
    col()
        .w_full()
        .role("group")
        .label(format!("{when}, {}, {songs}", words::listened(now.time)))
        .child(line(when, type_scale::LABEL_LARGE, t.on_surface_variant))
        .child(
            line(
                words::listened(now.time),
                type_scale::tabular(type_scale::DISPLAY_MEDIUM),
                t.on_surface,
            )
            .key("listened"),
        )
        .child(line(songs, type_scale::BODY_MEDIUM, t.on_surface_variant))
}

// ---- The calendar --------------------------------------------------------------------------

/// How the squares lie: a column for a week, as many as there is room for, the last one is now.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Squares {
    /// From one to the next.
    pitch: f32,
    /// The day at the top of the first column.
    first: usize,
    weeks: usize,
}

impl Squares {
    fn new(days: usize, room: f32) -> Self {
        let all = days.div_ceil(7).max(1);
        let room = room - metrics::DAY_NAME + metrics::DAY_GAP;
        let [least, most] = metrics::DAY_PITCH;
        #[expect(clippy::cast_precision_loss, reason = "53 weeks")]
        let pitch = (room / all as f32).floor().clamp(least, most);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a handful of columns"
        )]
        let weeks = ((room / pitch).floor().max(1.0) as usize).min(all);
        Self {
            pitch,
            first: (all - weeks) * 7,
            weeks,
        }
    }

    /// Where a day stands.
    #[expect(clippy::cast_precision_loss, reason = "at most 371")]
    fn place(&self, day: usize) -> [f32; 2] {
        let at = day - self.first;
        [
            metrics::DAY_NAME + (at / 7) as f32 * self.pitch,
            (at % 7) as f32 * self.pitch,
        ]
    }

    /// The day at a place, also in the gap after it, so that the pointer never falls through.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "not below 0"
    )]
    fn at(&self, [x, y]: [f32; 2], days: usize) -> Option<usize> {
        let (x, y) = ((x - metrics::DAY_NAME) / self.pitch, y / self.pitch);
        if x < 0.0 || y < 0.0 || y >= 7.0 {
            return None;
        }
        let day = self.first + x as usize * 7 + y as usize;
        (day < days).then_some(day)
    }

    fn side(&self) -> f32 {
        self.pitch - metrics::DAY_GAP
    }
}

const WEEKDAYS: [&str; 7] = [
    mark!("Mon"),
    mark!("Tue"),
    mark!("Wed"),
    mark!("Thu"),
    mark!("Fri"),
    mark!("Sat"),
    mark!("Sun"),
];

fn month(date: Date) -> &'static str {
    match date.month {
        1 => tr!("Jan"),
        2 => tr!("Feb"),
        3 => tr!("Mar"),
        4 => tr!("Apr"),
        5 => tr!("May"; "shortened"),
        6 => tr!("Jun"),
        7 => tr!("Jul"),
        8 => tr!("Aug"),
        9 => tr!("Sep"),
        10 => tr!("Oct"),
        11 => tr!("Nov"),
        12 => tr!("Dec"),
        _ => "",
    }
}

/// "Thu 24 Dec 2026".
fn date_words(date: Date, weekday: Option<&str>) -> String {
    let Date { year, day, .. } = date;
    let month = month(date);
    match weekday {
        Some(weekday) => tr!(
            "{weekday} {day} {month} {year}",
            weekday = tr(weekday),
            day,
            month,
            year
        ),
        None => tr!("{day} {month} {year}", day, month, year),
    }
}

/// The calendar begins on a Monday and leaves no day out.
fn weekday_of(app: &App, date: Date) -> Option<&'static str> {
    let at = calendar(app)?
        .days
        .iter()
        .position(|day| day.date == date)?;
    WEEKDAYS.get(at % 7).copied()
}

/// What a day was, in words.
fn told(at: usize, day: &Day) -> String {
    let when = date_words(day.date, WEEKDAYS.get(at % 7).copied());
    if day.plays == 0 {
        tr!("{when}, nothing played", when)
    } else {
        let songs = words::songs(day.plays as usize);
        format!("{when}, {}, {songs}", words::listened(day.time))
    }
}

/// The fill of a day: an empty one is seen too, or the weeks could not be counted.
fn fill(t: &Theme, day: &Day) -> rune::Color {
    let step = usize::from(day.strength).checked_sub(1);
    match step.and_then(|step| state::DAYS.get(step)) {
        Some(share) => t.primary.alpha(*share),
        None => t.surface_container_high,
    }
}

/// The last year, a square for a day. One control, because a square is far smaller than what a
/// finger or a pointer needs: it takes the square that is nearest, and the arrows go a day or a
/// week.
fn days(app: &App, all: &Calendar, room: f32) -> El {
    let t = &app.theme();
    let days = &all.days;
    let squares = Squares::new(days.len(), room);
    let side = squares.side();
    let mut shape = Shape::new();
    for (i, day) in days.iter().enumerate().skip(squares.first) {
        let [x, y] = squares.place(i);
        shape = shape.rounded_rect([x, y, side, side], metrics::DAY_RADIUS, fill(t, day));
    }
    #[expect(clippy::cast_precision_loss, reason = "53 weeks")]
    let wide = metrics::DAY_NAME + squares.weeks as f32 * squares.pitch - metrics::DAY_GAP;
    let high = 7.0 * squares.pitch - metrics::DAY_GAP;
    let find = |date: Option<Date>| {
        let at = days.iter().position(|day| Some(day.date) == date);
        at.filter(|at| *at >= squares.first)
    };
    let (picked, over) = (find(app.listening.day), find(app.listening.over));
    let ring = |at: usize, ink| {
        let [x, y] = squares.place(at);
        el().absolute(x - 1.0, y - 1.0)
            .size(side + 2.0, side + 2.0)
            .radius(metrics::DAY_RADIUS + 1.0)
            .border(2.0, ink)
            .inert()
    };
    // Every other name: they are as high as a square and a half.
    let names = WEEKDAYS.iter().enumerate().step_by(2).map(|(i, name)| {
        let [_, y] = squares.place(squares.first + i);
        line(tr(name), type_scale::LABEL_MEDIUM, t.on_surface_variant)
            .absolute(0.0, y + (side - type_scale::LABEL_MEDIUM.line_height) * 0.5)
            .a11y_hidden()
    });
    // A month is named over its first whole week, if there is room before the next name.
    let mut free = 0.0;
    let months = (0..squares.weeks).filter_map(|week| {
        let at = squares.first + week * 7;
        let date = days.get(at)?.date;
        let [x, _] = squares.place(at);
        if date.day > 7 || x < free || x + metrics::DAY_NAME > wide {
            return None;
        }
        free = x + metrics::DAY_NAME;
        Some(line(month(date), type_scale::LABEL_MEDIUM, t.on_surface_variant).absolute(x, 0.0))
    });
    let months = el()
        .w_full()
        .h(metrics::DAY_MONTHS)
        .a11y_hidden()
        .children(months.collect::<Vec<_>>());
    let said = match over.or(picked).and_then(|at| Some((at, days.get(at)?))) {
        Some((at, day)) => told(at, day),
        None => streak(all),
    };
    let count = days.len();
    let grid = el()
        .key("days")
        .size(wide, high)
        .role("listbox")
        .label(tr!("Listening by day. {day}", day = said))
        .focusable(true)
        .no_focus_ring()
        .child(canvas(shape).size(wide, high).a11y_hidden())
        .children(names)
        .children(picked.map(|at| ring(at, t.on_surface)))
        .children(
            over.filter(|over| picked != Some(*over))
                .map(|at| ring(at, t.outline)),
        )
        .child(ring_on(t, "days", metrics::DAY_RADIUS))
        .on_pointer_move_local(move |app: &mut App, at, tx| {
            let day = squares.at([at.x, at.y], count);
            let day = day.and_then(|day| Some(calendar(app)?.days.get(day)?.date));
            if app.listening.over == day {
                tx.live_only();
            } else {
                app.listening.over = day;
                tx.instant();
            }
        })
        .on_hover_change(|app: &mut App, inside, _| {
            if !inside {
                app.listening.over = None;
            }
        })
        .on_press(|app: &mut App| {
            // The one that is picked already is let go.
            let over = app.listening.over;
            let day = over.filter(|_| over != app.listening.day);
            app.listening.day = day;
        })
        .on_key(move |app: &mut App, key: &KeyEvent, _| app.step_day(&key.key, squares.first));
    col()
        .w_full()
        .gap(space::XS)
        .child(months)
        .child(grid)
        .child(
            line(said, type_scale::BODY_MEDIUM, t.on_surface_variant)
                .key("day words")
                .a11y_hidden()
                .pt(space::XS),
        )
}

/// How many days in a row, for as long as no day is asked for.
fn streak(all: &Calendar) -> String {
    match (all.streak, all.longest) {
        (0, 0) => tr!("No days with music yet").to_owned(),
        (0, longest) => trn!(
            longest,
            "1 day in a row at most",
            "{count} days in a row at most"
        ),
        (now, longest) if now == longest => trn!(
            now,
            "1 day in a row, more than ever",
            "{count} days in a row, more than ever"
        ),
        (now, longest) => trn!(
            now,
            "1 day in a row, {longest} at most",
            "{count} days in a row, {longest} at most",
            longest
        ),
    }
}

impl App {
    /// Goes over the days with the arrows. Escape and Enter let go of the one that is picked.
    fn step_day(&mut self, key: &Key, first: usize) -> bool {
        let Some(days) = calendar(self).map(|all| Arc::clone(&all.days)) else {
            return false;
        };
        let last = days.len().saturating_sub(1);
        let picked = self.listening.day;
        let at = days.iter().position(|day| Some(day.date) == picked);
        let to = match (key, at) {
            (Key::Escape | Key::Enter, Some(_)) => {
                self.listening.day = None;
                return true;
            }
            (Key::Left | Key::Right | Key::Up | Key::Down, None) | (Key::End, _) => last,
            (Key::Home, _) => first,
            (Key::Up, Some(at)) => at.saturating_sub(1),
            (Key::Down, Some(at)) => at + 1,
            (Key::Left, Some(at)) => at.checked_sub(7).unwrap_or(at),
            (Key::Right, Some(at)) if at + 7 <= last => at + 7,
            (Key::Right, Some(at)) => at,
            _ => return false,
        };
        self.listening.over = None;
        self.listening.day = days.get(to.clamp(first, last)).map(|day| day.date);
        true
    }
}

// ---- What most -----------------------------------------------------------------------------

/// The songs heard longest. Pressing one plays them all from there.
fn songs(app: &App, heard: &Arc<[Heard<Arc<Track>>]>, margin: f32) -> Option<El> {
    if heard.is_empty() {
        return None;
    }
    let t = &app.theme();
    let now = app.now.player.track.as_ref();
    let rows = heard.iter().enumerate().map(|(i, song)| {
        let track = &song.what;
        let on = now.is_some_and(|now| now.id == track.id);
        let picture = cover(app, track.art.as_ref(), metrics::ROW_COVER)
            .children(on.then(|| playing_bars(metrics::ROW_COVER, sung_theme::shape::SMALL)));
        let time = text(words::listened(song.time))
            .font(weighed(type_scale::tabular(type_scale::LABEL_MEDIUM)))
            .color(t.on_surface_variant);
        let all = Arc::clone(heard);
        let menu = Arc::clone(track);
        let row = Row::new(t, format!("heard {}", track.id.0), &*track.title)
            .detail(track.artist_line())
            .leading(picture)
            .margin(margin)
            .strong(on)
            .asking(app.asks(track, |from, row| from.is_none() && row.is_none()))
            .ending(time)
            .build()
            .on_press(move |app: &mut App| {
                app.send(sung_model::Command::Play {
                    tracks: all.iter().map(|song| Arc::clone(&song.what)).collect(),
                    start: i,
                    origin: Origin::Collection,
                });
            })
            .on_secondary_press(
                move |app: &mut App, at: rune::PointerPress, _: &mut rune::Tx| {
                    app.overlay = Some(Overlay::Song {
                        track: Arc::clone(&menu),
                        from: None,
                        row: None,
                        at: At::Point([at.x, at.y]),
                    });
                },
            );
        sinks(app, &format!("heard {i}"), row)
    });
    let rows = col()
        .w_full()
        .role("list")
        .label(tr!("Songs"))
        .focus_group()
        .children(rows);
    Some(part(app, mark!("Songs"), margin).child(rows))
}

/// `title` is the English one, which the keys are made of.
fn part(app: &App, title: &str, margin: f32) -> El {
    let t = &app.theme();
    col()
        .key(format!("most {title}"))
        .w_full()
        .pt(space::XL)
        .gap(space::XS)
        .transition(motion::fade())
        .child(sinks(
            app,
            &format!("most {title} head"),
            heading(tr(title), type_scale::TITLE_LARGE, 2, t).px(margin),
        ))
}

/// Albums or artists in one row, with the time in place of the artist's name.
fn strip(app: &App, title: &str, heard: &Arc<[Heard<Collection>]>, margin: f32) -> Option<El> {
    if heard.is_empty() {
        return None;
    }
    let scope = format!("most {title}");
    let key = format!("{scope} strip");
    let cards = heard.iter().map(|group| {
        let told = Collection {
            detail: words::listened(group.time).into(),
            ..group.what.clone()
        };
        card(app, &scope, &told, shelf_size(app), Some(&key))
    });
    let cards = cards.collect::<Vec<_>>();
    let captions = captions_of(app, &key, 0.0);
    let strip = app
        .off_edge(row().key(key))
        .scroll_x()
        .scroll_margin(margin)
        .child(
            row()
                .px(margin)
                .gap(space::L)
                .role("list")
                .label(tr(title))
                .focus_group()
                .focus_group_memory(true)
                .children(cards),
        );
    Some(part(app, title, margin).child(strip).child(captions))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// In every width the last day is there, no square leaves the room, and the pointer finds
    /// the day it is over.
    #[test]
    fn the_last_days_are_shown_and_found_in_every_width() {
        for days in [1_usize, 7, 30, 365, 371] {
            for room in [328.0_f32, 372.0, 640.0, 1064.0, 1700.0] {
                let squares = Squares::new(days, room);
                let [x, y] = squares.place(days - 1);
                assert!(x + squares.side() <= room, "{days} in {room}: {x}");
                assert!(squares.first < days, "{days} in {room}");
                for day in [squares.first, days - 1] {
                    let [x, y] = squares.place(day);
                    let half = squares.side() * 0.5;
                    assert_eq!(squares.at([x + half, y + half], days), Some(day));
                }
                assert_eq!(squares.at([x, y + 8.0 * squares.pitch], days), None);
                assert_eq!(squares.at([x + squares.pitch, y], days), None);
            }
        }
    }

    #[test]
    fn a_row_of_days_is_told_in_a_sentence() {
        let told = |now: u32, longest: u32| {
            streak(&Calendar {
                streak: now,
                longest,
                ..Calendar::default()
            })
        };
        assert_eq!(told(0, 0), "No days with music yet");
        assert_eq!(told(0, 12), "12 days in a row at most");
        assert_eq!(told(1, 12), "1 day in a row, 12 at most");
        assert_eq!(told(28, 28), "28 days in a row, more than ever");
    }
}
