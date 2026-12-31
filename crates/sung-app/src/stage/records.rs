//! The queue as records in their sleeves, in a row that runs off to both sides.
//!
//! The one that plays stands in the middle with its disc pulled out, and the disc turns as fast as
//! one does. The wheel, the arrow keys and a hand go through the others; the middle one is played by
//! a click or Enter, and after a while without either the row goes back to what plays.
//!
//! No more covers are drawn than can be seen, whatever the queue is.

use std::sync::{Arc, LazyLock};

use rune::{
    Color, Drag, El, ElementShader, Key, KeyEvent, Live, Mods, Phase, ShaderSpec, Tx, WheelEvent,
    col, el,
};
use sung_language::tr;
use sung_model::{Command, QueueItem, Scene, Status};
use sung_theme::{Theme, metrics, motion, shape, space, type_scale};
use sung_ui::{Cover, Wheel, line, ring_on};

use super::tints::{Shades, mix};
use super::{Pace, Place, ease, flying};
use crate::App;
use crate::ring::Pose;

static RECORDS: LazyLock<ShaderSpec> =
    LazyLock::new(|| ShaderSpec::new(include_str!("records.wgsl")));

/// What draws them.
pub(super) fn shader() -> ShaderSpec {
    RECORDS.clone()
}

/// How many stand on either side of the middle: as many as can be told apart.
const SIDES: usize = 4;
/// From one that is farther away than this the row only goes the last bit.
const FAR: usize = 6;
/// 33⅓ turns a minute, in radians a second.
const TURNS: f32 = std::f32::consts::TAU * 100.0 / 3.0 / 60.0;
/// How long a disc takes to two thirds of its speed, in seconds: a turntable needs about this.
const EASES: f32 = 0.45;
/// How long the row stays where it was put, in seconds.
const STAYS: f64 = 6.0;
/// The part of its speed by which a row let go counts as further on, as the page itself has it.
const THROW: f32 = 0.25;
/// The way of a hand that goes on by one record, in shares of a sleeve.
const PITCH: f32 = 0.6;
/// No record there.
const NONE: f32 = -1000.0;

/// The largest sleeve, and the least.
const SLEEVE: [f32; 2] = [420.0, 136.0];
/// The title, the artist and the gaps around them, below the sleeves.
const WORDS: f32 = 2.0 * space::XL + 56.0;
/// How much of the height of a sleeve its reflection has before the words.
const MIRROR: f32 = 0.16;

/// Where the row is and how it moves.
pub(super) struct Records {
    /// The record the row is around, and how far it has gone past it, from -0.5 to 0.5.
    middle: usize,
    off: Pose,
    /// Where it goes.
    to: usize,
    /// The queue that this counts in, and the key of the record in the middle.
    queue: Arc<[QueueItem]>,
    /// The key of the one that plays, how far its disc is out, and the same of the one before.
    plays: Option<u64>,
    out: Pose,
    played: Option<u64>,
    back: Pose,
    speed: f32,
    turned: f32,
    /// How far it had gone when a hand took it, counted from the first.
    held: Option<f32>,
    /// When it was touched last, if it is not where it is by itself.
    touched: Option<f64>,
    /// It was touched since it was looked at last.
    touch: bool,
    wheel: Wheel,
    live: Lives,
}

/// What the picture follows without being built again.
struct Lives {
    off: Live<f32>,
    out: Live<f32>,
    back: Live<f32>,
    turned: Live<f32>,
    /// Whether the picture has the sleeve in the middle, or the cover itself stands there.
    drawn: Live<f32>,
    cover: Live<f32>,
}

/// Where the sleeve in the middle stands in `room`, which begins under the controls at the top.
pub(super) fn place([wide, high]: [f32; 2]) -> Place {
    let most = SLEEVE[0]
        .min(wide * 0.46)
        .min((high - WORDS) / (1.0 + MIRROR));
    let side = most.max(SLEEVE[1]).round();
    let all = side * (1.0 + MIRROR) + WORDS;
    let top = metrics::HEADER + ((high - all) * 0.5).max(0.0);
    Place {
        // Half of the disc stands to the right of the sleeve, and the two are what is looked at.
        x: (wide * 0.5 - side * 0.10).round(),
        y: (top + side * 0.5).round(),
        side,
    }
}

