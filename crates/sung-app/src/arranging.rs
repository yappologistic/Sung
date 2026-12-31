//! The order a list of songs is shown in, and the words it is narrowed to.
//!
//! Both belong to the list. The order is kept in the settings, with how pages are laid out, and
//! the words while the program runs. Rows keep the place their song has
//! in the list itself, so what is done with a row means the same song however it is arranged.

use std::rc::Rc;
use std::sync::{Arc, Weak};

use rune::{El, HasPopup, Key, KeyEvent, TextEdit, Tx, el, row};
use sung_assets::{CHECK, CLOSE, SEARCH, SORT};
use sung_language::{tr, trn};
use sung_model::{
    CollectionKind, Command, Layout, Loadable, More, PageBody, PageRequest, Setting, Sort, Source,
    Table, Track, View, fold, has_words,
};
use sung_theme::{metrics, motion, space};
use sung_ui::{Field, IconButton, Item, message};

use crate::App;
use crate::app::{At, Overlay};
use crate::columns;
use crate::overlays::Act;
use crate::parts::id_key;
use crate::search::put;
use crate::songs::List;
use crate::sources;

/// What a list is sorted by.
pub(crate) use sung_model::SortBy as By;

/// How one list is shown.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Order {
    /// Sorted by what.
    pub by: By,
    /// The other way round.
    pub down: bool,
    /// Only songs with all of these words, folded.
    pub words: String,
}

impl Order {
    fn is_own(&self) -> bool {
        *self == Self::default()
    }
}

/// Lists whose order is kept here. The ones used last stay.
const VIEWS: usize = 32;

/// What was done to lists since Sung was opened, the newest last. It goes before what the settings
/// remember of them, which the engine takes a moment to change, and which has no words.
#[derive(Debug, Default)]
pub(crate) struct Orders(Vec<(List, Order)>);

impl Orders {
    fn of(&self, list: &List) -> Option<&Order> {
        let known = self.0.iter().find(|(known, _)| known == list);
        known.map(|(_, order)| order)
    }

    fn set(&mut self, list: &List, order: Order) {
        self.0.retain(|(known, _)| known != list);
        if self.0.len() == VIEWS {
            self.0.remove(0);
        }
        self.0.push((list.clone(), order));
    }
}

/// The name a list has among the layouts that are remembered.
pub(crate) fn name(list: &List) -> Option<String> {
    match list {
        List::Liked => Some(tr!("Liked").to_owned()),
        List::Played => Some("Played".to_owned()),
        List::Page(PageRequest::Collection(id)) => Some(id_key(id)),
        List::Page(PageRequest::Browse { source, view }) => {
            Some(sources::layout_name(*source, *view))
        }
        List::Page(_) | List::Videos(_) => None,
    }
}

/// The field to narrow a list with, while it is open.
#[derive(Debug)]
pub(crate) struct Finding {
    list: List,
    edit: TextEdit,
}

/// A list as it is shown.
#[derive(Clone, Debug)]
pub(crate) struct Arranged {
    /// The list itself.
    pub tracks: Arc<[Arc<Track>]>,
    /// The places in it that are shown, from the top. None if that is all of them in order.
    rows: Option<Rc<[usize]>>,
}

impl Arranged {
    /// A list with its songs in another order: the place of each, from the top.
    pub(crate) fn by(tracks: Arc<[Arc<Track>]>, places: Vec<usize>) -> Self {
        Self {
            tracks,
            rows: Some(places.into()),
        }
    }

    /// The places that are shown, from the top. None if that is all of them in order.
    pub(crate) fn order(&self) -> Option<&[usize]> {
        self.rows.as_deref()
    }

    /// How many rows are shown.
    pub(crate) fn len(&self) -> usize {
        self.rows
            .as_ref()
            .map_or(self.tracks.len(), |rows| rows.len())
    }

    /// The place in the list of the song in row `row`.
    pub(crate) fn place(&self, row: usize) -> usize {
        match &self.rows {
            Some(rows) => rows.get(row).copied().unwrap_or(usize::MAX),
            None => row,
        }
    }

    /// The song in row `row`.
    pub(crate) fn song(&self, row: usize) -> Option<&Arc<Track>> {
        self.tracks.get(self.place(row))
    }

