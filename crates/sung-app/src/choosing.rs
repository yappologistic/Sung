//! Several songs of one list chosen at once, and the bar for what can be done with them.
//!
//! Ctrl with a click takes a row in or out, Shift with one takes all between, and while any are
//! chosen a plain click does what Ctrl does (M `/foundations/interaction/selection`). The choice
//! belongs to the list it was made in: it goes when that is no longer looked at, and a song that
//! leaves the list leaves the choice.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use rune::{El, Key, KeyEvent, Mods, Tx, el, text};
use rusty_glass::Group;
use sung_assets::{CLOSE, PLAY_NEXT, PLUS, QUEUE, REMOVE};
use sung_language::tr;
use sung_model::{Command, Edit, Track, TrackId};
use sung_theme::{metrics, motion, space, type_scale};
use sung_ui::{IconButton, weighed};

use crate::App;
use crate::app::{Face, Overlay, Side, Tab};
use crate::keys::{takes_out, with_ctrl};
use crate::layout::Span;
use crate::songs::List;
use crate::{notice, player, queue, songs, words};

/// Where the rows are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Of {
    /// The queue. A row is known by its key.
    Queue,
    /// A list of songs. A row is known by its place in it.
    List(List),
}

/// The rows chosen now: always one at least.
#[derive(Clone, Debug)]
pub(crate) struct Chosen {
    of: Of,
    rows: BTreeSet<u64>,
    /// The row from which Shift counts.
    from: u64,
    /// The list as it was, to notice that it has changed.
    songs: Arc<[Arc<Track>]>,
    sight: Sight,
}

impl Chosen {
    /// Goes along with its songs to where they are in the list as it is now. The second of two
    /// that are the same stays the second.
    fn follow(&mut self, now: Arc<[Arc<Track>]>) {
        let mut places: HashMap<&TrackId, Vec<u64>> = HashMap::new();
        for (i, track) in now.iter().enumerate() {
            places.entry(&track.id).or_default().push(row(i));
        }
        let mut seen: HashMap<&TrackId, usize> = HashMap::new();
        let (mut rows, mut from) = (BTreeSet::new(), None);
        for (i, track) in self.songs.iter().enumerate() {
            let nth = seen.entry(&track.id).or_default();
            let to = places.get(&track.id).and_then(|all| all.get(*nth));
            *nth += 1;
            let Some(to) = to.copied() else { continue };
            if self.rows.contains(&row(i)) {
                rows.insert(to);
            }
            if self.from == row(i) {
                from = Some(to);
            }
        }
        self.from = from.or(rows.first().copied()).unwrap_or_default();
        self.rows = rows;
        self.songs = now;
    }
}

/// What was looked at when they were chosen: the page and its tab, and whether a list stood beside
/// that, or the queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sight {
    Page(u64, Tab, bool, bool),
    Queue,
}

/// The room it takes over the player.
pub(crate) const ROOM: f32 = metrics::CHOSEN + space::S;

/// A row as a number.
pub(crate) fn row(i: usize) -> u64 {
    u64::try_from(i).unwrap_or(u64::MAX)
}

/// A row's place, for a list.
fn place(row: u64) -> usize {
    usize::try_from(row).unwrap_or(usize::MAX)
}

impl App {
    /// Whether this row is chosen.
    pub(crate) fn is_chosen(&self, of: &Of, row: u64) -> bool {
        let chosen = self.chosen.as_ref();
        chosen.is_some_and(|chosen| chosen.of == *of && chosen.rows.contains(&row))
    }

    /// How many rows are chosen.
    pub(crate) fn chosen_count(&self) -> usize {
        self.chosen.as_ref().map_or(0, |chosen| chosen.rows.len())
    }

    /// A press on a row. Returns whether it was about choosing, and not about playing.
    pub(crate) fn choose(&mut self, of: &Of, row: u64, mods: Mods) -> bool {
        let same = self.chosen.as_ref().is_some_and(|chosen| chosen.of == *of);
        if !(same || with_ctrl(mods) || mods.shift) {
            return false;
        }
        if mods.shift {
            let from = self.chosen.as_ref().filter(|_| same);
            let from = from.map_or(row, |chosen| chosen.from);
            let mut rows = self.between(of, from, row);
            if with_ctrl(mods)
                && same
                && let Some(chosen) = &self.chosen
            {
                rows.extend(&chosen.rows);
            }
            self.set_chosen(of, rows, from);
        } else {
            let mut rows = match self.chosen.take() {
                Some(chosen) if same => chosen.rows,
                _ => BTreeSet::new(),
            };
            if !rows.remove(&row) {
                rows.insert(row);
            }
            self.set_chosen(of, rows, row);
        }
        true
    }

