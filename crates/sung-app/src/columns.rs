//! The columns of a wide list of songs: which there are, how wide each is, and what stands in them.
//!
//! What a person chose is a share of the room for each ([`Columns`]). What is drawn is worked out
//! from it for the room there is ([`Cells`]), so that a list made in a wide window is still one in
//! a narrower one.

use std::sync::Arc;
use std::time::SystemTime;

use rune::{Drag, El, HasPopup, Phase, Tx};
use sung_assets::{CHECK, COLUMNS};
use sung_language::{Language, tr, trn};
use sung_model::{
    Column, Columns, Command, Fact, Known, Layout, Question, Setting, Table, Track, time_of,
};
use sung_theme::{metrics, space};
use sung_ui::{Head, IconButton, Item, Line, Row, column_handle};

use crate::App;
use crate::app::{At, Overlay};
use crate::arranging::{self, By};
use crate::overlays::Act;
use crate::songs::{List, Style};
use crate::words;

/// How far a key moves the edge of a column.
const STEP: f32 = space::S;

/// The width of every column of a list as it is drawn. 0 is not there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Cells([f32; Column::ALL.len()]);

/// The least a column takes, so that a word can still be read in it and its name beside the arrow.
fn least(column: Column) -> f32 {
    // "Plays" and "3 weeks ago" are longer in other languages.
    let more = match sung_language::now() {
        Language::English => 0.0,
        _ => space::XL,
    };
    match column {
        Column::Title => 120.0,
        Column::Artist | Column::Album => 80.0,
        Column::Added | Column::Heard => 96.0 + more,
        Column::Genre | Column::Source => 72.0,
        Column::Year | Column::Stars => 64.0,
        Column::Plays => 64.0 + more,
        Column::Length => 0.0,
    }
}

impl Cells {
    /// Lays columns out in `room`. Those for which there is none are left out from the end, and
    /// come back in a wider window.
    pub(crate) fn new(columns: Columns, room: f32) -> Self {
        let mut shown: Vec<Column> = columns.shown().collect();
        let needed = |shown: &[Column]| {
            let words: f32 = shown.iter().map(|one| least(*one)).sum();
            words + gaps(shown.len())
        };
        while needed(&shown) > room {
            let Some(last) = shown.iter().rposition(|one| !one.is_fixed()) else {
                break;
            };
            shown.remove(last);
        }
        let mut cells = Self::default();
        let mut free = room - gaps(shown.len());
        // Those that would be too narrow get their least, which leaves less for the others, of which
        // another may be too narrow then.
        loop {
            let share = |one: &Column| f32::from(columns.share(*one));
            let all: f32 = shown.iter().map(share).sum();
            let is_narrow = |one: &Column| free * share(one) / all < least(*one);
            let Some(narrow) = shown.iter().position(is_narrow) else {
                for one in &shown {
                    cells.set(*one, (free * share(one) / all).max(0.0));
                }
                break;
            };
            let one = shown.remove(narrow);
            cells.set(one, least(one));
            free -= least(one);
        }
        cells
    }

    /// The columns that are there, with their widths.
    pub(crate) fn shown(&self) -> impl Iterator<Item = (Column, f32)> {
        let all = Column::ALL.into_iter().zip(self.0);
        all.filter(|(_, width)| *width > 0.0)
    }

    /// The same with the edge after a column moved, which makes the next one narrower by as much. The
    /// others stay where they are.
    fn moved(&self, column: Column, by: f32) -> Self {
        let mut after = self.shown().skip_while(|(one, _)| *one != column);
        let (Some((_, here)), Some((next, there))) = (after.next(), after.next()) else {
            return *self;
        };
        let (narrower, wider) = (least(column) - here, there - least(next));
        let by = by.max(narrower.min(0.0)).min(wider.max(0.0));
        let mut moved = *self;
        moved.set(column, here + by);
        moved.set(next, there - by);
        moved
    }