    /// The row with the song at a place in the list.
    pub(crate) fn row_of(&self, place: usize) -> Option<usize> {
        match &self.rows {
            Some(rows) => rows.iter().position(|shown| *shown == place),
            None => (place < self.tracks.len()).then_some(place),
        }
    }

    /// The songs shown, from the top.
    pub(crate) fn songs(&self) -> Vec<Arc<Track>> {
        let rows = 0..self.len();
        rows.filter_map(|row| self.song(row).cloned()).collect()
    }
}

/// Lists arranged last: the page, the pane beside it, and one more on its way out.
const KEPT: usize = 3;

/// What was worked out for the lists drawn last.
#[derive(Debug, Default)]
pub(crate) struct Kept {
    lists: Vec<(Order, Arranged, Weak<Table>)>,
    /// What can be found in the songs of the list that is narrowed, folded once and not for every
    /// letter that is typed.
    said: Option<Said>,
}

/// The songs of a list and what is said of each, folded.
type Said = (Arc<[Arc<Track>]>, Rc<[String]>);

impl Kept {
    /// `table` is what is known about the songs, if that is there.
    fn of(
        &mut self,
        tracks: Arc<[Arc<Track>]>,
        order: &Order,
        table: Option<&Arc<Table>>,
    ) -> Arranged {
        let table = table.filter(|_| order.by.needs_table());
        // It keeps the address of the one it was sorted with from being that of another, and not
        // what was in it.
        let by = table.map_or_else(Weak::new, Arc::downgrade);
        self.lists
            .retain(|(known, _, with)| *known != *order || Weak::ptr_eq(with, &by));
        let same = |(known, kept, _): &&(Order, Arranged, _)| {
            known == order && Arc::ptr_eq(&kept.tracks, &tracks)
        };
        if let Some((_, kept, _)) = self.lists.iter().find(same) {
            return kept.clone();
        }
        let table = table.map(|table| &**table);
        let rows = match self.wider(&tracks, order, &by) {
            // One letter more: the songs that have it are among those that had the others.
            Some(rows) => self.narrow(&tracks, rows.iter().copied(), &order.words),
            None if order.words.is_empty() => {
                sorted(&tracks, (0..tracks.len()).collect(), order, table)
            }
            None => {
                let has = self.narrow(&tracks, 0..tracks.len(), &order.words);
                sorted(&tracks, has, order, table)
            }
        };
        if self.lists.len() == KEPT {
            self.lists.remove(0);
        }
        let arranged = Arranged {
            rows: Some(rows.into()),
            tracks,
        };
        self.lists.push((order.clone(), arranged.clone(), by));
        arranged
    }

    /// The rows of the same list, sorted the same, with fewer words to look for.
    fn wider(
        &self,
        tracks: &Arc<[Arc<Track>]>,
        order: &Order,
        by: &Weak<Table>,
    ) -> Option<Rc<[usize]>> {
        let known = self.lists.iter().rev().find(|(known, kept, with)| {
            Arc::ptr_eq(&kept.tracks, tracks)
                && Weak::ptr_eq(with, by)
                && (known.by, known.down) == (order.by, order.down)
                && order.words.starts_with(&known.words)
        });
        known.and_then(|(_, kept, _)| kept.rows.clone())
    }

    /// Those of some places that have songs with all of the words.
    fn narrow(
        &mut self,
        tracks: &Arc<[Arc<Track>]>,
        places: impl Iterator<Item = usize>,
        words: &str,
    ) -> Vec<usize> {
        let said = match &self.said {
            Some((of, said)) if Arc::ptr_eq(of, tracks) => Rc::clone(said),
            _ => {
                let said: Rc<[String]> = tracks.iter().map(|track| fold(&said(track))).collect();
                self.said = Some((Arc::clone(tracks), Rc::clone(&said)));
                said
            }
        };
        let has = |place: &usize| said.get(*place).is_some_and(|said| has_words(said, words));
        places.filter(has).collect()
    }

    /// Forgets what is only needed while a list is being narrowed.
    fn forget(&mut self) {
        self.said = None;
    }
}