    /// Chooses every row that is shown of a list.
    pub(crate) fn choose_all(&mut self, of: &Of) {
        let rows = self.rows_of(of);
        let from = rows.first().copied().unwrap_or_default();
        self.set_chosen(of, rows.into_iter().collect(), from);
    }

    fn set_chosen(&mut self, of: &Of, rows: BTreeSet<u64>, from: u64) {
        self.chosen = (!rows.is_empty()).then(|| Chosen {
            of: of.clone(),
            rows,
            from,
            songs: self.songs_of(of),
            sight: self.sight(of),
        });
    }

    fn sight(&self, of: &Of) -> Sight {
        match of {
            Of::Queue => Sight::Queue,
            Of::List(_) => {
                let beside = self.beside().is_some();
                Sight::Page(self.nav.number(), self.tab, self.played, beside)
            }
        }
    }

    /// Whether what they were chosen in is still looked at.
    fn sees(&self, chosen: &Chosen) -> bool {
        match chosen.of {
            Of::Queue => match self.full {
                None => self.side_shown() == Some(Side::Queue),
                Some(face) => face == Face::Queue,
            },
            Of::List(_) => self.full.is_none() && self.sight(&chosen.of) == chosen.sight,
        }
    }

    fn songs_of(&self, of: &Of) -> Arc<[Arc<Track>]> {
        match of {
            Of::Queue => Arc::default(),
            Of::List(list) => list.tracks(self),
        }
    }

    /// The rows of a list in the order they are shown.
    fn rows_of(&self, of: &Of) -> Vec<u64> {
        match of {
            Of::Queue => self.now.queue.items.iter().map(|item| item.key).collect(),
            Of::List(list) => {
                let shown = self.arranged(list);
                (0..shown.len()).map(|at| row(shown.place(at))).collect()
            }
        }
    }

    /// All rows from one to another, whichever comes first.
    fn between(&self, of: &Of, from: u64, to: u64) -> BTreeSet<u64> {
        let rows = self.rows_of(of);
        let at = |wanted: u64| rows.iter().position(|row| *row == wanted);
        let Some(to_at) = at(to) else {
            return BTreeSet::new();
        };
        let from_at = at(from).unwrap_or(to_at);
        let (first, last) = (from_at.min(to_at), from_at.max(to_at));
        rows.get(first..=last)
            .unwrap_or_default()
            .iter()
            .copied()
            .collect()
    }

    /// Lets go of what is no longer there or no longer looked at. Returns whether that changes
    /// anything.
    pub(crate) fn settle_chosen(&mut self) -> bool {
        let Some(mut chosen) = self.chosen.take() else {
            return false;
        };
        if !self.sees(&chosen) {
            return true;
        }
        let before = chosen.rows.clone();
        match &chosen.of {
            Of::Queue => {
                let items = &self.now.queue.items;
                let here: BTreeSet<u64> = items.iter().map(|item| item.key).collect();
                chosen.rows.retain(|key| here.contains(key));
            }
            Of::List(list) => {
                let now = list.tracks(self);
                if !Arc::ptr_eq(&now, &chosen.songs) {
                    chosen.follow(now);
                }
            }
        }
        let changed = chosen.rows != before;
        self.chosen = (!chosen.rows.is_empty()).then_some(chosen);
        changed
    }

    /// Lets go of songs of a list that are not shown any more: nothing is done unseen.
    pub(crate) fn unchoose_hidden(&mut self, list: &List) {
        let of = Of::List(list.clone());
        if self.chosen.as_ref().is_none_or(|chosen| chosen.of != of) {
            return;
        }
        let shown: BTreeSet<u64> = self.rows_of(&of).into_iter().collect();
        if let Some(chosen) = &mut self.chosen {
            chosen.rows.retain(|row| shown.contains(row));
        }
        self.chosen = self.chosen.take().filter(|chosen| !chosen.rows.is_empty());
    }