    fn set(&mut self, column: Column, width: f32) {
        if let Some(place) = self.0.get_mut(column as usize) {
            *place = width;
        }
    }
}

#[expect(clippy::cast_precision_loss, reason = "ten at most")]
fn gaps(count: usize) -> f32 {
    space::L * count.saturating_sub(1) as f32
}

/// Columns as they were made by hand, until the engine has them.
#[derive(Clone, Debug)]
pub(crate) struct Shaping {
    list: List,
    columns: Columns,
    /// How wide they were when the pointer took an edge, while it has it, and whose edge.
    held: Option<(Column, Cells)>,
}

impl App {
    /// The columns of a list.
    pub(crate) fn columns_of(&self, list: &List) -> Columns {
        if let Some(shaping) = self.shaping.as_ref().filter(|now| now.list == *list) {
            return shaping.columns;
        }
        let name = arranging::name(list).filter(|_| arranging::can(list));
        name.map_or_default(|name| self.now.settings.layout(&name).columns)
    }

    /// What the library knows about its songs, once that was asked and is there.
    pub(crate) fn table(&self) -> Option<&Arc<Table>> {
        match self.fact(&Question::Table)? {
            Fact::Table(table) => Some(table),
            _ => None,
        }
    }

    /// Whether the list on screen shows or is sorted by something only the table knows.
    pub(crate) fn wants_table(&self) -> bool {
        let Some(crate::choosing::Of::List(list)) = self.list_shown() else {
            return false;
        };
        let is_wide = self.layout.get().main.width >= metrics::COLUMNS;
        arranging::can(&list)
            && (self.sorting(&list).0.needs_table()
                || is_wide && self.columns_of(&list).need_table())
    }

    /// Forgets columns made by hand once the engine has them.
    pub(crate) fn settle_columns(&mut self) {
        let is_set = |now: &Shaping| {
            let name = arranging::name(&now.list);
            let set = name.map_or_default(|name| self.now.settings.layout(&name).columns);
            now.held.is_none() && now.columns == set
        };
        if self.shaping.as_ref().is_some_and(is_set) {
            self.shaping = None;
        }
    }

    /// Gives a list columns that stay.
    fn shape(&mut self, list: &List, columns: Columns) {
        if let Some(name) = arranging::name(list) {
            self.shaping = Some(Shaping {
                list: list.clone(),
                columns,
                held: None,
            });
            let layout = Layout {
                columns,
                ..self.layout_shown(list, &name)
            };
            self.send(Command::Set(Setting::Layout(name.into(), layout)));
        }
    }

    /// Shows a column or takes it away.
    pub(crate) fn turn_column(&mut self, list: &List, column: Column) {
        self.shape(list, self.columns_of(list).turned(column));
    }

    /// Gives a list the columns it has by itself.
    pub(crate) fn usual_columns(&mut self, list: &List) {
        self.shape(list, Columns::default());
    }

    /// Follows the pointer that has the edge after a column.
    fn drag_column(&mut self, list: &List, column: Column, cells: Cells, drag: &Drag, tx: &mut Tx) {
        let held = self.shaping.as_ref().and_then(|now| now.held);
        let from = held
            .filter(|_| drag.phase != Phase::Down)
            .map_or(cells, |(_, from)| from);
        if drag.cancelled() {
            self.shaping = None;
            tx.animated();
            return;
        }
        let set =
            arranging::name(list).map_or_default(|name| self.now.settings.layout(&name).columns);
        let widths: Vec<_> = from.moved(column, drag.dx).shown().collect();
        // A press without a movement changes nothing.
        let columns = if drag.dx == 0.0 {
            set
        } else {
            set.drawn(&widths)
        };
        if drag.phase == Phase::Up {
            self.shape(list, columns);
        } else {
            self.shaping = Some(Shaping {
                list: list.clone(),
                columns,
                held: Some((column, from)),
            });
        }
    }