/// Places in a list, sorted. Songs that are equal in what is sorted by keep their own order, the
/// other way round too, and those that say nothing about it come last.
fn sorted(
    tracks: &[Arc<Track>],
    mut places: Vec<usize>,
    order: &Order,
    table: Option<&Table>,
) -> Vec<usize> {
    if order.by == By::Own {
        if order.down {
            places.reverse();
        }
        return places;
    }
    let key = |track: &Track| {
        let mut key = Vec::new();
        let known = table.and_then(|table| table.of(&track.id));
        match order.by {
            By::Own => {}
            By::Title => spell(&track.title, &mut key),
            By::Artist => {
                spell(&track.artist_line(), &mut key);
                if !key.is_empty() {
                    key.push(END);
                    spell(album(track), &mut key);
                }
            }
            By::Album => spell(album(track), &mut key),
            By::Length => {
                if let Some(length) = track.duration {
                    key.extend(length.as_millis().to_be_bytes());
                }
            }
            By::Year => key.extend(
                known
                    .and_then(|known| known.year)
                    .map(u16::to_be_bytes)
                    .iter()
                    .flatten(),
            ),
            By::Genre => spell(
                known
                    .and_then(|known| known.genre.as_deref())
                    .unwrap_or_default(),
                &mut key,
            ),
            By::Added => key.extend(
                known
                    .and_then(|known| known.added)
                    .map(u64::to_be_bytes)
                    .iter()
                    .flatten(),
            ),
            By::Heard => key.extend(
                known
                    .and_then(|known| known.heard)
                    .map(u64::to_be_bytes)
                    .iter()
                    .flatten(),
            ),
            // No play is a number of plays too.
            By::Plays => {
                if table.is_some() {
                    key.extend(known.map_or(0, |known| known.plays).to_be_bytes());
                }
            }
            By::Stars => {
                key.extend(known.map(|known| known.stars).filter(|stars| *stars > 0));
            }
            By::Source => key.push(match track.source {
                Source::AppleMusic => 0,
                Source::Subsonic | Source::Jellyfin => 1,
                Source::YouTube => 2,
                Source::Local => 3,
            }),
        }
        key
    };
    let keyed = places
        .iter()
        .filter_map(|place| Some((key(tracks.get(*place)?), *place)));
    let mut keyed: Vec<(Vec<u8>, usize)> = keyed.collect();
    keyed.sort_by(|(a, _), (b, _)| match (a.is_empty(), b.is_empty()) {
        (false, false) if order.down => b.cmp(a),
        (false, false) => a.cmp(b),
        (a, b) => a.cmp(&b),
    });
    keyed.into_iter().map(|(_, place)| place).collect()
}

fn album(track: &Track) -> &str {
    track.album.as_ref().map_or("", |album| &*album.title)
}

/// Everything of a song that words can be found in.
fn said(track: &Track) -> String {
    format!("{} {} {}", track.title, track.artist_line(), album(track))
}

/// Before any other sign, so that a shorter name comes before a longer one that begins like it.
const END: u8 = 0;
/// Before the digits of a number, which comes before any letter.
const NUMBER: u8 = 1;

/// Writes a text so that it can be compared byte by byte and "2" comes before "10": folded, and a
/// number as how many digits it has and then those, without the zeros in front.
fn spell(text: &str, key: &mut Vec<u8>) {
    let folded = fold(text);
    let mut rest = folded.as_bytes();
    while let Some(first) = rest.first() {
        let digits = first.is_ascii_digit();
        let other = |byte: &u8| byte.is_ascii_digit() != digits;
        let end = rest.iter().position(other).unwrap_or(rest.len());
        let (piece, after) = rest.split_at(end);
        if digits {
            let zeros = piece.iter().take_while(|byte| **byte == b'0').count();
            let number = piece.get(zeros..).unwrap_or_default();
            key.push(NUMBER);
            key.extend(
                u32::try_from(number.len())
                    .unwrap_or(u32::MAX)
                    .to_be_bytes(),
            );
            key.extend(number);
        } else {
            key.extend(piece);
        }
        rest = after;
    }
}

/// Whether a list can be arranged. An album has one order, an artist's page and the results of a
/// search say what is best first, and of a server's songs only the first are here.
pub(crate) fn can(list: &List) -> bool {
    match list {
        List::Liked | List::Played => true,
        List::Page(PageRequest::Collection(id)) => {
            matches!(id.kind, CollectionKind::Playlist | CollectionKind::Liked)
        }
        List::Page(PageRequest::Browse { source, view }) => {
            (*source, *view) == (Source::Local, View::Songs)
        }
        List::Page(_) | List::Videos(_) => false,
    }
}

