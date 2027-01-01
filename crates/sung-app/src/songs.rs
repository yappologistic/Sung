//! Songs in rows: the same row in every list, and the lists themselves.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use rune::{Drag, El, PointerPress, Tx, el, icon, row, text};
use sung_assets::VOLUME;
use sung_language::tr;
use sung_model::{
    Album, CollectionId, Column, Command, Loadable, Origin, PageBody, PageRequest, Snapshot,
    Source, Track, TrackId,
};
use sung_theme::{metrics, space, type_scale};
use sung_ui::{Row, Rows, playing_bars, rows, weighed};

use crate::App;
use crate::app::{At, Overlay};
use crate::choosing::{self, Of};
use crate::columns::{self, Cells};
use crate::density::Size;
use crate::handing::handed;
use crate::headed::{Entry, Headed, head as heading_over};
use crate::jumping;
use crate::keys::{takes_out, with_ctrl};
use crate::moving::Again;
use crate::pages::words_begin;
use crate::parts::{cover, grip, mark, more_for};
use crate::sinking::sinks;
use crate::words;

/// A list of songs that something can be picked from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum List {
    /// The liked songs.
    Liked,
    /// The songs played lately.
    Played,
    /// The songs of a page.
    Page(PageRequest),
    /// The videos on the page of an artist.
    Videos(PageRequest),
}

impl List {
    /// Its songs now.
    pub(crate) fn tracks(&self, app: &App) -> Arc<[Arc<Track>]> {
        self.of(&app.now)
    }

    /// Its songs in a snapshot.
    pub(crate) fn of(&self, now: &Snapshot) -> Arc<[Arc<Track>]> {
        match self {
            Self::Liked => Arc::clone(&now.library.liked),
            Self::Played => Arc::clone(&now.library.history),
            Self::Videos(request) => match now.page(request) {
                Some(Loadable::Ready(PageBody::Artist(artist))) => Arc::clone(&artist.extra.videos),
                _ => Arc::default(),
            },
            Self::Page(request) => match now.page(request) {
                Some(Loadable::Ready(body)) => match body {
                    PageBody::Album(album) => Arc::clone(&album.tracks),
                    PageBody::Playlist(playlist) => Arc::clone(&playlist.tracks),
                    PageBody::Artist(artist) => Arc::clone(&artist.popular),
                    PageBody::Search(results) => Arc::clone(&results.tracks),
                    PageBody::Explored(page) => page.songs(),
                    PageBody::Home(_) => Arc::default(),
                },
                _ => Arc::default(),
            },
        }
    }
}

/// The album that a list is. Its songs are always shown in their own order.
fn album<'a>(app: &'a App, list: &List) -> Option<&'a Album> {
    let List::Page(request) = list else {
        return None;
    };
    match app.now.page(request) {
        Some(Loadable::Ready(PageBody::Album(album))) => Some(album),
        _ => None,
    }
}

/// The rows of a list, `row` high, with a heading over every disc of an album that has several.
fn discs(app: &App, list: &List, rows: usize, row: f32) -> Headed<u16> {
    let discs = album(app, list).map_or(&[][..], |album| &album.discs);
    let mut heads: Vec<(usize, u16)> = Vec::new();
    for (at, disc) in discs.iter().enumerate().take(rows) {
        if heads.last().is_none_or(|(_, last)| last != disc) {
            heads.push((at, *disc));
        }
    }
    Headed { heads, rows, row }
}

/// Room for "379M plays".
const PLAYS: f32 = 88.0;

/// How the rows of a list look.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Style {
    /// The pane's width.
    pub width: f32,
    /// The pane's margin.
    pub margin: f32,
    /// Shows the place on the album instead of a cover.
    pub numbered: bool,
    /// Has a grip on every row to move it by.
    pub grip: bool,
    /// The height of a row and its cover. See [`Style::sized`].
    pub size: Size,
}

impl Style {
    /// Whether artist and album stand in columns of their own.
    pub(crate) fn columns(self) -> bool {
        self.width >= metrics::COLUMNS && !self.numbered
    }

    /// The same with the rows as high as they are to be in a pane of this width.
    pub(crate) fn sized(self, app: &App) -> Self {
        let flat = self.numbered || self.columns();
        let size = if flat { app.flat_row() } else { app.tall_row() };
        Self { size, ..self }
    }
}

/// The song with this id in `tracks`: at `near` if it is still there, else wherever it is now.
fn find(tracks: &[Arc<Track>], id: &TrackId, near: usize) -> Option<usize> {
    if tracks.get(near).is_some_and(|track| track.id == *id) {
        return Some(near);
    }
    tracks.iter().position(|track| track.id == *id)
}

