//! A song of a playlist that is held by its grip and put down elsewhere.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use rune::{Anim, Drag, Phase, Tx};
use sung_model::{CollectionId, Command, Edit, Snapshot, Track, TrackId};
use sung_theme::motion;

use crate::App;
use crate::arranging::Arranged;
use crate::songs::List;

/// The row that is held.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Carried {
    list: List,
    /// How high a row is.
    row: f32,
    /// The place of the last row.
    last: usize,
    /// Its place when it was picked up.
    from: usize,
    /// How far the pointer went, and how far the page was scrolled before and is now.
    moved: f32,
    scroll: [f32; 2],
}

/// A list whose rows were moved, until the engine says that they were.
///
/// It is shown in its new order from the moment the row is let go. Rune slides a row to a new place
/// only if it is drawn before and after, and one that was carried far is gone a moment later.
#[derive(Debug)]
pub(crate) struct Put {
    list: List,
    shown: Arranged,
    /// How many moves the engine has yet to answer.
    moves: usize,
}

impl Put {
    /// The same order of a list in which the engine has done one of the moves. None if that was
    /// the last, or if the list has other songs now.
    fn follow(self, tracks: Arc<[Arc<Track>]>) -> Option<Self> {
        let moves = self.moves.checked_sub(1).filter(|moves| *moves > 0)?;
        let mut places: HashMap<&TrackId, VecDeque<usize>> = HashMap::new();
        for (place, track) in tracks.iter().enumerate() {
            places.entry(&track.id).or_default().push_back(place);
        }
        let shown = self.shown.songs();
        let place = |song: &Arc<Track>| places.get_mut(&song.id)?.pop_front();
        let rows: Vec<usize> = shown.iter().map(place).collect::<Option<_>>()?;
        if rows.len() != tracks.len() {
            return None;
        }
        Some(Self {
            list: self.list,
            shown: Arranged::by(tracks, rows),
            moves,
        })
    }
}

impl Carried {
    /// How far under its place it is held, never beyond the ends of the list.
    #[expect(
        clippy::cast_precision_loss,
        reason = "a playlist is far below 16 million"
    )]
    fn by(&self) -> f32 {
        let [before, now] = self.scroll;
        let (above, under) = (self.from as f32, (self.last - self.from) as f32);
        (self.moved + now - before).clamp(-above * self.row, under * self.row)
    }

    /// Where it lands: it has passed those of which it covers half.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "between the first place and the last"
    )]
    fn to(&self) -> usize {
        (self.from as f32 + self.by() / self.row).round().max(0.0) as usize
    }
}

/// How far entry `i` steps aside, `row` high, for one that is carried from one place to another.
pub(crate) fn makes_way(i: usize, from: usize, to: usize, row: f32) -> f32 {
    if (from + 1..=to).contains(&i) {
        -row
    } else if (to..from).contains(&i) {
        row
    } else {
        0.0
    }
}

/// How a row is drawn while one is carried.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Carriage {
    /// How far from its place.
    pub by: f32,
    /// How it gets there.
    pub motion: Anim,
    /// Whether the pointer has it.
    pub held: bool,
    /// Whether it is over the others.
    pub over: bool,
}

impl App {
    /// Whether the rows of a list have a grip: a playlist the person may change, in the order it
    /// has.
    pub(crate) fn can_carry(&self, list: &List) -> bool {
        self.editable(list).is_some() && self.in_own_order(list)
    }

    /// Moves row `i`, `row` high, with the pointer that has its grip.
    pub(crate) fn carry(&mut self, list: &List, i: usize, row: f32, drag: &Drag, tx: &mut Tx) {
        if self.put(list).is_some() {
            // The places are not what they seem until the engine has answered.
            return;
        }
        let held = self.carried.take().filter(|held| held.list == *list);
        // Its place may be another by now, but not under the pointer.
        let held = held.filter(|_| drag.phase != Phase::Down);
        let scroll = self.nav.visit().map_or(0.0, |visit| visit.offset);
        let mut carried = held.unwrap_or_else(|| Carried {
            list: list.clone(),
            row,
            last: list.tracks(self).len().saturating_sub(1).max(i),
            from: i,
            moved: 0.0,
            scroll: [scroll; 2],
        });
        carried.moved = drag.dy;
        // Rune applies what a drag changes at once, and here the others are to step aside.
        tx.animated();
        if drag.phase != Phase::Up {
            self.carried = Some(carried);
        } else if !drag.cancelled() {
            self.put_down(&carried);
        }
    }

    /// Asks for the row to be where it was let go, and shows it there. If it is one of several that
    /// are chosen, all of them go there.
    fn put_down(&mut self, carried: &Carried) {
        let (from, to) = (carried.from, carried.to());
        let Some(id) = self.editable(&carried.list).filter(|_| to != from) else {
            return;
        };
        let songs = carried.list.tracks(self);
        let mut places = self.chosen_places(&carried.list);
        if !places.contains(&from) {
            places = vec![from];
        }
        // Counted without those that are taken out.
        let others = (0..songs.len()).filter(|place| *place != from).take(to);
        let to = others.filter(|place| !places.contains(place)).count();
        let mut shown: Vec<_> = (0..songs.len())
            .filter(|place| !places.contains(place))
            .collect();
        let end = shown.split_off(to.min(shown.len()));
        shown.extend(places.iter().copied().chain(end));
        let song = |place: usize| Some((place, songs.get(place)?.id.clone()));
        let rows = places.into_iter().filter_map(song).collect();
        self.send(Command::Edit(Edit::MoveRows { id, rows, to }));
        self.put = Some(Put {
            list: carried.list.clone(),
            shown: Arranged::by(songs, shown),
            moves: 1,
        });
    }

