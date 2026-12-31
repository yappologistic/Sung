//! What plays next, in a pane beside the page or on the now playing page.

use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use rune::{
    Anim, Drag, DragAutoScroll, El, HasPopup, Key, KeyEvent, Phase, PointerPress, ScrollPos,
    ScrollSource, Tx, col, el, row,
};
use sung_assets::{CLOSE, MORE, REMOVE};
use sung_language::{mark, tr, trn};
use sung_model::{Command, Origin, Queue, QueueItem, Status};
use sung_theme::{Theme, metrics, motion, space, type_scale};
use sung_ui::{Aside, IconButton, Row, Rows, heading, line, playing_bars, rows};

use crate::App;
use crate::app::{At, Dragged, Face, Overlay, Requeued, Side, Swept};
use crate::carrying::makes_way;
use crate::choosing::Of;
use crate::handing::{self, Over, receives};
use crate::headed::{Entry, Headed, head};
use crate::jumping;
use crate::keys::takes_out;
use crate::parts::{Room, cover, grip, mark, more_for};
use crate::words;

/// The key of a row, on the now playing page if `full`, which slides over a pane that may show
/// the same queue.
pub(crate) fn key(row: u64, full: bool) -> String {
    let page = if full { "page " } else { "" };
    format!("{page}queue {row}")
}

/// The pane: a bar with its name, and the rows.
pub(crate) fn pane(app: &App) -> El {
    let t = &app.theme();
    let pane = col()
        .w_full()
        .h_full()
        .child(bar(t, tr!("Queue"), Some(more(t, "queue more"))))
        .child(content(app, t, false, Room::default()));
    receives(pane, |_| Over::Queue)
}

/// The bar of a side pane, with a button to close it.
pub(crate) fn bar(t: &Theme, title: &str, action: Option<El>) -> El {
    row()
        .w_full()
        .h(metrics::HEADER)
        .pl(space::L)
        .pr(space::XS)
        .center_y()
        .child(
            heading(title, type_scale::TITLE_LARGE, 1, t)
                .grow(1.0)
                .min_w(0.0),
        )
        .children(action)
        .child(
            IconButton::new(t, "close side", &CLOSE, tr!("Close"))
                .build()
                .on_press(App::close_side),
        )
}

/// What the scroll area is called, on the now playing page or beside a page.
pub(crate) fn scroll_key(full: bool) -> &'static str {
    if full {
        "page queue scroll"
    } else {
        "queue scroll"
    }
}

/// The button for what can be done with the whole queue.
fn more(t: &Theme, key: &'static str) -> El {
    IconButton::new(t, key, &MORE, tr!("More for the queue"))
        .build()
        .has_popup(HasPopup::Menu)
        .on_press(move |app: &mut App| {
            app.overlay = Some(Overlay::Queue(At::Control(key.to_owned())));
        })
}