impl App {
    /// How a list is shown: as it was last, also when that was before Sung was closed.
    fn order_of(&self, list: &List) -> Order {
        if let Some(order) = self.orders.of(list) {
            return order.clone();
        }
        let layout = name(list).map(|name| self.now.settings.layout(&name));
        let Sort { by, down } = layout.unwrap_or_default().sort;
        Order {
            by,
            down,
            words: String::new(),
        }
    }

    /// A list as it is shown now.
    pub(crate) fn arranged(&self, list: &List) -> Arranged {
        let tracks = list.tracks(self);
        let order = self.order_of(list);
        if order.is_own() {
            let own = Arranged { tracks, rows: None };
            self.put(list).cloned().unwrap_or(own)
        } else {
            self.kept.borrow_mut().of(tracks, &order, self.table())
        }
    }

    /// What a list is sorted by, and whether from the end.
    pub(crate) fn sorting(&self, list: &List) -> (By, bool) {
        let order = self.order_of(list);
        (order.by, order.down)
    }

    /// How a list with this name is shown now, which the engine may not have yet.
    pub(crate) fn layout_shown(&self, list: &List, name: &str) -> Layout {
        let (by, down) = self.sorting(list);
        Layout {
            sort: Sort { by, down },
            columns: self.columns_of(list),
            ..self.now.settings.layout(name)
        }
    }

    /// Whether a list is shown as it is, so that its rows can be moved.
    pub(crate) fn in_own_order(&self, list: &List) -> bool {
        self.order_of(list).is_own()
    }

    /// Sorts a list, or turns it round if it is sorted by that already. What was played most or came
    /// last is on top at first, because that is what is looked for. The page stays where it is
    /// and does not follow a row.
    pub(crate) fn sort(&mut self, list: &List, by: By, tx: &mut Tx) {
        tx.keep_on_screen("sort list");
        let mut order = self.order_of(list);
        order.down = if order.by == by {
            !order.down
        } else {
            by.falls()
        };
        order.by = by;
        let sort = Sort {
            by,
            down: order.down,
        };
        self.orders.set(list, order);
        if let Some(name) = name(list) {
            let layout = Layout {
                sort,
                ..self.layout_shown(list, &name)
            };
            self.send(Command::Set(Setting::Layout(name.into(), layout)));
        }
        self.want_all(list);
    }

    fn narrow(&mut self, list: &List, words: &str) {
        let mut order = self.order_of(list);
        order.words = fold(words);
        self.orders.set(list, order);
        self.unchoose_hidden(list);
        self.want_all(list);
    }

    /// Asks for the rest of a playlist of which only the beginning is here, because what is
    /// first is not known without it.
    fn want_all(&self, list: &List) {
        if self.in_own_order(list) {
            return;
        }
        if let List::Page(request) = list
            && let Some(Loadable::Ready(PageBody::Playlist(playlist))) = self.now.page(request)
            && playlist.more == More::There
        {
            self.send(Command::More(request.clone()));
        }
    }

    /// Follows the field: what is typed narrows the list, a list that comes back brings its words
    /// along, and one that has gone takes the field with it. Returns whether anything changes.
    pub(crate) fn follow_finding(&mut self) -> bool {
        let shown = match self.list_shown() {
            Some(crate::choosing::Of::List(list)) if can(&list) => Some(list),
            _ => None,
        };
        let Some(list) = shown else {
            self.kept.get_mut().forget();
            return self.finding.take().is_some();
        };
        self.want_all(&list);
        match &self.finding {
            Some(finding) if finding.list == list => {
                let words = finding.edit.text.clone();
                if fold(&words) == self.order_of(&list).words {
                    return false;
                }
                self.narrow(&list, &words);
            }
            open => {
                let words = self.order_of(&list).words;
                if words.is_empty() && open.is_none() {
                    return false;
                }
                self.finding = (!words.is_empty()).then(|| finding(&list, &words));
            }
        }
        true
    }