/// How the covers lie in an element of this size: a large cell, a small one, and whether the three
/// large ones lie side by side.
fn cells([wide, high]: [f32; 2], side: f32) -> (f32, f32, bool) {
    let along = |long: f32, short: f32| {
        let large = side.min(long / 3.0).min(short * 0.7).floor().max(1.0);
        let small = (large * 0.6)
            .min(long / 6.0)
            .min(short - large)
            .floor()
            .max(1.0);
        (large, small)
    };
    let (row, column) = (along(wide, high), along(high, wide));
    if row.0 >= column.0 {
        (row.0, row.1, true)
    } else {
        (column.0, column.1, false)
    }
}

/// Where the cover of the record `at` from the middle lies: left, top and side.
fn cell(at: i16, (large, small, row): (f32, f32, bool)) -> [f32; 3] {
    let (run, rest, side) = if at.abs() <= 1 {
        (f32::from(at + 1) * large, 0.0, large)
    } else {
        #[expect(
            clippy::cast_possible_wrap,
            clippy::cast_possible_truncation,
            reason = "four"
        )]
        let place = if at < 0 { at + SIDES as i16 } else { at + 1 };
        (f32::from(place) * small, large, small)
    };
    if row {
        [run, rest, side]
    } else {
        [rest, run, side]
    }
}

/// How many records there are from one to another, never more than can be told.
fn between(from: usize, to: usize) -> f32 {
    let far = i16::try_from(from.abs_diff(to)).unwrap_or(i16::MAX);
    f32::from(if to < from { -far } else { far })
}

/// `at` moved by `by`, within a queue of `count`.
fn moved(at: usize, by: isize, count: usize) -> usize {
    at.saturating_add_signed(by).min(count.saturating_sub(1))
}

impl Records {
    /// At rest around what plays.
    fn around(queue: &Arc<[QueueItem]>, current: usize) -> Self {
        Self {
            middle: current,
            off: Pose::default(),
            to: current,
            queue: Arc::clone(queue),
            plays: queue.get(current).map(|item| item.key),
            out: Pose::default(),
            played: None,
            back: Pose::default(),
            speed: 0.0,
            turned: 0.0,
            held: None,
            touched: None,
            touch: false,
            wheel: Wheel::default(),
            live: Lives {
                off: Live::new(0.0),
                out: Live::new(0.0),
                back: Live::new(0.0),
                turned: Live::new(0.0),
                drawn: Live::new(0.0),
                cover: Live::new(1.0),
            },
        }
    }

    /// Another queue has come. The row stays around the record it is around, wherever that is now.
    fn follow(&mut self, queue: &Arc<[QueueItem]>) {
        if Arc::ptr_eq(&self.queue, queue) {
            return;
        }
        let key = |at: usize| self.queue.get(at).map(|item| item.key);
        let place = |key: Option<u64>| queue.iter().position(|item| Some(item.key) == key);
        let (middle, to) = (place(key(self.middle)), place(key(self.to)));
        let last = queue.len().saturating_sub(1);
        self.middle = middle.unwrap_or(self.middle).min(last);
        self.to = to.unwrap_or(self.to).min(last);
        self.queue = Arc::clone(queue);
    }

    /// Where the row is, counted from the first record.
    fn at(&self) -> f32 {
        between(0, self.middle) + self.off.at
    }

    /// Goes to another place by hand.
    fn go_to(&mut self, to: usize) {
        self.to = to;
        self.touch = true;
    }

    /// The row is `off` past the middle one, which may be so far that another one is that now.
    fn settle(&mut self) {
        let whole = self.off.at.round();
        #[expect(
            clippy::cast_possible_truncation,
            reason = "no farther than the queue is long"
        )]
        let steps = whole as isize;
        let next = moved(self.middle, steps, self.queue.len());
        self.off.at -= between(self.middle, next);
        self.middle = next;
    }
}