/// The line of facts and the rows. `t` is the theme of what they stand on, `full` says that that
/// is the now playing page, where the facts scroll with the rows beneath the glass, and `room` is
/// what is left free for that glass.
pub(crate) fn content(app: &App, t: &Theme, full: bool, room: Room) -> El {
    let (items, current) = app.queued();
    let next = items.get(current.map_or(0, |at| at + 1)..);
    let next = next.unwrap_or_default();
    let mut facts = trn!(
        next.len(),
        "1 song left",
        "{count} songs left",
        count = words::grouped(next.len())
    );
    let length = words::total(next.iter().map(|item| &*item.track));
    if let Some(length) = length.filter(|_| !next.is_empty()) {
        facts = format!("{facts}, {length}");
    }
    // Only while it plays: held, the end moves away with every minute.
    if app.now.player.status == Status::Playing
        && let Some(left) = app.now.ends_in(Instant::now())
    {
        facts = tr!("{facts}, until {time}", facts, time = words::clock_in(left));
    }
    let plan = Rc::new(Plan::of(&items, current, app.tall_row().high));
    let version = mark([(mark(items.iter().map(|item| item.key)), &plan.heads)]);
    let theme = *t;
    let page = if full { "page " } else { "" };
    let list = rows(
        &format!("{page}queue"),
        tr!("Queue"),
        Rows {
            count: plan.len(),
            height: app.tall_row().high,
            version,
            key: {
                let (items, plan) = (Arc::clone(&items), Rc::clone(&plan));
                move |_: &App, i: usize| match plan.entry(i) {
                    Entry::Head(words) => format!("{page}queue {words}"),
                    Entry::Row(at) => items
                        .get(at)
                        .map_or_else(|| i.to_string(), |item| key(item.key, full)),
                }
            },
            build: {
                let (items, plan) = (Arc::clone(&items), Rc::clone(&plan));
                move |app: &App, i: usize| match plan.entry(i) {
                    Entry::Head(words) => head(&theme, tr(words), space::L)
                        .offset(0.0, plan.aside(i, app.dragged))
                        .offset_motion(motion::DEFAULT_SPATIAL),
                    Entry::Row(at) => items.get(at).map_or_else(el, |item| {
                        let aside = plan.aside(i, app.dragged);
                        let row = line_of(app, &theme, item, at, current, full, aside);
                        takes(app, &theme, row, &items, at, current)
                    }),
                }
            },
            label: {
                let (items, plan) = (Arc::clone(&items), Rc::clone(&plan));
                move |_: &App, i: usize| match plan.entry(i) {
                    Entry::Head(_) => String::new(),
                    Entry::Row(at) => items
                        .get(at)
                        .map_or_else(String::new, |item| item.track.title.to_string()),
                }
            },
        },
    )
    .virtual_row_heights::<App, f32>({
        let plan = Rc::clone(&plan);
        move |_, i| plan.height(i)
    })
    // A grip keeps its own drag, and a press that goes nowhere is still one on the row.
    .claims_drag_axis(true)
    .on_drag(move |app: &mut App, drag: &mut Drag, tx: &mut Tx| {
        let at = plan.row_under(drag.start_y);
        if let Some(item) = at.and_then(|at| items.get(at)) {
            app.sweep(item.key, drag, tx);
        }
    });
    // Rune keeps a row of a list in its place when others above it come or go, by moving the rest.
    // How far is not told, and the row that is held would not be under the pointer. Nor would it be
    // on its way there with the others.
    let list = if app.dragged.is_some_and(|dragged| dragged.changed) {
        list.no_scroll_anchor().instant_changes()
    } else {
        list
    };
    let facts = line(facts, type_scale::BODY_MEDIUM, t.on_surface_variant)
        .px(space::L)
        .pb(space::S);
    let key = scroll_key(full);
    // A swept row is dragged as well, and nothing scrolls for that.
    let drags = DragAutoScroll::default().on_pointer_drag(app.dragged.is_some());
    let around = |list| {
        let list = room.around(key, list).scroll_drag_auto_scroll(drags);
        app.lively(
            list.on_scroll_offset_state(move |app: &mut App, at: ScrollPos, tx: &mut Tx| {
                if at.source == ScrollSource::Direct {
                    app.in_queue.touch(Instant::now());
                }
                app.queue_scrolled(at.offset[1], full, tx);
            }),
        )
    };
    let pane = col().w_full().grow(1.0).min_h(0.0);
    if full {
        let facts = row()
            .w_full()
            .center_y()
            .pr(space::XS)
            .child(facts.grow(1.0).min_w(0.0))
            .child(more(t, "page queue more"));
        let list = col().w_full().pt(space::S).child(facts).child(list);
        pane.child(around(list))
    } else {
        pane.child(facts).child(around(list))
    }
}

/// The rows of the queue with the headings between them.
///
/// A heading says where songs come from, and only at the two places where that changes for good:
/// after those picked by hand, which come first, and before those added at the end to keep the
/// music going. Headings wherever it changes would cut a queue that was put together by hand to
/// pieces.
type Plan = Headed<&'static str>;