    /// The places in a list of the songs chosen there.
    pub(crate) fn chosen_places(&self, list: &List) -> Vec<usize> {
        let of = Of::List(list.clone());
        let chosen = self.chosen.as_ref().filter(|chosen| chosen.of == of);
        let rows = chosen.into_iter().flat_map(|chosen| chosen.rows.iter());
        rows.map(|row| place(*row)).collect()
    }

    /// The songs chosen, in the order they are shown.
    pub(crate) fn chosen_songs(&self) -> Vec<Arc<Track>> {
        let Some(chosen) = &self.chosen else {
            return Vec::new();
        };
        match &chosen.of {
            Of::Queue => {
                let items = self.now.queue.items.iter();
                let mine = items.filter(|item| chosen.rows.contains(&item.key));
                mine.map(|item| Arc::clone(&item.track)).collect()
            }
            Of::List(list) => {
                let songs = list.tracks(self);
                let rows = self.rows_of(&chosen.of).into_iter();
                let mine = rows.filter(|row| chosen.rows.contains(row));
                mine.filter_map(|row| songs.get(place(row)).cloned())
                    .collect()
            }
        }
    }

    /// Does something with all of them, after which they are chosen no longer. Returns whether
    /// there was anything to do it with.
    fn with_chosen(&mut self, deed: Deed) -> bool {
        let Some(chosen) = self.chosen.clone() else {
            return false;
        };
        let songs = self.chosen_songs();
        match (deed, &chosen.of) {
            (Deed::Next, Of::Queue) => {
                let keys: Vec<u64> = chosen.rows.iter().copied().collect();
                let queue = &self.now.queue;
                let before = queue.items.get(..queue.current.map_or(0, |at| at + 1));
                let before = before.unwrap_or_default().iter();
                // Counted without those that are taken out.
                let to = before.filter(|item| !chosen.rows.contains(&item.key));
                let to = to.count();
                self.send(Command::MoveItems { keys, to });
            }
            (Deed::Next, Of::List(_)) => self.send(Command::PlayNext(songs)),
            (Deed::Queue, _) => self.send(Command::Enqueue(songs)),
            (Deed::Add, _) => self.overlay = Some(Overlay::Pick(songs)),
            (Deed::Remove, Of::Queue) => {
                self.send(Command::RemoveItems(chosen.rows.iter().copied().collect()));
            }
            (Deed::Remove, Of::List(list)) => {
                let Some(edit) = self.removal(list, &chosen, songs) else {
                    return false;
                };
                self.send(Command::Edit(edit));
            }
        }
        self.chosen = None;
        true
    }

    /// How the chosen songs leave their list, if they may.
    fn removal(&self, list: &List, chosen: &Chosen, songs: Vec<Arc<Track>>) -> Option<Edit> {
        if *list == List::Liked {
            return Some(Edit::LikeAll(songs, false));
        }
        let id = self.editable(list)?;
        let all = list.tracks(self);
        let rows: Vec<(usize, TrackId)> = chosen
            .rows
            .iter()
            .filter_map(|row| {
                let i = place(*row);
                Some((i, all.get(i)?.id.clone()))
            })
            .collect();
        Some(Edit::RemoveRows { id, rows })
    }

    /// Moves the chosen rows one place up or down together. Returns whether there are any here.
    fn move_chosen(&mut self, of: &Of, down: bool) -> bool {
        let Some(chosen) = self.chosen.clone().filter(|chosen| chosen.of == *of) else {
            return false;
        };
        let rows = self.rows_of(of);
        let Some(first) = rows.iter().position(|row| chosen.rows.contains(row)) else {
            return false;
        };
        let most = rows.len().saturating_sub(chosen.rows.len());
        let to = if down {
            (first + 1).min(most)
        } else {
            first.saturating_sub(1)
        };
        match of {
            Of::Queue => {
                let keys = chosen.rows.iter().copied().collect();
                self.send(Command::MoveItems { keys, to });
            }
            Of::List(list) => {
                let own = self.in_own_order(list);
                let Some(id) = self.editable(list).filter(|_| own) else {
                    return true;
                };
                let all = list.tracks(self);
                let moved = chosen.rows.iter().map(|row| place(*row));
                let moved = moved.filter_map(|i| Some((i, all.get(i)?.id.clone())));
                let rows = moved.collect();
                self.send(Command::Edit(Edit::MoveRows { id, rows, to }));
            }
        }
        true
    }