/// A row for a song in a list. `key` names the row for as long as the song is in the list.
pub(crate) fn song(
    app: &App,
    list: &List,
    track: &Arc<Track>,
    i: usize,
    key: &str,
    style: Style,
    cells: &Cells,
) -> El {
    let t = &app.theme();
    let (of, row_of) = (Of::List(list.clone()), choosing::row(i));
    let now = app.now.player.track.as_ref();
    let current = now.is_some_and(|now| now.id == track.id);
    let reason = app.unplayable(track);
    let reason = reason.as_deref();
    // What is on this computer or in the house plays without the internet.
    let away = app.offline() && track.source == Source::YouTube;
    let quiet = if reason.is_some() || away {
        sung_theme::state::disabled(t.on_surface_variant)
    } else {
        t.on_surface_variant
    };
    let leading = if style.numbered {
        let number = if current {
            icon(VOLUME.at(metrics::GLYPH_SMALL), metrics::GLYPH_SMALL).color(t.on_surface)
        } else {
            let place = album(app, list).map_or(i + 1, |album| album.number(i).1);
            text(place.to_string())
                .font(weighed(type_scale::tabular(type_scale::BODY_MEDIUM)))
                .color(quiet)
        };
        row().w(space::XL).justify_end().child(number).a11y_hidden()
    } else {
        let size = style.size.cover;
        let picture = cover(app, track.art.as_ref(), size);
        let bars = current.then(|| playing_bars(size, sung_theme::shape::SMALL));
        picture.children(bars)
    };
    let artist = track.artist_line();
    let plays = crate::about::plays(app, list, track);
    // Rows of one line have it beside the time, and where there is little room only its number.
    let beside = plays.as_ref().filter(|_| style.numbered || style.columns());
    let beside = beside.map(|plays| {
        let (words, width) = if style.width >= metrics::GRIP_BESIDE_TIME {
            (&**plays, PLAYS)
        } else {
            (plays.split(' ').next().unwrap_or_default(), metrics::TIME)
        };
        text(words)
            .font(weighed(type_scale::tabular(type_scale::LABEL_MEDIUM)))
            .color(quiet)
            .align(rune::Align::End)
            .w(width)
            .label(&**plays)
    });
    let mut line = Row::new(t, key, &*track.title)
        .leading(leading)
        .margin(style.margin)
        .strong(current)
        .asking(app.asks(track, |from, _| {
            from.is_some_and(|(from, at)| from == list && *at == i)
        }))
        .chosen(app.is_chosen(&of, row_of))
        .mark(app.mark_of(track))
        .dim(reason.is_some() || away);
    line = if style.columns() {
        let title = cells.shown().next().map_or(1.0, |(_, share)| share);
        line.columns(title, columns::lines(app, track, cells, reason))
    } else {
        // On an album every song has the same artist, but not the same reason.
        let artist = match &plays {
            _ if style.numbered => String::new(),
            Some(plays) => format!("{artist} \u{b7} {plays}"),
            None => artist,
        };
        line.detail(reason.map_or(artist, str::to_owned))
    };
    line = line.height(style.size.high);
    // An episode that was found does not say how long it is. The place stays, for the columns.
    let time = text(track.duration.map_or_default(words::time))
        .font(weighed(type_scale::tabular(type_scale::LABEL_MEDIUM)))
        .color(quiet)
        .align(rune::Align::End)
        .w(metrics::TIME)
        .a11y_hidden();
    let menu = {
        let (list, track) = (list.clone(), Arc::clone(track));
        move |app: &mut App, at: At| {
            app.overlay = Some(Overlay::Song {
                track: Arc::clone(&track),
                from: Some((list.clone(), i)),
                row: None,
                at,
            });
        }
    };
    let button = more_for(app, key, &track.title, menu.clone());
    // The time gives way to the grip where there is no room for both, and to the reason why a song
    // cannot be played, which would lose its last word.
    let is_crowded = style.grip || reason.is_some();
    let has_room = !is_crowded || style.width >= metrics::GRIP_BESIDE_TIME;
    let is_wanted = !style.columns() || app.columns_of(list).has(Column::Length);
    let time = (has_room && is_wanted).then_some(time);
    // The keyboard has Alt with an arrow for what the grip does.
    let grip = style.grip.then(|| {
        let (list, high) = (list.clone(), style.size.high);
        grip(t, key, &track.title).on_drag(move |app: &mut App, drag: &mut Drag, tx: &mut Tx| {
            app.carry(&list, i, high, drag, tx);
        })
    });
    let carriage = app.carriage(list, i);
    let mut line = line.lifted(carriage.held);
    for end in beside.into_iter().chain(time).chain([button]).chain(grip) {
        line = line.trailing(end);
    }
    let line = app
        .hangs(jumping::near(key, line.build()))
        .offset(0.0, carriage.by)
        .offset_motion(carriage.motion)
        .pixel_snap_offset(false)
        .paint_order(i16::from(carriage.over))
        .on_secondary_press(move |app: &mut App, at: PointerPress, _: &mut Tx| {
            menu(app, At::Point([at.x, at.y]));
        })
        .on_key({
            let (list, track) = (list.clone(), Arc::clone(track));
            move |app: &mut App, key, tx: &mut Tx| app.song_key(&list, &track, i, key, tx)
        });
    let line = handed(app, line, list, row_of, track);
    let (list, id) = (list.clone(), track.id.clone());
    line.on_press(move |app: &mut App, tx: &mut Tx| {
        if !app.choose(&of, row_of, tx.mods()) {
            app.play_from(&list, &id, i, tx);
        }
    })
}