impl Plan {
    fn of(items: &[QueueItem], current: Option<usize>, row: f32) -> Self {
        let start = current.map_or(0, |at| at + 1);
        let next = items.get(start..).unwrap_or_default();
        let by_hand = next.iter().take_while(|item| item.origin == Origin::Manual);
        let by_hand = by_hand.count();
        let added = next.iter().rev();
        let added = added.take_while(|item| item.origin == Origin::Autoplay);
        let rest = next.len() - added.count();
        let mut heads = Vec::new();
        if (1..next.len()).contains(&by_hand) {
            heads.push((start, mark!("Added by you")));
            if by_hand < rest {
                heads.push((start + by_hand, mark!("Continuing")));
            }
        }
        if rest < next.len() {
            heads.push((start + rest, mark!("Added for you")));
        }
        Self {
            heads,
            rows: items.len(),
            row,
        }
    }

    /// The row at this height, if that is not a heading.
    fn row_under(&self, y: f32) -> Option<usize> {
        // From the last one that begins above it.
        let begins = |at: &usize| self.top(*at) <= y;
        let at = partition(self.rows, begins).checked_sub(1)?;
        (y < self.top(at) + self.row).then_some(at)
    }

    /// Where a row from place `from` lands that is held `by` from there: it has passed those of
    /// which it covers half.
    fn landing(&self, from: usize, by: f32) -> usize {
        let here = self.top(from) + by + self.row * 0.5;
        let above = |at: &usize| self.top(*at) <= here;
        partition(self.rows, above).saturating_sub(1)
    }

    /// How far entry `i` is drawn from its place while a row is dragged: the dragged one is under
    /// the pointer, and those it has passed have stepped aside to where it came from.
    fn aside(&self, i: usize, dragged: Option<Dragged>) -> f32 {
        let Some(dragged) = dragged else {
            return 0.0;
        };
        let (from, to) = (self.place(dragged.from), self.place(dragged.to));
        if i == from {
            dragged.by
        } else {
            makes_way(i, from, to, self.row)
        }
    }
}

/// Whether both hold the same rows, in whatever order.
fn same_rows(one: &[QueueItem], other: &[QueueItem]) -> bool {
    let keys = |items: &[QueueItem]| {
        let mut keys: Vec<u64> = items.iter().map(|item| item.key).collect();
        keys.sort_unstable();
        keys
    };
    keys(one) == keys(other)
}