    /// Keys on a row that choose, or that mean all that are chosen. Returns whether it was one.
    pub(crate) fn choosing_key(&mut self, of: &Of, row: u64, key: &KeyEvent, tx: &mut Tx) -> bool {
        let any = self.chosen.as_ref().is_some_and(|chosen| chosen.of == *of);
        let mods = key.mods;
        match (&key.key, with_ctrl(mods), mods.shift, mods.alt) {
            (Key::Command('a' | 'A'), _, _, false) => {
                self.choose_all(of);
                true
            }
            (Key::Command(' '), _, _, false) => self.choose(of, row, mods),
            (Key::Text(text), _, _, false)
                if text == " " && (any || with_ctrl(mods) || mods.shift) =>
            {
                self.choose(of, row, mods)
            }
            (Key::Enter, true, false, false) => any && self.with_chosen(Deed::Queue),
            (Key::Enter, false, true, false) => any && self.with_chosen(Deed::Next),
            (key, false, false, false) if takes_out(key) => any && self.with_chosen(Deed::Remove),
            (Key::Up | Key::Down, false, true, false) => {
                if let Some(beside) = self.stretch(of, row, key.key == Key::Down) {
                    tx.focus(self.name_of(of, beside), true);
                }
                true
            }
            (Key::Up, false, false, true) => self.move_chosen(of, false),
            (Key::Down, false, false, true) => self.move_chosen(of, true),
            (Key::Text(letter), false, _, false) => self.jump(of, letter, tx),
            _ => false,
        }
    }

    /// Takes the row beside `row` in as well, or lets go of `row` on the way back. Returns the
    /// one beside it, where the keyboard goes.
    fn stretch(&mut self, of: &Of, row: u64, down: bool) -> Option<u64> {
        let rows = self.rows_of(of);
        let at = rows.iter().position(|other| *other == row)?;
        let beside = if down { at + 1 } else { at.checked_sub(1)? };
        let beside = *rows.get(beside)?;
        let from = self.chosen.as_ref().filter(|chosen| chosen.of == *of);
        let from = from.map_or(row, |chosen| chosen.from);
        let rows = self.between(of, from, beside);
        self.set_chosen(of, rows, from);
        Some(beside)
    }

    /// The key of a row on screen.
    pub(crate) fn name_of(&self, of: &Of, row: u64) -> String {
        match of {
            Of::Queue => queue::key(row, self.full.is_some()),
            Of::List(list) => songs::name(self, list, place(row)),
        }
    }

    /// The song list of the page that is looked at, if it is one.
    pub(crate) fn list_shown(&self) -> Option<Of> {
        use crate::nav::{Destination, Page};
        use sung_model::{CollectionKind, PageRequest};
        let of = |id: &sung_model::CollectionId| {
            if id.kind == CollectionKind::Liked {
                List::Liked
            } else {
                List::Page(PageRequest::Collection(id.clone()))
            }
        };
        let list = match self.nav.page() {
            Page::Root(Destination::Library) if self.tab == Tab::Songs => {
                if self.played {
                    List::Played
                } else {
                    List::Liked
                }
            }
            Page::Root(Destination::Library) => of(&self.beside()?),
            Page::Collection(id) if id.kind != CollectionKind::Artist => of(id),
            Page::Source { source, view } => {
                let (source, view) = (*source, *view);
                let list = List::Page(PageRequest::Browse { source, view });
                if !crate::arranging::can(&list) {
                    return None;
                }
                list
            }
            _ => return None,
        };
        Some(Of::List(list))
    }
}

/// What can be done with them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Deed {
    /// Play them after the song that plays.
    Next,
    /// Put them at the end of the queue.
    Queue,
    /// Put them into a playlist.
    Add,
    /// Take them out of their list.
    Remove,
}