impl App {
    /// Whether the menu that is open is that of a row with this song. `of` is told the list and
    /// the place it was opened from, and its row in the queue.
    pub(crate) fn asks(
        &self,
        track: &Track,
        of: impl Fn(Option<&(List, usize)>, Option<u64>) -> bool,
    ) -> bool {
        matches!(&self.overlay, Some(Overlay::Song { track: open, from, row, .. })
            if open.id == track.id && of(from.as_ref(), *row))
    }

    /// Plays an album or a playlist. The second half of a double click does not play it again: it
    /// would begin anew, and what was in the queue before would be two steps back and not one.
    pub(crate) fn play_group(&mut self, id: &CollectionId, shuffle: bool, tx: &mut Tx) {
        self.guard(Again::Nothing, tx);
        self.send(Command::PlayCollection {
            id: id.clone(),
            shuffle,
        });
    }

    /// Plays a list from the song that was picked. A song this build cannot play says so instead.
    /// A double click counts once, as in [`play_group`](Self::play_group).
    pub(crate) fn play_from(&mut self, list: &List, id: &TrackId, near: usize, tx: &mut Tx) {
        let shown = self.arranged(list);
        let place = find(&shown.tracks, id, near);
        let Some(start) = place.and_then(|place| shown.row_of(place)) else {
            return;
        };
        self.guard(Again::Nothing, tx);
        let collection = match list {
            List::Page(PageRequest::Collection(id)) if self.in_own_order(list) => Some(id.clone()),
            _ => None,
        };
        self.send(Command::PlayFrom {
            tracks: shown.songs(),
            start,
            origin: Origin::Collection,
            collection,
        });
    }

    /// Keys that mean something on a song: Ctrl+Enter queues it, Shift+Enter plays it next,
    /// Delete takes it out of a playlist and Alt with an arrow moves it there.
    fn song_key(
        &mut self,
        list: &List,
        track: &Arc<Track>,
        i: usize,
        key: &rune::KeyEvent,
        tx: &mut Tx,
    ) -> bool {
        use rune::Key;
        use sung_model::Edit;
        let of = Of::List(list.clone());
        if self.choosing_key(&of, choosing::row(i), key, tx) {
            return true;
        }
        match (&key.key, with_ctrl(key.mods), key.mods.shift, key.mods.alt) {
            (Key::Enter, true, false, false) => {
                self.send(Command::Enqueue(vec![Arc::clone(track)]));
            }
            (Key::Enter, false, true, false) => {
                self.send(Command::PlayNext(vec![Arc::clone(track)]));
            }
            (key, false, false, false) if takes_out(key) => {
                let Some(id) = self.editable(list) else {
                    return false;
                };
                self.send(Command::Edit(Edit::RemoveFromPlaylist {
                    id,
                    index: i,
                    track: track.id.clone(),
                }));
            }
            (Key::Up | Key::Down, false, false, true) => {
                let Some(id) = self.editable(list) else {
                    return false;
                };
                if !self.in_own_order(list) {
                    return false;
                }
                self.step_song(list, id, i, key.key == Key::Down);
            }
            _ => return false,
        }
        true
    }

    /// The playlist behind a list, if the person may change it.
    pub(crate) fn editable(&self, list: &List) -> Option<CollectionId> {
        let List::Page(request @ PageRequest::Collection(id)) = list else {
            return None;
        };
        match self.now.page(request) {
            Some(Loadable::Ready(PageBody::Playlist(playlist))) if playlist.editable => {
                Some(id.clone())
            }
            _ => None,
        }
    }
}

/// The names of the rows of a list. A song's id names its row, and the second time the same song
/// comes it gets a number too.
#[derive(Debug)]
struct Names {
    /// Which list they were worked out for: no other list has this number.
    number: u64,
    /// The places where a song comes again, and for which time.
    repeats: HashMap<usize, u32>,
}