    fn step_column(&mut self, list: &List, column: Column, cells: &Cells, by: f32) {
        let widths: Vec<_> = cells.moved(column, by).shown().collect();
        self.shape(list, self.columns_of(list).drawn(&widths));
    }
}

/// How wide what stands after the columns is.
fn tail(columns: Columns, grip: bool) -> f32 {
    let part = |is_there: bool, wide: f32| if is_there { wide + space::M } else { 0.0 };
    metrics::TARGET + part(columns.has(Column::Length), metrics::TIME) + part(grip, metrics::TARGET)
}

/// The columns of a list as they are drawn in rows that look like `style`.
pub(crate) fn cells(app: &App, list: &List, style: Style) -> Cells {
    if !style.columns() {
        return Cells::default();
    }
    let columns = app.columns_of(list);
    let lead = style.size.cover + space::M;
    let room = style.width - 2.0 * style.margin - lead - tail(columns, style.grip);
    Cells::new(columns, room)
}

/// What stands in the columns of a song after its title. `reason` is why it cannot be played.
pub(crate) fn lines(app: &App, track: &Track, cells: &Cells, reason: Option<&str>) -> Vec<Line> {
    let known = app.table().and_then(|table| table.of(&track.id));
    let shown = || cells.shown().filter(|(one, _)| *one != Column::Title);
    // The reason stands where the album does, or else at the end.
    let of_reason = shown()
        .map(|(one, _)| one)
        .reduce(|last, one| if last == Column::Album { last } else { one });
    let line = |(column, share)| {
        let words = match reason.filter(|_| of_reason == Some(column)) {
            Some(reason) => reason.to_owned(),
            None => words_of(app, track, column, known),
        };
        let spoken = match column {
            Column::Added if !words.is_empty() => Some(tr!("added {words}", words)),
            Column::Heard if !words.is_empty() => Some(tr!("heard {words}", words)),
            Column::Plays if !words.is_empty() => {
                let plays = known.map_or(0, |known| known.plays);
                Some(trn!(plays, "1 play", "{count} plays", count = words))
            }
            Column::Stars if !words.is_empty() => Some(words::stars(words.parse().unwrap_or(0))),
            _ => None,
        };
        Line {
            words,
            share,
            spoken: spoken.filter(|_| reason.is_none()),
        }
    };
    shown().map(line).collect()
}

fn words_of(app: &App, track: &Track, column: Column, known: Option<&Known>) -> String {
    let ago = |at: u64| words::ago(time_of(at), SystemTime::now());
    let words = match column {
        Column::Title | Column::Length => return String::new(),
        Column::Artist => return track.artist_line(),
        Column::Album => track.album.as_ref().map(|album| album.title.to_string()),
        Column::Source => Some(app.source_name(track.source)),
        Column::Year => known
            .and_then(|known| known.year)
            .map(|year| year.to_string()),
        Column::Genre => known
            .and_then(|known| known.genre.as_deref())
            .map(str::to_owned),
        Column::Added => known.and_then(|known| known.added).map(ago),
        Column::Stars => {
            let stars = known.map_or(0, |known| known.stars);
            (stars > 0).then(|| stars.to_string())
        }
        Column::Plays => {
            let plays = known.map_or(0, |known| known.plays);
            (plays > 0).then(|| words::grouped(usize::try_from(plays).unwrap_or(usize::MAX)))
        }
        // A time of 0 was copied from a library that did not know it.
        Column::Heard => known.and_then(|known| known.heard).map(|at| match at {
            0 => tr!("some time ago").to_owned(),
            at => ago(at),
        }),
    };
    words.unwrap_or_default()
}