/// How many of the first `count` numbers this holds for, if it holds for none after one for which
/// it does not.
fn partition(count: usize, holds: impl Fn(&usize) -> bool) -> usize {
    let (mut low, mut high) = (0, count);
    while low < high {
        let middle = low + (high - low) / 2;
        if holds(&middle) {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    low
}

/// Takes songs before or after row `at`, whichever is nearer. Before what plays there is no place
/// for them, and they go after it.
fn takes(
    app: &App,
    t: &Theme,
    row: El,
    items: &[QueueItem],
    at: usize,
    current: Option<usize>,
) -> El {
    let now = current.unwrap_or(0);
    let key = |at: usize| items.get(at.max(now)).map_or(0, |item| item.key);
    let (before, after) = (key(at.saturating_sub(1)), key(at));
    let is_last = at + 1 == items.len();
    let is_here = match &app.drop_at {
        Some(Over::Row(row)) => items.get(at).is_some_and(|item| item.key == *row),
        Some(Over::Queue) => is_last,
        _ => false,
    };
    receives(row, move |down| {
        Over::Row(if down < 0.5 { before } else { after })
    })
    .children(is_here.then(|| handing::line(t)))
}

fn line_of(
    app: &App,
    t: &Theme,
    item: &QueueItem,
    at: usize,
    current: Option<usize>,
    full: bool,
    aside: f32,
) -> El {
    let key = key(item.key, full);
    let row = item.key;
    let track = &item.track;
    let now = current == Some(at);
    let size = app.tall_row();
    let picture = cover(app, track.art.as_ref(), size.cover)
        .children(now.then(|| playing_bars(size.cover, sung_theme::shape::SMALL)));
    let menu = {
        let track = Arc::clone(track);
        move |app: &mut App, at: At| {
            app.overlay = Some(Overlay::Song {
                track: Arc::clone(&track),
                from: None,
                row: Some(row),
                at,
            });
        }
    };
    let press_menu = menu.clone();
    let button = more_for(app, &key, &track.title, press_menu);
    let grip =
        grip(t, &key, &track.title).on_drag(move |app: &mut App, drag: &mut Drag, tx: &mut Tx| {
            app.drag_row(row, at, full, drag);
            // Rune applies what a drag changes at once, and here the others are to step aside.
            tx.animated();
        });
    let played = current.is_some_and(|current| at < current);
    let mine = app.dragged.filter(|dragged| dragged.key == row);
    let held = mine.is_some();
    let reason = app.unplayable(track);
    let line = Row::new(t, &*key, &*track.title)
        .dim(played || reason.is_some())
        .detail(reason.unwrap_or_else(|| track.artist_line()))
        .height(size.high)
        .leading(picture)
        .margin(space::L)
        .strong(now)
        .asking(app.asks(track, |_, open| open == Some(row)))
        .chosen(app.is_chosen(&Of::Queue, row))
        .mark(app.mark_of(track))
        .lifted(held)
        .aside(app.swept_aside(row))
        .trailing(button)
        .trailing(grip)
        .build();
    jumping::near(&key, line)
        .offset(0.0, aside)
        // Exactly under the pointer while it is held.
        .offset_motion(if held {
            Anim::INSTANT
        } else {
            motion::DEFAULT_SPATIAL.into()
        })
        .pixel_snap_offset(false)
        .paint_order(i16::from(held))
        .on_press(move |app: &mut App, tx: &mut Tx| {
            if !app.choose(&Of::Queue, row, tx.mods()) {
                app.send(Command::PlayItem(row));
            }
        })
        .on_secondary_press(move |app: &mut App, at: PointerPress, _: &mut Tx| {
            menu(app, At::Point([at.x, at.y]));
        })
        .on_key(move |app: &mut App, key: &KeyEvent, tx: &mut Tx| app.queue_key(row, key, tx))
}

impl App {
    /// Delete takes a row out; Alt with an arrow moves it.
    fn queue_key(&mut self, row: u64, key: &KeyEvent, tx: &mut Tx) -> bool {
        if self.choosing_key(&Of::Queue, row, key, tx) {
            return true;
        }
        let down = match (&key.key, key.mods.alt) {
            (key, false) if takes_out(key) => {
                self.send(Command::RemoveItem(row));
                return true;
            }
            (Key::Up, true) => false,
            (Key::Down, true) => true,
            _ => return false,
        };
        // A key that is held comes again before the engine has answered, and before the row is
        // drawn where it was put.
        let (items, _) = self.queued();
        let Some(at) = items.iter().position(|item| item.key == row) else {
            return true;
        };
        let to = if down {
            (at + 1).min(items.len() - 1)
        } else {
            at.saturating_sub(1)
        };
        if to != at {
            self.put_row(&items, at, to);
        }
        true
    }

    /// Asks for the row at `from` of the queue as it is shown to be at `to`, and shows it there.
    fn put_row(&mut self, shown: &[QueueItem], from: usize, to: usize) {
        let Some(item) = shown.get(from) else {
            return;
        };
        self.send(Command::MoveItem { key: item.key, to });
        let mut after = shown.to_vec();
        let item = after.remove(from);
        after.insert(to.min(after.len()), item);
        let before = self.requeued.as_ref().map_or(0, |put| put.moves);
        self.requeued = Some(Requeued {
            before: Arc::clone(&self.now.queue.items),
            after: after.into(),
            moves: before + 1,
        });
        self.landing = None;
    }

    /// The queue as it is shown: with the row that was put down where it was put, even before the
    /// engine has moved it.
    ///
    /// Rune slides a row to a new place only if it is drawn before and after, and one that was
    /// carried far is gone a moment later.
    fn queued(&self) -> (Arc<[QueueItem]>, Option<usize>) {
        let queue = &self.now.queue;
        let put = self.requeued.as_ref();
        match put.filter(|put| Arc::ptr_eq(&put.before, &queue.items)) {
            Some(put) => {
                let current = queue.current.and_then(|at| put.before.get(at));
                let at = |item: &QueueItem| put.after.iter().position(|o| o.key == item.key);
                (Arc::clone(&put.after), current.and_then(at))
            }
            None => (Arc::clone(&queue.items), queue.current),
        }
    }

    /// Moves a row with the pointer that holds its grip.
    fn drag_row(&mut self, row: u64, at: usize, full: bool, drag: &Drag) {
        if self.requeued.is_some() {
            return;
        }
        let held = self.dragged.take().filter(|held| held.key == row);
        let [beside, page] = self.queue_offsets;
        let mut dragged = held.unwrap_or(Dragged {
            key: row,
            from: at,
            to: at,
            by: 0.0,
            moved: 0.0,
            full,
            scroll: [if full { page } else { beside }; 2],
            changed: false,
        });
        dragged.moved = drag.dy;
        dragged.changed = false;
        if drag.phase != Phase::Up {
            self.hold_row(dragged);
            return;
        }
        let Dragged { from, to, .. } = dragged;
        if drag.cancelled() || from == to {
            return;
        }
        let shown = Arc::clone(&self.now.queue.items);
        self.put_row(&shown, from, to);
    }

    /// Works out where a row is that is held.
    fn hold_row(&mut self, mut dragged: Dragged) {
        let queue = &self.now.queue;
        let plan = Plan::of(&queue.items, queue.current, self.tall_row().high);
        let from = plan.top(dragged.from);
        let last = plan.top(queue.items.len().saturating_sub(1));
        let [before, now] = dragged.scroll;
        dragged.by = (dragged.moved + now - before).clamp(-from, (last - from).max(-from));
        dragged.to = plan.landing(dragged.from, dragged.by);
        self.dragged = Some(dragged);
    }

    /// A queue that is opened begins at its top.
    pub(crate) fn forget_offsets(&mut self) {
        let shown = [
            self.side == Some(Side::Queue),
            self.full == Some(Face::Queue),
        ];
        for (offset, shown) in self.queue_offsets.iter_mut().zip(shown) {
            if !shown {
                *offset = 0.0;
            }
        }
    }

    /// Follows the scrolling of the queue. A row that is held stays under the pointer.
    fn queue_scrolled(&mut self, offset: f32, full: bool, tx: &mut Tx) {
        let [beside, page] = &mut self.queue_offsets;
        *(if full { page } else { beside }) = offset;
        if let Some(mut dragged) = self.dragged.filter(|dragged| dragged.full == full) {
            dragged.scroll[1] = offset;
            dragged.changed = false;
            self.hold_row(dragged);
            tx.animated();
        } else {
            tx.live_only();
        }
    }

    /// Pushes a row sideways with the pointer. Let go far enough or fast enough it leaves the
    /// queue, which can be undone, and otherwise it goes back.
    fn sweep(&mut self, key: u64, drag: &Drag, tx: &mut Tx) {
        if self.chosen.is_some() || self.dragged.is_some() || self.requeued.is_some() {
            return;
        }
        if drag.phase != Phase::Up {
            self.swept = Some(Swept {
                key,
                by: drag.dx,
                right: drag.dx > 0.0,
                until: None,
            });
            return;
        }
        let [fast, _] = drag.velocity();
        let far = drag.dx.abs() >= metrics::ASIDE;
        // Thrown the way it was pushed, and not back.
        let thrown = fast.abs() >= metrics::ASIDE_FAST && fast * drag.dx > 0.0;
        let away = !drag.cancelled() && (far || thrown);
        self.swept = Some(Swept {
            key,
            by: if away { drag.w.copysign(drag.dx) } else { 0.0 },
            right: drag.dx > 0.0,
            until: Some(tx.clock() + motion::PAGE_SECONDS),
        });
        tx.animated();
        if away {
            self.send(Command::RemoveItem(key));
        }
    }

    fn swept_aside(&self, key: u64) -> Aside {
        let swept = self.swept.filter(|swept| swept.key == key);
        let by = swept.map_or(0.0, |swept| swept.by);
        Aside {
            by,
            motion: match swept {
                Some(Swept { until: None, .. }) => Anim::INSTANT,
                _ => motion::FAST_SPATIAL.into(),
            },
            right: swept.map(|swept| swept.right),
            glyph: &REMOVE,
            enough: by.abs() >= metrics::ASIDE,
        }
    }

    /// Holds on to a row while the queue around it changes. It stays under the pointer, however far
    /// its own place has moved.
    fn keep_hold(&mut self, mut dragged: Dragged, old: &Queue) {
        let high = self.tall_row().high;
        let queue = &self.now.queue;
        let place = |item: &QueueItem| item.key == dragged.key;
        let Some(from) = queue.items.iter().position(place) else {
            return;
        };
        let top = |queue: &Queue, at| Plan::of(&queue.items, queue.current, high).top(at);
        dragged.scroll[0] += top(queue, from) - top(old, dragged.from);
        dragged.from = from;
        dragged.changed = true;
        self.hold_row(dragged);
    }

    /// Follows the queue when it is another one.
    pub(crate) fn requeue(&mut self, old: &Queue, tx: &mut Tx) {
        // The engine has answered. If that was the first of several moves, the others follow.
        let put = self.requeued.take();
        let put = put.filter(|put| put.moves > 1 && same_rows(&self.now.queue.items, &put.after));
        self.requeued = put.map(|put| Requeued {
            before: Arc::clone(&self.now.queue.items),
            moves: put.moves - 1,
            ..put
        });
        if let Some(dragged) = self.dragged.take() {
            self.keep_hold(dragged, old);
            if self.dragged.is_some() {
                // The list keeps still under it, and the others are where they belong at once.
                return;
            }
        }
        let queue = Arc::clone(&self.now.queue);
        // Rune lets a list grow and shrink on a spring only while something in it is to stay
        // where it is. That is the song that plays.
        let full = self.full.is_some();
        let Some(at) = queue.current else {
            return;
        };
        let on = queue.items.get(at).map(|item| item.key);
        if let Some(row) = on {
            tx.keep_on_screen(key(row, full));
        }
        let was = old.current.and_then(|at| old.items.get(at));
        if on != was.map(|item| item.key) && self.queue_is_free(full, tx) {
            let plan = Plan::of(&queue.items, queue.current, self.tall_row().high);
            tx.scroll_to(scroll_key(full), 0.0, plan.top(at) + above(full));
        }
    }

    /// Whether the queue is seen and nobody is at work in it: it goes along with the music then, as
    /// the words do.
    fn queue_is_free(&mut self, full: bool, tx: &Tx) -> bool {
        let shown = if full {
            self.full == Some(Face::Queue)
        } else {
            self.side_shown() == Some(Side::Queue)
        };
        let is_held = self.dragged.is_some()
            || self.swept.is_some_and(|swept| swept.until.is_none())
            || self.requeued.is_some()
            || self.chosen.is_some()
            || self.overlay.is_some();
        let by_keys = tx.focus_visible() && tx.focus_within(scroll_key(full));
        shown && !is_held && !by_keys && !self.in_queue.is_there(Instant::now())
    }
}

/// How far down the list its first row begins, less what is to stay free above the one that is on
/// when the list is opened: on the page the facts scroll with the rows.
fn above(full: bool) -> f32 {
    if full {
        metrics::TARGET - metrics::HEADER
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sung_model::Origin::{Autoplay, Collection, Manual};

    fn queue(origins: &[Origin]) -> Vec<QueueItem> {
        let track = Arc::clone(
            &sung_testkit::snapshot(sung_testkit::State::Playing)
                .queue
                .items[0]
                .track,
        );
        let items = origins.iter().zip(0..);
        let item = |(origin, key): (&Origin, u64)| QueueItem {
            key,
            track: Arc::clone(&track),
            origin: *origin,
        };
        items.map(item).collect()
    }

    #[test]
    fn headings_stand_where_songs_come_from_somewhere_else() {
        let heads =
            |origins: &[Origin], current| Plan::of(&queue(origins), current, metrics::ROW).heads;
        assert_eq!(heads(&[], None), []);
        // One kind needs no name, unless nobody asked for it.
        assert_eq!(heads(&[Collection; 3], Some(0)), []);
        assert_eq!(heads(&[Manual; 3], Some(0)), []);
        let added = |at| (at, "Added for you");
        assert_eq!(heads(&[Manual, Autoplay, Autoplay], Some(0)), [added(1)]);
        assert_eq!(
            heads(&[Collection, Manual, Collection, Autoplay], Some(0)),
            [(1, "Added by you"), (2, "Continuing"), added(3)]
        );
        assert_eq!(
            heads(&[Collection, Manual, Autoplay], Some(0)),
            [(1, "Added by you"), added(2)]
        );
        // What was played says nothing, and neither does the last song.
        assert_eq!(heads(&[Manual, Collection, Autoplay], Some(2)), []);
        // One added by itself that was moved among the others is one of them.
        assert_eq!(heads(&[Collection, Autoplay, Collection], Some(0)), []);
    }

    /// Every way to say where a row is agrees with the others, for all short queues.
    #[test]
    fn rows_and_headings_have_one_place() {
        for shape in 0..3_usize.pow(6) {
            let origins: Vec<Origin> = (0..6)
                .map(|i| [Manual, Collection, Autoplay][shape / 3_usize.pow(i) % 3])
                .collect();
            for current in [None, Some(0), Some(3), Some(5)] {
                let plan = Plan::of(&queue(&origins), current, metrics::ROW);
                let mut y = 0.0;
                let mut rows = 0;
                for i in 0..plan.len() {
                    match plan.entry(i) {
                        Entry::Head(_) => assert_eq!(plan.row_under(y + 1.0), None),
                        Entry::Row(at) => {
                            assert_eq!((at, plan.place(at)), (rows, i));
                            assert!((plan.top(at) - y).abs() < 0.01);
                            assert_eq!(plan.row_under(y + 1.0), Some(at));
                            assert_eq!(plan.landing(at, 0.0), at);
                            rows += 1;
                        }
                    }
                    y += plan.height(i);
                }
                assert_eq!(rows, 6);
                assert_eq!(plan.row_under(-1.0), None);
                assert_eq!(plan.row_under(y + 1.0), None);
                // Held at the place of another, a row lands there.
                for (from, to) in (0..6).flat_map(|from| (0..6).map(move |to| (from, to))) {
                    let by = plan.top(to) - plan.top(from);
                    assert_eq!(plan.landing(from, by), to);
                }
            }
        }
    }

    #[test]
    fn a_dragged_row_leaves_no_gap() {
        let origins = [Collection, Manual, Manual, Collection, Collection, Autoplay];
        let plan = Plan::of(&queue(&origins), Some(0), metrics::ROW);
        for (from, to) in (1..6).flat_map(|from| (1..6).map(move |to| (from, to))) {
            let dragged = Some(Dragged {
                key: 0,
                from,
                to,
                by: plan.top(to) - plan.top(from),
                moved: 0.0,
                full: false,
                scroll: [0.0; 2],
                changed: false,
            });
            let mut y = 0.0;
            let mut places: Vec<(f32, f32)> = (0..plan.len())
                .map(|i| {
                    let top = y + plan.aside(i, dragged);
                    y += plan.height(i);
                    (top, plan.height(i))
                })
                .collect();
            places.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut next = 0.0;
            for (top, height) in places {
                assert!(
                    (top - next).abs() < 0.01,
                    "from {from} to {to}: {top} {next}"
                );
                next += height;
            }
        }
        assert_eq!(plan.heads.len(), 3);
    }
}