impl App {
    /// Goes on with the records. Returns how soon to go on again, and whether the row is around
    /// another record now or its disc is another one's.
    pub(super) fn turn_records(
        &mut self,
        clock: f64,
        seconds: f32,
        still: bool,
        rests: bool,
    ) -> (Pace, bool) {
        let queue = &self.now.queue;
        let Some(current) = queue.current.filter(|at| *at < queue.items.len()) else {
            return (Pace::Rests, self.scenery.records.take().is_some());
        };
        let travels = self.travels();
        let status = &self.now.player.status;
        let (turns, rate) = (*status == Status::Playing, self.now.player.clock.rate);
        let records = &mut self.scenery.records;
        let fresh = records.is_none();
        let records =
            records.get_or_insert_with(|| Box::new(Records::around(&queue.items, current)));
        records.follow(&queue.items);
        let was = records.middle;

        let plays = queue.items.get(current).map(|item| item.key);
        let other = plays != records.plays;
        if other {
            records.played = records.plays;
            records.back = records.out;
            records.plays = plays;
            records.out = Pose::default();
            records.touched = None;
            records.touch = false;
        }
        if std::mem::take(&mut records.touch) {
            records.touched = Some(clock);
        }
        let mut pace = Pace::Rests;
        if records.held.is_some() {
            records.touched = Some(clock);
        } else {
            match records.touched {
                Some(from) if clock < from + STAYS && records.to != current => {
                    pace = Pace::At(from + STAYS);
                }
                _ => {
                    records.touched = None;
                    records.to = current;
                }
            }
        }
        let mut moves = records.held.is_some();
        if records.held.is_none() {
            let far = records.middle.abs_diff(records.to);
            if still || far > FAR {
                // What lies between was not seen before and is not now.
                let near = if still { 0 } else { FAR };
                records.middle = if records.to > records.middle {
                    records.to - near
                } else {
                    records.to + near
                };
                records.off = Pose::default();
            }
            let way = between(records.middle, records.to);
            moves |= records.off.go(motion::DEFAULT_SPATIAL, way, seconds);
        }
        records.settle();

        let out = if still {
            records.out = Pose::still(1.0);
            records.back = Pose::default();
            false
        } else {
            let out = records.out.go(motion::DEFAULT_SPATIAL, 1.0, seconds);
            out | records.back.go(motion::DEFAULT_SPATIAL, 0.0, seconds)
        };
        let speed = if turns && !rests { TURNS * rate } else { 0.0 };
        records.speed = ease(records.speed, speed, seconds, EASES);
        records.turned = (records.turned + records.speed * seconds) % std::f32::consts::TAU;
        if records.speed != 0.0 {
            pace = Pace::Runs;
        }
        if out || moves || fresh {
            pace = Pace::Moves;
        }

        let live = &records.live;
        live.off.set(records.off.at);
        live.out.set(records.out.at);
        live.back.set(records.back.at);
        live.turned.set(records.turned);
        // The cover itself stands in the middle whenever it is at rest there or flies there.
        let stands = &self.scenery.stand;
        let there = records.middle == current && records.off.at.abs() < 1e-4;
        let there = travels || (there && stands.rests());
        live.drawn.set(if there { 0.0 } else { 1.0 });
        live.cover.set(if there { 1.0 } else { 0.0 });
        (pace, records.middle != was || other)
    }

    /// Goes through the records by hand.
    fn leaf(&mut self, by: isize) {
        if let Some(records) = &mut self.scenery.records {
            let to = moved(records.to, by, records.queue.len());
            records.go_to(to);
        }
    }

    /// Plays the record the row goes to, or pauses it if that is the one that is on.
    fn play_record(&mut self) {
        let Some(records) = &self.scenery.records else {
            return;
        };
        let Some(item) = records.queue.get(records.to) else {
            return;
        };
        if records.plays == Some(item.key) {
            self.send(Command::Toggle);
        } else {
            self.send(Command::PlayItem(item.key));
        }
    }

    /// The keys that go through the records while they are seen.
    pub(crate) fn record_key(&mut self, key: &KeyEvent) -> bool {
        if key.mods != Mods::NONE || self.scenery.records.is_none() {
            return false;
        }
        match key.key {
            Key::Left => self.leaf(-1),
            Key::Right => self.leaf(1),
            Key::Enter => self.play_record(),
            _ => return false,
        }
        true
    }