/// The names over the columns. Where the list can be arranged a press on one sorts by it, and
/// between them are the edges that a pointer or the arrow keys move.
pub(crate) fn head(app: &App, list: &List, style: Style) -> Option<El> {
    if !style.columns() {
        return None;
    }
    let t = &app.theme();
    let (can, order) = (arranging::can(list), app.sorting(list));
    let columns = app.columns_of(list);
    let cells = cells(app, list, style);
    let shown: Vec<(Column, f32)> = cells.shown().collect();
    let sorted = |column: Column| {
        let (by, down) = order;
        (can && by == column.sort()).then_some(down)
    };
    let heads = shown.iter().map(|(column, share)| Head {
        words: tr(column.name()).to_owned(),
        share: *share,
        sorted: sorted(*column),
    });
    let heads: Vec<Head> = heads.collect();
    let held = app.shaping.as_ref().and_then(|now| now.held);
    let wire = |at: usize, cell: El| {
        let Some((column, _)) = shown.get(at).copied().filter(|_| can) else {
            return cell;
        };
        let list = list.clone();
        cell.key(format!("column {at}"))
            .on_press(move |app: &mut App, tx: &mut Tx| app.sort(&list, column.sort(), tx))
    };
    let edge = |at: usize| {
        let (column, wide) = shown.get(at).copied().filter(|_| can)?;
        let next = shown.get(at + 1)?;
        let both = wide + next.1;
        let key = format!("edge {}", column.name());
        let label = tr!(
            "Width of {column}",
            column = tr(column.name()).to_lowercase()
        );
        let is_held = held.is_some_and(|(of, _)| of == column);
        let handle = column_handle(t, &key, &label, is_held)
            .range_value(
                wide.into(),
                least(column).into(),
                (both - least(next.0)).max(wide).into(),
            )
            .range_step(STEP.into())
            .a11y_value(tr!("{points} points", points = format!("{wide:.0}")))
            .on_drag({
                let list = list.clone();
                move |app: &mut App, drag: &mut Drag, tx: &mut Tx| {
                    app.drag_column(&list, column, cells, drag, tx);
                }
            })
            .on_step({
                let list = list.clone();
                move |app: &mut App, steps, _: &mut Tx| {
                    #[expect(clippy::cast_precision_loss, reason = "ten at most")]
                    let by = steps as f32 * STEP;
                    app.step_column(&list, column, &cells, by);
                }
            })
            .on_step_limit({
                let list = list.clone();
                move |app: &mut App, end, _: &mut Tx| {
                    let by = if end { f32::MAX } else { f32::MIN };
                    app.step_column(&list, column, &cells, by);
                }
            })
            .on_set_value({
                let list = list.clone();
                move |app: &mut App, to, _: &mut Tx| {
                    #[expect(clippy::cast_possible_truncation, reason = "a width")]
                    app.step_column(&list, column, &cells, to as f32 - wide);
                }
            });
        Some(handle)
    };
    Some(Row::head_with(
        t,
        style.margin,
        style.size.cover,
        &heads,
        tail(columns, style.grip),
        wire,
        edge,
    ))
}

/// The button that opens the choice of columns, where there is room for them.
pub(crate) fn button(app: &App, list: &List) -> Option<El> {
    if app.layout.get().main.width < metrics::COLUMNS {
        return None;
    }
    let t = &app.theme();
    let open = matches!(&app.overlay, Some(Overlay::Columns(..)));
    let of = list.clone();
    let button = IconButton::new(t, "columns", &COLUMNS, tr!("Columns"))
        .on(!app.columns_of(list).is_usual())
        .build()
        .has_popup(HasPopup::Menu)
        .expanded(open)
        .on_press(move |app: &mut App| {
            let at = At::Control("columns".to_owned());
            app.overlay = Some(Overlay::Columns(of.clone(), at));
        });
    Some(button)
}

