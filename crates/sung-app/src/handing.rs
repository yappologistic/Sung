//! Songs that are pulled out of a list with the pointer and given to something else: a playlist,
//! the liked songs, or the queue, at its button or between two of its rows.
//!
//! It is the short way for what the menu of a song does (M `/foundations/interaction/gestures`: a
//! gesture has another way to the same end). Of several songs that are chosen, all come along. By
//! touch a finger has to rest on the row first, because one that moves at once scrolls.

use std::sync::Arc;

use rune::{DragPayload, El, Tx, el};
use sung_model::{CollectionId, CollectionKind, Command, Edit, PageRequest, Track};
use sung_theme::{Theme, metrics, shape, space};

use crate::App;
use crate::app::liked;
use crate::choosing::Of;
use crate::songs::List;
use crate::words;

/// How thick the line is that shows where songs will be put in the queue.
const LINE: f32 = metrics::RING_OUTER;

/// What something is dragged over that would take it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Over {
    /// A folder of playlists.
    Folder(u64),
    /// A playlist, or the liked songs.
    List(CollectionId),
    /// The end of the queue.
    Queue,
    /// The place after this row of the queue.
    Row(u64),
}

/// Songs in the hand.
#[derive(Clone, Debug)]
pub(crate) struct Handed {
    songs: Vec<Arc<Track>>,
    /// The playlist they are from. It has them already.
    from: Option<CollectionId>,
    /// They were chosen, and are no longer when they are given away.
    chosen: bool,
}

impl Handed {
    /// Whether they can be put there. A smart playlist finds its songs itself.
    pub(crate) fn may_go_to(&self, over: &Over) -> bool {
        match over {
            Over::List(list) => self.from.as_ref() != Some(list) && !list.is_smart(),
            Over::Queue | Over::Row(_) => true,
            Over::Folder(_) => false,
        }
    }
}

/// The playlist that a list is.
fn playlist(list: &List) -> Option<CollectionId> {
    match list {
        List::Liked => Some(liked()),
        List::Page(PageRequest::Collection(id)) => Some(id.clone()),
        _ => None,
    }
}

/// Lets a song be pulled out of a list by its row.
pub(crate) fn handed(app: &App, row_el: El, list: &List, row: u64, track: &Arc<Track>) -> El {
    let (of, track) = (Of::List(list.clone()), Arc::clone(track));
    let count = if app.is_chosen(&of, row) {
        app.chosen_count()
    } else {
        1
    };
    let words = if count > 1 {
        words::songs(count)
    } else {
        track.title.to_string()
    };
    let from = playlist(list);
    row_el
        .on_drag_payload(move |app: &App| {
            let chosen = app.is_chosen(&of, row);
            let songs = if chosen {
                app.chosen_songs()
            } else {
                vec![Arc::clone(&track)]
            };
            let from = from.clone();
            Some(DragPayload::new(Handed {
                songs,
                from,
                chosen,
            }))
        })
        .drag_preview_label(words)
}

/// Takes songs that are dropped here. `to` says where they go, for a place in this element, given
/// as a share of its height.
pub(crate) fn receives(place: El, to: impl Fn(f32) -> Over + Clone + 'static) -> El {
    let at = |point: rune::PointerEvent| point.y / point.h.max(1.0);
    let (place_of, drop) = (to.clone(), to.clone());
    place
        .accepts_payload(move |_: &App, load| {
            let songs = load.downcast_ref::<Handed>();
            songs.is_some_and(|songs| songs.may_go_to(&place_of(0.0)))
        })
        .on_payload_hover(move |app: &mut App, hover, tx: &mut Tx| {
            let point = hover.point().filter(|_| !hover.left());
            app.hold_over(point.map(|point| to(at(point))), tx);
        })
        .on_payload_drop_as(move |app: &mut App, songs: &Handed, point, _: &mut Tx| {
            app.give(songs, drop(at(point)));
        })
}

/// Marks what would take the songs that are held over it, as `Row::taking` marks a row.
pub(crate) fn taking(t: &Theme, place: El, on: bool) -> El {
    if on {
        place
            .fill(t.secondary_container)
            .border(metrics::RING_OUTER, t.primary)
    } else {
        place
    }
}

/// The line at the foot of a row of the queue after which songs would be put.
pub(crate) fn line(t: &Theme) -> El {
    el().pin(Some(space::L), None, Some(space::L), Some(-LINE * 0.5))
        .h(LINE)
        .radius(shape::full(LINE))
        .fill(t.primary)
        .key("queue place")
        .inert()
        .a11y_hidden()
}

impl App {
    /// Notices what is under the pointer that holds something.
    pub(crate) fn hold_over(&mut self, over: Option<Over>, tx: &mut Tx) {
        if self.drop_at != over {
            self.drop_at = over;
            tx.animated();
        }
    }

    /// Puts songs where they were dropped. The hand has brought them, so no cover flies there.
    pub(crate) fn give(&mut self, handed: &Handed, to: Over) {
        let tracks = handed.songs.clone();
        self.engine.send(match to {
            Over::List(id) if id.kind == CollectionKind::Liked => {
                Command::Edit(Edit::LikeAll(tracks, true))
            }
            Over::List(id) => Command::Edit(Edit::AddToPlaylist { id, tracks }),
            Over::Queue => Command::Enqueue(tracks),
            Over::Row(row) => Command::PutAfter { row, tracks },
            Over::Folder(_) => return,
        });
        if handed.chosen {
            self.chosen = None;
        }
    }
}