    /// A hand on the records: to the side it takes the row along, down it pulls the page.
    fn drag_records(&mut self, drag: &mut Drag, tx: &mut Tx) {
        let place = self.scenery.stand.to;
        let pitch = place.side * PITCH;
        self.hold(drag, tx);
        match drag.phase {
            Phase::Down => self.pull(drag, tx),
            Phase::Move => {
                let sideways = drag.dx.abs() > drag.dy.abs();
                let Some(records) = &mut self.scenery.records else {
                    return;
                };
                if records.held.is_none() && sideways && drag.dx.abs() >= metrics::DRAG_STARTS {
                    records.held = Some(records.at() + drag.dx / pitch);
                }
                let Some(from) = records.held else {
                    self.pull(drag, tx);
                    return;
                };
                // Beyond the ends it gives way less and less.
                let last = between(0, records.queue.len().saturating_sub(1));
                let to = from - drag.dx / pitch;
                let over = to - to.clamp(0.0, last);
                let to = to - over + over / (1.0 + over.abs() * 2.0);
                records.off = Pose::still(to - between(0, records.middle));
                records.settle();
                tx.request_poll();
            }
            Phase::Up => {
                let Some(records) = &mut self.scenery.records else {
                    return;
                };
                if records.held.take().is_some() {
                    let speed = if drag.cancelled() {
                        0.0
                    } else {
                        -drag.velocity()[0] / pitch
                    };
                    let on = (records.off.at + speed * THROW).round();
                    #[expect(clippy::cast_possible_truncation, reason = "a few records")]
                    let on = on.clamp(-20.0, 20.0) as isize;
                    records.off.speed = speed;
                    let to = moved(records.middle, on, records.queue.len());
                    records.go_to(to);
                    tx.request_poll();
                } else if drag.dx.abs().max(drag.dy.abs()) < metrics::DRAG_STARTS {
                    self.click_records(drag.window_point()[0] - place.x, place.side);
                    self.pull(drag, tx);
                } else {
                    self.pull(drag, tx);
                }
            }
        }
    }

    /// A click so far to the right of the middle: on the sleeve there it plays, on another one it
    /// brings that here.
    fn click_records(&mut self, off: f32, side: f32) {
        let far = off.abs() / side;
        if far <= 0.5 {
            self.play_record();
            return;
        }
        // The first one beside the middle ends about here, and then they stand closer.
        #[expect(clippy::cast_possible_truncation, reason = "a few sleeves in a window")]
        let steps = 1 + ((far - 1.15).max(0.0) / 0.3) as isize;
        let steps = steps.min(4);
        self.leaf(if off < 0.0 { -steps } else { steps });
    }

    /// A wheel, or fingers that go down or to the side.
    fn wheel_records(&mut self, mut turned: WheelEvent, tx: &mut Tx) -> bool {
        self.touch(tx);
        if turned.dx.abs() > turned.dy.abs() && turned.ticks.is_none() {
            turned.dy = turned.dx;
        }
        let records = self.scenery.records.as_mut();
        let steps = records.map_or(0, |records| records.wheel.steps(&turned));
        if steps != 0 {
            self.leaf(if steps > 0 { -1 } else { 1 });
            tx.request_poll();
        }
        true
    }
}

fn count(records: usize) -> f64 {
    f64::from(u32::try_from(records).unwrap_or(u32::MAX))
}

/// The ground that the records at the ends of the row go down into, and the light on them.
pub(super) fn shades(dark: bool, ground: Color, light: Color) -> Shades {
    let far = mix(Color::BLACK, ground, if dark { 0.35 } else { 0.62 });
    [far, light, far, light]
}