    fn toggle_finding(&mut self, list: &List, tx: &mut Tx) {
        tx.keep_on_screen("find in list");
        if self.finds_in(list).is_some() {
            self.finding = None;
            self.kept.get_mut().forget();
            self.narrow(list, "");
            tx.focus_when_shown("find in list", tx.by_keys());
        } else {
            self.finding = Some(finding(list, ""));
            tx.focus_when_shown("find", false);
        }
    }

    fn finds_in(&self, list: &List) -> Option<&Finding> {
        self.finding
            .as_ref()
            .filter(|finding| finding.list == *list)
    }

    /// Closes the field with what it did. Returns whether it was open.
    pub(crate) fn stop_finding(&mut self, tx: &mut Tx) -> bool {
        let Some(list) = self.finding.as_ref().map(|finding| finding.list.clone()) else {
            return false;
        };
        self.toggle_finding(&list, tx);
        true
    }
}

fn finding(list: &List, words: &str) -> Finding {
    let mut edit = TextEdit::default();
    put(&mut edit, words, false);
    Finding {
        list: list.clone(),
        edit,
    }
}

/// The two buttons over a list that can be arranged.
pub(crate) fn buttons(app: &App, list: &List) -> Option<El> {
    if !can(list) || list.tracks(app).len() < 2 {
        return None;
    }
    let t = &app.theme();
    let order = app.order_of(list);
    let sorted = order.by != By::Own || order.down;
    let (find, sort) = (list.clone(), list.clone());
    let open = matches!(&app.overlay, Some(Overlay::Sort(..)));
    Some(
        row()
            .child(
                IconButton::new(t, "find in list", &SEARCH, tr!("Find in this list"))
                    .on(app.finds_in(list).is_some())
                    .build()
                    .on_press(move |app: &mut App, tx: &mut Tx| app.toggle_finding(&find, tx)),
            )
            .child(
                IconButton::new(t, "sort list", &SORT, tr!("Sort"))
                    .on(sorted)
                    .build()
                    .has_popup(HasPopup::Menu)
                    .expanded(open)
                    .on_press(move |app: &mut App| {
                        let at = At::Control("sort list".to_owned());
                        app.overlay = Some(Overlay::Sort(sort.clone(), at));
                    }),
            )
            .children(columns::button(app, list)),
    )
}

/// The field, if it is open, over the rows of `list`.
pub(crate) fn field(app: &App, list: &List, margin: f32) -> Option<El> {
    let t = &app.theme();
    let edit = &app.finds_in(list)?.edit;
    let found = app.arranged(list).len();
    let close = IconButton::new(t, "stop finding", &CLOSE, tr!("Close"))
        .build()
        .on_press(|app: &mut App, tx: &mut Tx| {
            app.stop_finding(tx);
        });
    let field = Field::new(t, "find", edit, tr!("Title, artist or album"))
        .glyph(&SEARCH)
        .trailing(Some(close))
        .found(
            found,
            tr!("No songs"),
            trn!(found, "1 song", "{count} songs"),
        )
        .build(|input| {
            input.on_edit(|app: &mut App| match &mut app.finding {
                Some(finding) => &mut finding.edit,
                // Cannot be typed in any more, and what is typed goes nowhere.
                None => &mut app.nowhere,
            })
            // By itself a field only lets go of the keyboard.
            .on_key_preview(|app: &mut App, key: &KeyEvent, tx: &mut Tx| {
                key.key == Key::Escape && app.stop_finding(tx)
            })
        });
    Some(
        el().key("find row")
            .w_full()
            .px(margin)
            .py(space::S)
            .child(el().w_full().max_w(metrics::FIELD_MAX).child(field))
            .transition(motion::through()),
    )
}

/// What stands in place of the rows if no song has the words.
pub(crate) fn nothing(app: &App, list: &List) -> Option<El> {
    let arranged = app.arranged(list);
    (arranged.len() == 0 && !arranged.tracks.is_empty()).then(|| {
        message(&app.theme(), tr!("No songs with these words"), None, None).py(space::HUGE)
    })
}