impl Names {
    fn of(tracks: &[Arc<Track>], number: u64) -> Self {
        let mut seen = HashSet::with_capacity(tracks.len());
        let mut times: HashMap<&TrackId, u32> = HashMap::new();
        let mut repeats = HashMap::new();
        for (i, track) in tracks.iter().enumerate() {
            if !seen.insert(&track.id) {
                let times = times.entry(&track.id).or_default();
                *times += 1;
                repeats.insert(i, *times);
            }
        }
        Self { number, repeats }
    }

    fn name(&self, i: usize, track: &Track) -> String {
        match self.repeats.get(&i) {
            Some(times) => format!("song {} {times}", track.id.0),
            // Asked for every song of a list when it comes on screen, so in one piece.
            None => ["song ", &track.id.0].concat(),
        }
    }
}

/// The key of the row at place `i` of a list.
pub(crate) fn name(app: &App, list: &List, i: usize) -> String {
    let tracks = list.tracks(app);
    let names = app.names.borrow_mut().of(&tracks);
    let track = tracks.get(i);
    track.map_or_else(String::new, |track| names.name(i, track))
}

/// The names worked out for the lists drawn last. A list is told from its successor by its
/// address, which cannot be reused while it is held here.
#[derive(Debug, Default)]
pub(crate) struct NameCache {
    lists: Vec<(Songs, Rc<Names>)>,
    /// How many lists names were worked out for.
    made: u64,
}

/// A list as the engine shares it.
type Songs = Arc<[Arc<Track>]>;

/// Lists remembered: the page, the pane beside it and one more on the way out.
const LISTS: usize = 3;

impl NameCache {
    fn of(&mut self, tracks: &Arc<[Arc<Track>]>) -> Rc<Names> {
        if let Some((_, names)) = self
            .lists
            .iter()
            .find(|(kept, _)| Arc::ptr_eq(kept, tracks))
        {
            return Rc::clone(names);
        }
        if self.lists.len() == LISTS {
            self.lists.remove(0);
        }
        self.made += 1;
        let names = Rc::new(Names::of(tracks, self.made));
        self.lists.push((Arc::clone(tracks), Rc::clone(&names)));
        names
    }
}

/// Where the rows of a list stand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// On a page, whose end runs on beneath the glass there.
    Page,
    /// In a panel over it. The page may show the same songs, so these have names of their own.
    Panel,
}

impl Place {
    fn name(self, name: String) -> String {
        match self {
            Self::Page => name,
            Self::Panel => format!("panel {name}"),
        }
    }
}

/// Every song of a list, for the end of a scrolling page.
pub(crate) fn songs(app: &App, list: &List, label: &str, style: Style) -> El {
    songs_in(app, list, label, style, Place::Page)
}

/// The same for whatever scrolls at `place`.
pub(crate) fn songs_in(app: &App, list: &List, label: &str, style: Style, place: Place) -> El {
    let shown = app.arranged(list);
    let names = app.names.borrow_mut().of(&shown.tracks);
    let cells = columns::cells(app, list, style);
    let (keyed, labelled) = (shown.clone(), shown.clone());
    let key_names = Rc::clone(&names);
    let plan = Rc::new(discs(app, list, shown.len(), style.size.high));
    let (key_plan, label_plan, high_plan) = (plan.clone(), plan.clone(), plan.clone());
    let list = list.clone();
    let version = mark([(names.number, shown.order(), &plan.heads)]);
    rows(
        &place.name("songs".to_owned()),
        label,
        Rows {
            count: plan.len(),
            height: style.size.high,
            version,
            key: move |_: &App, i: usize| match key_plan.entry(i) {
                Entry::Head(disc) => format!("disc {disc}"),
                Entry::Row(row) => {
                    let track = keyed.song(row);
                    let name =
                        |track: &Arc<Track>| place.name(key_names.name(keyed.place(row), track));
                    track.map_or_else(|| row.to_string(), name)
                }
            },
            build: move |app: &App, i: usize| match plan.entry(i) {
                Entry::Head(disc) => {
                    heading_over(&app.theme(), &tr!("Disc {disc}", disc), style.margin)
                }
                Entry::Row(row) => shown.song(row).map_or_else(el, |track| {
                    let i = shown.place(row);
                    let key = place.name(names.name(i, track));
                    let line = song(app, &list, track, i, &key, style, &cells);
                    // Below covers no fade for a whole page tells the words to go.
                    if place == Place::Page && words_begin(app).is_none() {
                        sinks(app, &key, line)
                    } else {
                        line
                    }
                }),
            },
            label: move |_: &App, i: usize| match label_plan.entry(i) {
                Entry::Head(_) => String::new(),
                Entry::Row(row) => {
                    let track = labelled.song(row);
                    track.map_or_else(String::new, |track| track.title.to_string())
                }
            },
        },
    )
    .virtual_row_heights::<App, f32>(move |_, i| high_plan.height(i))
}