/// The row, and under it what the record in the middle is.
pub(super) fn view(app: &App, t: &Theme) -> El {
    let layout = app.layout.get();
    let beside = super::beside(&layout, app.full);
    let queue = &app.now.queue;
    let nobody = Records::around(&queue.items, queue.current.unwrap_or(0));
    let records = app.scenery.records.as_deref().unwrap_or(&nobody);
    // Told by this very window: what the pictures follow is told a moment later.
    let place = super::place(Scene::Records, &layout, beside);
    let size = [layout.width, layout.height];
    let cells = cells(size, place.side);
    let track_at = |at: i16| {
        let at = records.middle.checked_add_signed(isize::from(at))?;
        records.queue.get(at)
    };
    #[expect(
        clippy::cast_possible_wrap,
        clippy::cast_possible_truncation,
        reason = "four"
    )]
    let sides = SIDES as i16;
    let seen = |at: &i16| track_at(*at).is_some();
    let first = (-sides..=sides).find(seen).unwrap_or(0);
    let last = (-sides..=sides).rfind(seen).unwrap_or(0);
    let covers = (-sides..=sides).filter_map(|at| {
        let item = track_at(at)?;
        let [x, y, side] = cell(at, cells);
        let art = item.track.art.as_ref();
        let picture = art.map(|art| app.covers.get(&art.0, side, app.scale.get()));
        Some(
            Cover::new(t, picture, side)
                .radius(0.0)
                .build()
                .key(format!("record {}", item.key))
                .absolute(x, y)
                .frame_motion(rune::Anim::INSTANT),
        )
    });
    let number = |key: Option<u64>| {
        let place = (-sides..=sides).find(|at| {
            let there = track_at(*at).map(|item| item.key);
            key.is_some() && there == key
        });
        place.map_or(NONE, f32::from)
    };
    let track = app.now.player.track.as_ref();
    let art = track.and_then(|track| track.art.as_ref());
    let [ground, light, ..] = app.tints(Scene::Records, art, t.dark);
    let (large, small, row) = cells;
    let live = &records.live;
    let stand = app.scenery.stand.lives();
    let shader = ElementShader::new(&*RECORDS)
        .hide_while_compiling()
        .live_f32(&stand[0])
        .live_f32(&stand[1])
        .live_f32(&stand[2])
        .uniform_f32(if beside > 0.0 {
            layout.width - beside - space::HUGE
        } else {
            0.0
        })
        .live_f32(&live.off)
        .live_f32(&live.out)
        .live_f32(&live.turned)
        .live_f32(&live.drawn)
        .uniform_vec4([large, small, if row { 1.0 } else { 0.0 }, f32::from(first)])
        .uniform_f32(f32::from(last))
        .uniform_f32(number(records.plays))
        .uniform_f32(number(records.played))
        .live_f32(&live.back)
        .live_color(&ground)
        .live_color(&light);
    let picture = el()
        .absolute(0.0, 0.0)
        .size(size[0], size[1])
        .a11y_hidden()
        .children(covers)
        .shader(shader);
    let picture = (!app.scenery.plain.get()).then_some(picture);

    let half = place.side * 0.5;
    let cover = track.map(|track| {
        el().absolute(place.x - half, place.y - half)
            .size(place.side, place.side)
            .live_opacity(&live.cover)
            .child(flying(app, track, place.side, SLEEVE_CORNER))
    });
    let shown = records.queue.get(records.to);
    let words = shown.map(|item| {
        let high = WORDS - space::XL;
        col()
            .key(format!("record words {}", item.key))
            .transition(motion::through())
            .absolute(
                place.x + place.side * 0.10 - place.side,
                place.y + half + place.side * MIRROR,
            )
            .size(2.0 * place.side, high)
            .frame_motion(motion::DEFAULT_SPATIAL)
            .items_center()
            .child(line(
                &*item.track.title,
                type_scale::TITLE_LARGE,
                t.on_surface,
            ))
            .child(line(
                item.track.artist_line(),
                type_scale::BODY_LARGE,
                t.on_surface_variant,
            ))
    });
    // One thing for the keyboard and for who hears the page: how far along the queue it is.
    let spoken = shown.map_or_else(String::new, |item| {
        let count = records.queue.len();
        let (title, artist) = (&item.track.title, item.track.artist_line());
        tr!(
            "{number} of {count}: {title}, {artist}",
            number = records.to + 1,
            count,
            title,
            artist
        )
    });
    let control = el()
        .key("records")
        .absolute(place.x - half, place.y - half)
        .size(place.side, place.side)
        .role("slider")
        .label(tr!("Records"))
        .a11y_value(spoken)
        .range_value(
            count(records.to + 1),
            1.0,
            count(records.queue.len()).max(1.0),
        )
        .range_step(1.0)
        .description_static(tr!("Plays with Enter"))
        .focusable(true)
        .no_focus_ring()
        .on_step(|app: &mut App, steps, tx: &mut Tx| {
            app.leaf(isize::try_from(steps).unwrap_or(0));
            tx.request_poll();
        })
        .child(ring_on(t, "records", shape::EXTRA_SMALL));
    let hand = el()
        .absolute(0.0, 0.0)
        .size(size[0] - beside, size[1])
        .on_wheel(App::wheel_records)
        .on_drag(App::drag_records)
        // Within it, so that the wheel and a hand get past the control.
        .child(control);
    el().w_full()
        .h_full()
        .children(picture)
        .children(cover)
        .children(words)
        .child(hand)
}

/// The corners of a sleeve: just not sharp.
const SLEEVE_CORNER: f32 = 3.0;