/// The lines of the menu.
pub(crate) fn lines(app: &App, list: &List) -> Vec<(Item, Act)> {
    let order = app.order_of(list);
    let own = match list {
        List::Liked => tr!("Recently liked"),
        List::Played => tr!("Recently played"),
        List::Page(_) | List::Videos(_) => tr!("Own order"),
    };
    let line = |by: By, key: &str, label: &str| {
        let on = order.by == by;
        let mut item = Item::new(format!("menu sort {key}"), &CHECK, label);
        if !on {
            item = Item::bare(format!("menu sort {key}"), label);
        }
        item.checked = on;
        if on && order.down != by.falls() {
            item = item.now(tr!("Reversed"));
        }
        (item, Act::Sort(list.clone(), by))
    };
    let mut lines = vec![
        line(By::Own, "own", own),
        line(By::Title, "title", tr!("Title")),
        line(By::Artist, "artist", tr!("Artist")),
        line(By::Album, "album", tr!("Album")),
        line(By::Length, "length", tr!("Length")),
    ];
    let more = columns::sorts(app, list).into_iter();
    lines.extend(more.map(|(by, name)| line(by, &name.to_lowercase(), tr(name))));
    lines
}

#[cfg(test)]
mod tests {
    use std::cmp::Ordering;
    use std::time::Duration;

    use super::*;

    fn song(title: &str, artist: &str, album: &str, seconds: Option<u64>) -> Arc<Track> {
        let mut track = Track::clone(
            &sung_testkit::snapshot(sung_testkit::State::Playing)
                .queue
                .items[0]
                .track,
        );
        track.title = title.into();
        track.artists = track
            .artists
            .iter()
            .take(1)
            .cloned()
            .map(|mut by| {
                by.name = artist.into();
                by
            })
            .collect();
        track.album = track.album.map(|mut at| {
            at.title = album.into();
            at
        });
        track.duration = seconds.map(Duration::from_secs);
        Arc::new(track)
    }

    /// The places a list shows that was never shown before.
    fn arrange(songs: &[Arc<Track>], order: &Order) -> Vec<usize> {
        shown(&mut Kept::default(), &songs.into(), order)
    }

    fn shown(kept: &mut Kept, songs: &Arc<[Arc<Track>]>, order: &Order) -> Vec<usize> {
        let list = kept.of(Arc::clone(songs), order, None);
        (0..list.len()).map(|row| list.place(row)).collect()
    }

    fn sorted(titles: &[&str], down: bool) -> Vec<String> {
        let songs: Vec<_> = titles
            .iter()
            .map(|title| song(title, "", "", None))
            .collect();
        let order = Order {
            by: By::Title,
            down,
            ..Order::default()
        };
        arrange(&songs, &order)
            .into_iter()
            .map(|at| songs[at].title.to_string())
            .collect()
    }

    #[test]
    fn titles_sort_as_a_person_does() {
        assert_eq!(
            sorted(
                &[
                    "Track 10",
                    "élan",
                    "Track 2",
                    "Zebra",
                    "Echo",
                    "track 2 live",
                    "Track"
                ],
                false
            ),
            [
                "Echo",
                "élan",
                "Track",
                "Track 2",
                "track 2 live",
                "Track 10",
                "Zebra"
            ]
        );
        // Numbers no machine can count, and no letters at all.
        let long = "9".repeat(60);
        assert_eq!(sorted(&[&long, "7", ""], false), ["7", long.as_str(), ""]);
    }

    #[test]
    fn those_without_a_length_come_last_both_ways() {
        let songs = [None, Some(30), Some(10), Some(20)].map(|length| song("a", "b", "c", length));
        let places = |down| {
            arrange(
                &songs,
                &Order {
                    by: By::Length,
                    down,
                    ..Order::default()
                },
            )
        };
        assert_eq!(places(false), [2, 3, 1, 0]);
        assert_eq!(places(true), [1, 3, 2, 0]);
    }

    #[test]
    fn an_artist_has_albums_in_order() {
        let songs = [
            song("1", "Rill", "B", None),
            song("2", "Rill Town", "A", None),
            song("3", "Rill", "A", None),
            song("4", "Rill", "B", None),
        ];
        assert_eq!(
            arrange(
                &songs,
                &Order {
                    by: By::Artist,
                    ..Order::default()
                }
            ),
            [2, 0, 3, 1]
        );
    }

    #[test]
    fn a_song_without_an_artist_comes_last() {
        let songs = [song("1", "", "A", None), song("2", "Rill", "", None)];
        for down in [false, true] {
            let by = By::Artist;
            let words = String::new();
            assert_eq!(arrange(&songs, &Order { by, down, words }), [1, 0]);
        }
    }