/// What the bar showed last, for the glass that takes it away.
#[derive(Clone, Debug, Default)]
pub(crate) struct Shown {
    count: usize,
    deeds: Vec<(Deed, &'static str)>,
}

fn deeds(app: &App, of: &Of) -> Vec<(Deed, &'static str)> {
    let mut deeds = vec![(Deed::Next, tr!("Play next"))];
    if *of != Of::Queue {
        deeds.push((Deed::Queue, tr!("Add to queue")));
    }
    deeds.push((Deed::Add, tr!("Add to playlist")));
    match of {
        Of::Queue => deeds.push((Deed::Remove, tr!("Remove from queue"))),
        Of::List(List::Liked) => deeds.push((Deed::Remove, tr!("Remove from liked"))),
        Of::List(list) if app.editable(list).is_some() => {
            deeds.push((Deed::Remove, tr!("Remove from playlist")));
        }
        Of::List(_) => {}
    }
    deeds
}

/// The bar, or the last one on its way back, in the strip of the player.
pub(crate) fn piece(app: &App, group: &mut Group) -> Option<El> {
    let mut last = app.chose.borrow_mut();
    if let Some(chosen) = &app.chosen {
        last.count = chosen.rows.len();
        last.deeds = deeds(app, &chosen.of);
    }
    if last.count == 0 {
        return None;
    }
    let (glass, t) = player::glass(app);
    let t = &t;
    let stand = notice::Stand::of(app);
    #[expect(clippy::cast_precision_loss, reason = "at most four")]
    let targets = (last.deeds.len() + 1) as f32 * metrics::TARGET;
    let around = 2.0 * (space::XS + space::S);
    let says = words::songs(last.count);
    let (long, short) = metrics::CHOSEN_COUNT;
    // In another language the words may be longer.
    #[expect(clippy::cast_precision_loss, reason = "a few letters")]
    let long = match last.count {
        ..1000 => long.max(says.chars().count() as f32 * metrics::CHOSEN_LETTER),
        _ => long,
    };
    let words = stand.most() - targets - around >= long;
    let count = if words { long } else { short };
    let width = targets + around + count;
    let Span { x, .. } = stand.place(width);
    let shown = if words && last.count < 1000 {
        says.clone()
    } else {
        words::grouped(last.count)
    };
    let says = text(shown)
        .key(match last.count {
            1 => "chosen 1 song".to_owned(),
            count => format!("chosen {count} songs"),
        })
        .label(says)
        .font(weighed(type_scale::tabular(type_scale::LABEL_LARGE)))
        .color(t.on_surface)
        .absolute(0.0, 0.0)
        .w(count)
        .align(rune::Align::Center);
    let line = type_scale::LABEL_LARGE.line_height;
    let says = el()
        .size(count, line)
        .role("status")
        .live_region(rune::LiveRegion::Polite)
        .child(app.lively(says).transition(motion::through()));
    let close = IconButton::new(t, "chosen close", &CLOSE, tr!("Choose none"))
        .build()
        .on_press(|app: &mut App| app.chosen = None);
    let buttons = last.deeds.iter().map(|(deed, label)| {
        let deed = *deed;
        let (key, glyph) = match deed {
            Deed::Next => ("chosen next", &PLAY_NEXT),
            Deed::Queue => ("chosen queue", &QUEUE),
            Deed::Add => ("chosen add", &PLUS),
            Deed::Remove => ("chosen remove", &REMOVE),
        };
        IconButton::new(t, key, glyph, *label)
            .build()
            .on_press(move |app: &mut App, _: &mut Tx| {
                app.with_chosen(deed);
            })
    });
    let held = rune::row()
        .size(width, metrics::CHOSEN)
        .px(space::XS)
        .center_y()
        .role("toolbar")
        .label(tr!("Chosen songs"))
        .child(close)
        .child(says.mx(space::S))
        .children(buttons);
    let mut piece = group
        .piece("chosen bar", glass)
        .size(width, metrics::CHOSEN)
        .pill()
        .shown(app.chosen.is_some())
        .quick()
        .arrives()
        .child(held);
    if stand.on_player() {
        piece = piece.behind("player");
    }
    Some(
        piece
            .el()
            .pin(Some(x), None, None, Some(stand.up(app, x + width)))
            .frame_motion(motion::DEFAULT_SPATIAL),
    )
}