/// The lines of the choice. It stays open, because more than one is chosen at a time.
pub(crate) fn choice(app: &App, list: &List) -> Vec<(Item, Act)> {
    let columns = app.columns_of(list);
    let stars = app.now.settings.desk.stars;
    let is_offered = |one: &Column| *one != Column::Stars || stars || columns.has(*one);
    let choices = Column::ALL.into_iter();
    let choices = choices.filter(|one| !one.is_fixed() && is_offered(one));
    let line = |column: Column| {
        let key = format!("menu column {}", column.name().to_lowercase());
        let on = columns.has(column);
        let mut item = if on {
            Item::new(key, &CHECK, tr(column.name()))
        } else {
            Item::bare(key, tr(column.name()))
        };
        item.checked = on;
        (item, Act::Column(list.clone(), Some(column)))
    };
    let mut lines: Vec<_> = choices.map(line).collect();
    if !columns.is_usual() {
        let usual = Item::bare("menu usual columns", tr!("Usual columns")).apart();
        lines.push((usual, Act::Column(list.clone(), None)));
    }
    lines
}

/// What a list can be sorted by beside what every list can be: the columns that are shown and only
/// the table knows.
pub(crate) fn sorts(app: &App, list: &List) -> Vec<(By, &'static str)> {
    if app.layout.get().main.width < metrics::COLUMNS {
        return Vec::new();
    }
    let always = [By::Title, By::Artist, By::Album, By::Length];
    let columns = app.columns_of(list);
    let shown = columns.shown().map(|one| (one.sort(), one.name()));
    shown.filter(|(by, _)| !always.contains(by)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn total(cells: &Cells) -> f32 {
        let shown: Vec<_> = cells.shown().collect();
        shown.iter().map(|(_, width)| width).sum::<f32>() + gaps(shown.len())
    }

    /// Whatever is chosen and however wide it is, the columns fill the room and none is too narrow
    /// to be read, also while an edge is dragged about.
    #[test]
    fn columns_fill_the_room_and_can_all_be_read() {
        let mut seed = 5_u64;
        let mut random = move |below: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            u16::try_from(seed % below).unwrap_or(0)
        };
        for _ in 0..500 {
            let mut columns = Columns::default();
            for _ in 0..random(12) {
                columns = columns.turned(Column::ALL[usize::from(random(11))]);
            }
            let room = 500.0 + f32::from(random(1_300));
            for _ in 0..8 {
                let cells = Cells::new(columns, room);
                let shown: Vec<_> = cells.shown().collect();
                assert!((total(&cells) - room).abs() < 0.1, "{room} {cells:?}");
                assert!(shown.iter().all(|(one, wide)| *wide >= least(*one) - 0.01));
                assert_eq!(shown.first().map(|(one, _)| *one), Some(Column::Title));
                let (column, _) = shown[usize::from(random(shown.len() as u64))];
                let by = f32::from(random(2_000)) - 1_000.0;
                let moved = cells.moved(column, by);
                assert!((total(&moved) - room).abs() < 0.1, "{moved:?}");
                assert!(moved.shown().all(|(one, wide)| wide >= least(one) - 0.01));
                // What is kept is what was seen, to a point.
                let widths: Vec<_> = moved.shown().collect();
                columns = columns.drawn(&widths);
                if shown.len() == columns.shown().count() {
                    let again = Cells::new(columns, room);
                    for ((_, a), (_, b)) in again.shown().zip(moved.shown()) {
                        assert!((a - b).abs() < 1.0, "{again:?} {moved:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn where_there_is_no_room_for_all_the_last_ones_go() {
        let all = Column::ALL
            .into_iter()
            .filter(|one| !Columns::default().has(*one))
            .fold(Columns::default(), Columns::turned);
        let count = |room| Cells::new(all, room).shown().count();
        assert_eq!([2_000.0, 600.0, 220.0].map(count), [10, 6, 2]);
        // The usual ones stand as they always did.
        let usual: Vec<_> = Cells::new(Columns::default(), 732.0).shown().collect();
        let widths = [300.0, 200.0, 200.0];
        assert!(
            usual
                .iter()
                .zip(widths)
                .all(|((_, is), was)| (is - was).abs() < 0.01)
        );
    }
}