    /// Letter by letter, and with letters taken back, it finds what it finds all at once.
    #[test]
    fn typing_finds_what_the_whole_word_finds() {
        let names = [
            "Rill",
            "Ferns",
            "Far rill",
            "Fern 10",
            "Fern 2",
            "Drill hall",
        ];
        let mut songs: Vec<_> = names
            .iter()
            .map(|name| song(name, "Oda", "", None))
            .collect();
        let typed = [
            "f", "fe", "fer", "fern", "fern ", "fern 1", "fern", "fe", "r", "ri", "ri f",
        ];
        let mut kept = Kept::default();
        for (by, down) in [
            (By::Own, false),
            (By::Own, true),
            (By::Title, false),
            (By::Title, true),
        ] {
            for change in [false, true] {
                let list: Arc<[Arc<Track>]> = songs.clone().into();
                for words in typed {
                    let words = words.to_owned();
                    let order = Order { by, down, words };
                    assert_eq!(
                        shown(&mut kept, &list, &order),
                        arrange(&list, &order),
                        "{order:?}"
                    );
                }
                // Another list of the same length must not be taken for this one.
                if change {
                    songs.rotate_left(1);
                }
            }
        }
    }

    #[test]
    fn words_are_found_in_all_three_and_without_accents() {
        let songs = [
            song("Högalid", "Oda", "Weather", None),
            song("Ferns", "Rill", "Weather", None),
        ];
        let found = |words: &str| {
            arrange(
                &songs,
                &Order {
                    words: fold(words),
                    ..Order::default()
                },
            )
        };
        assert_eq!(found("hogalid"), [0]);
        assert_eq!(found("weather RILL"), [1]);
        assert_eq!(found("weather"), [0, 1]);
        assert_eq!(found("  "), [0, 1]);
        assert_eq!(found("weather oda ferns"), [0; 0]);
    }

    #[test]
    fn thirty_two_lists_are_remembered_and_the_oldest_goes() {
        let list = |n: usize| {
            List::Page(PageRequest::Own {
                query: n.to_string().into(),
            })
        };
        let title = Order {
            by: By::Title,
            ..Order::default()
        };
        let mut orders = Orders::default();
        for n in 0..=VIEWS {
            orders.set(&list(n), title.clone());
        }
        assert_eq!(orders.of(&list(0)), None);
        assert_eq!(orders.of(&list(1)), Some(&title));
        assert_eq!(orders.0.len(), VIEWS);
        // One put back into its own order says so: the settings may not know it yet.
        orders.set(&list(1), Order::default());
        assert_eq!(orders.of(&list(1)), Some(&Order::default()));
        assert_eq!(orders.0.len(), VIEWS);
    }

    /// Whatever the songs are called, each is there once, and turning the order round turns what
    /// can be sorted round.
    #[test]
    fn nothing_is_lost() {
        const NAMES: [&str; 6] = ["", "a", "a 2", "A 10", "\u{e9}", "b"];
        let all = NAMES.map(|name| song(name, "", "", None));
        for (shape, down) in
            (0..NAMES.len().pow(4)).flat_map(|shape| [(shape, false), (shape, true)])
        {
            let named = |i| Arc::clone(&all[shape / NAMES.len().pow(i) % NAMES.len()]);
            let songs: Vec<_> = (0..4).map(named).collect();
            let order = Order {
                by: By::Title,
                down,
                ..Order::default()
            };
            let mut places = arrange(&songs, &order);
            for pair in places.windows(2) {
                let key = |row: usize| {
                    let mut key = Vec::new();
                    spell(&songs[pair[row]].title, &mut key);
                    key
                };
                let (a, b) = (key(0), key(1));
                let order = if a.is_empty() || b.is_empty() {
                    a.is_empty().cmp(&b.is_empty())
                } else if down {
                    b.cmp(&a)
                } else {
                    a.cmp(&b)
                };
                assert_ne!(order, Ordering::Greater);
                assert!(order != Ordering::Equal || pair[0] < pair[1]);
            }
            places.sort_unstable();
            assert_eq!(places, [0, 1, 2, 3]);
        }
    }
}