    /// Moves the song at a place of a list one place up or down. A key that is held asks again
    /// before the engine has answered, so it counts from where the song is shown.
    pub(crate) fn step_song(&mut self, list: &List, id: CollectionId, place: usize, down: bool) {
        let tracks = list.tracks(self);
        let shown = self.put(list);
        let mut rows: Vec<usize> = match shown {
            Some(shown) => (0..shown.len()).map(|row| shown.place(row)).collect(),
            None => (0..tracks.len()).collect(),
        };
        let Some(from) = rows.iter().position(|row| *row == place) else {
            return;
        };
        let to = if down {
            (from + 1).min(rows.len() - 1)
        } else {
            from.saturating_sub(1)
        };
        if to == from {
            return;
        }
        rows.swap(from, to);
        let put = self.put.as_ref().filter(|put| put.list == *list);
        let before = put.map_or(0, |put| put.moves);
        self.send(Command::Edit(Edit::MoveInPlaylist { id, from, to }));
        self.put = Some(Put {
            list: list.clone(),
            shown: Arranged::by(tracks, rows),
            moves: before + 1,
        });
        self.landing = None;
    }

    /// How a list is shown between a move and the engine's answer to it.
    pub(crate) fn put(&self, list: &List) -> Option<&Arranged> {
        let put = self.put.as_ref().filter(|put| put.list == *list)?;
        Arc::ptr_eq(&put.shown.tracks, &list.tracks(self)).then_some(&put.shown)
    }

    /// Keeps a carried row under the pointer while the page scrolls beneath it.
    pub(crate) fn carry_on(&mut self, offset: f32) {
        if let Some(carried) = &mut self.carried {
            carried.scroll[1] = offset;
        }
    }

    /// Whether a row is in somebody's hand, so that the page scrolls when it comes to its edge.
    pub(crate) fn carries(&self) -> bool {
        self.carried.is_some()
    }

    /// Lets go of a row whose list has become another one: the engine has answered, or somebody
    /// else has changed it.
    pub(crate) fn settle_carried(&mut self, before: &Snapshot) {
        let same = |list: &List| Arc::ptr_eq(&list.of(before), &list.tracks(self));
        let held = self.carried.as_ref().is_none_or(|held| same(&held.list));
        let put = self.put.as_ref().is_none_or(|put| same(&put.list));
        if !held {
            self.carried = None;
        }
        if !put {
            // Of several moves only the first may be done.
            let put = self.put.take();
            self.put = put.and_then(|put| {
                let tracks = put.list.tracks(self);
                put.follow(tracks)
            });
        }
    }

    /// How row `i` of a list is drawn.
    pub(crate) fn carriage(&self, list: &List, i: usize) -> Carriage {
        let still = Carriage {
            by: 0.0,
            motion: motion::DEFAULT_SPATIAL.into(),
            held: false,
            over: false,
        };
        let Some(carried) = self
            .carried
            .as_ref()
            .filter(|carried| carried.list == *list)
        else {
            return still;
        };
        let (from, to) = (carried.from, carried.to());
        if i != from {
            let by = makes_way(i, from, to, carried.row);
            return Carriage { by, ..still };
        }
        Carriage {
            by: carried.by(),
            // Exactly under the pointer.
            motion: Anim::INSTANT,
            held: true,
            over: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sung_model::{CollectionId, CollectionKind, PageRequest};

    fn carried(from: usize, last: usize, moved: f32) -> Carried {
        Carried {
            list: List::Page(PageRequest::Collection(CollectionId {
                kind: CollectionKind::Playlist,
                id: "p".into(),
            })),
            row: 56.0,
            last,
            from,
            moved,
            scroll: [0.0; 2],
        }
    }

    #[test]
    fn it_lands_where_it_covers_half_and_never_outside() {
        for (moved, to) in [
            (0.0, 3),
            (27.0, 3),
            (29.0, 4),
            (-29.0, 2),
            (1e9, 9),
            (-1e9, 0),
        ] {
            assert_eq!(carried(3, 9, moved).to(), to, "{moved}");
        }
        assert_eq!(carried(0, 0, 500.0).to(), 0);
        // What the page scrolls counts like what the pointer moves.
        let scrolled = Carried {
            scroll: [100.0, 212.0],
            ..carried(3, 9, 0.0)
        };
        assert_eq!(scrolled.to(), 5);
    }

    /// The rows stand on top of one another without a gap wherever one is put.
    #[test]
    fn those_it_passes_make_way() {
        for (from, to) in (0..6_u8).flat_map(|from| (0..6_u8).map(move |to| (from, to))) {
            let place = |i: u8| {
                let at = f32::from(i);
                if i == from {
                    f32::from(to)
                } else {
                    at + makes_way(i.into(), from.into(), usize::from(to), 1.0)
                }
            };
            let mut places: Vec<f32> = (0..6).map(place).collect();
            places.sort_by(f32::total_cmp);
            assert_eq!(places, [0.0, 1.0, 2.0, 3.0, 4.0, 5.0], "{from} to {to}");
        }
    }
}
