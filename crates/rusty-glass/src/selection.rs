//! A solid marker that slides over a bar of choices.
//!
//! The marker is content on the glass and not glass itself: glass on glass has nothing left to
//! show (<https://developer.apple.com/videos/play/wwdc2025/219/>). Its two edges move on their own
//! springs. The one in front is quick and the one behind is slow, so the marker stretches on its
//! way and comes together where it stops.
//!
//! A hand can take it along: the edge in front stays under the finger, and the one behind follows.
//! It stays solid while it is held. Apple's turns into glass then, and here that would be glass on
//! glass; it grows a little instead, over the edge of its row, as something that was picked up.
//!
//! What stands on the bar is laid out twice: once in the ink of the glass, and once in the ink of
//! the marker, inside the marker, which cuts it off at its own edge. So each icon changes colour
//! exactly where the marker covers it, and at no moment is there a mixed colour.

use std::fmt;
use std::rc::{Rc, Weak};

use rune::{Color, Direction, Drag, El, Live, Orientation, Phase, Tx};

use crate::components::Ground;
use crate::env::Env;
use crate::group::opposite;
use crate::motion::{self, LEAD, TRAIL, Value};
use crate::piece::{self, Axis};
use crate::stage::Stage;

/// Farthest the marker goes past the ends of the bar, in points.
const SLACK: f32 = 4.0;
/// A radius beyond any size, which Rune makes half of the shorter side.
const ROUND: f32 = 4096.0;
/// How much larger it is on every side while it is held: half of the room that Material leaves
/// around a marker of 40 on a bar of 48.
const LIFT: f32 = 2.0;
/// How far it reaches toward another choice that is pressed: the answer to a press that has not
/// ended.
const REACH: f32 = 4.0;
/// The most speed that a hand leaves to it when it lets go, in points a second. With it the marker
/// swings 8 points past its place, and not into the next choice.
const THROW: f32 = 500.0;
/// What is left of it, as a share, when it has faded enough to be somewhere else.
const FADED: f32 = 0.25;

type Make = Box<dyn Fn(&Live<Color>) -> El>;

struct Cell {
    length: f32,
    label: String,
    make: Make,
}

/// A row or column of choices with one marked. A row runs from left to right in the order it is
/// written, also where Rune mirrors what is around it, unless it
/// [follows the direction](Self::follows_direction).
///
/// ```
/// use rune::{Color, El, TextStyle, text};
/// use rusty_glass::{Glass, Selection, Stage};
///
/// struct App { glass: Stage, page: usize }
///
/// fn tabs(app: &App) -> El {
///     let mut bar = app.glass.group("tabs");
///     let tabs = bar.piece("tabs", Glass::regular(Color::WHITE, Color::BLACK));
///     let mut choices = Selection::new(&app.glass, "tabs", Some(app.page), &tabs.ink())
///         .thickness(40.0)
///         .marker(Color::BLACK, Color::WHITE);
///     for name in ["Songs", "Albums"] {
///         choices = choices.cell(96.0, name, move |ink| {
///             text(name).font(TextStyle::new(14.0, 500.0)).live_text_color(ink)
///         });
///     }
///     let choices = choices.on_choose(|app: &mut App, page, _| app.page = page);
///     let piece = tabs.pill().size(200.0, 48.0).child(choices).el();
///     bar.el(rune::row().child(piece))
/// }
/// # let _ = tabs(&App { glass: Stage::new(), page: 0 });
/// ```
pub struct Selection {
    stage: Stage,
    key: String,
    /// What the stage and Rune know it by, in the whole window.
    place: String,
    label: Option<String>,
    selected: Option<usize>,
    axis: Axis,
    follows: bool,
    /// The role of the row and that of a choice.
    roles: [&'static str; 2],
    thickness: f32,
    target: f32,
    /// Whether it gives way where there is less room than the choices want.
    yields: bool,
    radius: Option<f32>,
    fill: Color,
    on_fill: Color,
    hover: Option<Color>,
    ring: Option<Color>,
    ink: Live<Color>,
    cells: Vec<Cell>,
}

impl fmt::Debug for Selection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Selection")
            .field("key", &self.key)
            .field("selected", &self.selected)
            .field("cells", &self.cells.len())
            .finish_non_exhaustive()
    }
}

impl Selection {
    /// Choices on a piece whose ink is `ink`. `selected` counts from 0. `None` marks nothing. `key`
    /// tells it from every other selection of the window, also from those in other groups.
    pub fn new(stage: &Stage, key: &str, selected: Option<usize>, ink: &Live<Color>) -> Self {
        Self {
            stage: stage.clone(),
            key: key.to_owned(),
            place: key.to_owned(),
            label: None,
            selected,
            axis: Axis::X,
            follows: false,
            roles: ["radiogroup", "radio"],
            thickness: 40.0,
            target: 0.0,
            yields: false,
            radius: None,
            fill: Color::WHITE,
            on_fill: Color::BLACK,
            hover: None,
            ring: None,
            ink: ink.clone(),
            cells: Vec::new(),
        }
    }

    /// The name it has in the window, where its key is only its own in a group.
    pub(crate) fn known_as(mut self, place: String) -> Self {
        self.place = place;
        self
    }

    /// The choices are places to go to, and not values: what Material says to a screen reader for
    /// its bar and its rail (`Role.Tab` in Compose's `NavigationBar.kt` and `NavigationRail.kt`).
    pub(crate) fn places(mut self) -> Self {
        self.roles = ["tablist", "tab"];
        self
    }

    /// The row is as long as what it lies in and no longer than its choices, which become shorter
    /// together. What `make` gives has to do with less room than its cell has.
    pub(crate) fn yields(mut self) -> Self {
        self.yields = true;
        self
    }

    /// Name of the whole bar for screen readers.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The choices stand under each other.
    #[must_use]
    pub fn vertical(mut self) -> Self {
        self.axis = Axis::Y;
        self
    }

    /// The row begins where a line does: with the first choice at the right where the view is laid
    /// out from right to left ([`El::dir`](rune::El::dir)). The keys turn with it. `make` of a
    /// [`cell`](Self::cell) is called three times then. A column stands as it does, and what `make`
    /// returns is laid out in that direction.
    #[must_use]
    pub fn follows_direction(mut self) -> Self {
        self.follows = true;
        self
    }

    /// Height of a row, width of a column, in points.
    #[must_use]
    pub fn thickness(mut self, points: f32) -> Self {
        self.thickness = piece::length(points);
        self
    }

    /// How far across a choice answers a press, if that is more than the thickness. The piece has
    /// to be as large.
    #[must_use]
    pub fn target(mut self, points: f32) -> Self {
        self.target = piece::length(points);
        self
    }

    /// Corner radius of the marker. Half its shorter side without this.
    #[must_use]
    pub fn radius(mut self, points: f32) -> Self {
        self.radius = Some(piece::length(points));
        self
    }

    /// Colour of the marker and of what it covers. `fill` has to be opaque: the choice under it is
    /// there twice, once in each ink, and a translucent marker would show both.
    /// [`Env::chosen`](crate::Env::chosen) gives such a pair for a glass.
    #[must_use]
    pub fn marker(mut self, fill: Color, ink: Color) -> Self {
        self.fill = fill;
        self.on_fill = ink;
        self
    }

    /// Colour under a choice that the pointer is over, in the shape of the marker: an answer before
    /// the press, as [`material3::state`](crate::material3::state) describes it. It has to be
    /// opaque. [`Env::fill`](crate::Env::fill) with the share
    /// [`HOVER`](crate::material3::state::HOVER) gives it. On the marked choice the marker answers
    /// with a layer of its own ink. A finger does not hover.
    #[must_use]
    pub fn hover(mut self, fill: Color) -> Self {
        self.hover = Some(fill);
        self
    }

    /// Colour of the focus ring, which lies on the glass around a choice: the ink of the glass.
    /// [`Env::ink_at`](crate::Env::ink_at) gives it. [`Env::ring`](crate::Env::ring) is made for the
    /// page and may not show here, so without this there is a second stroke in its opposite.
    #[must_use]
    pub fn ring(mut self, color: Color) -> Self {
        self.ring = Some(color);
        self
    }

    /// Adds a choice, `length` points long. `make` builds what stands in it and is called twice,
    /// once for each ink. It must give the same layout both times. `label` is for screen readers.
    /// A length of less than nothing, or that is no number, is no room.
    #[must_use]
    pub fn cell(
        mut self,
        length: f32,
        label: impl Into<String>,
        make: impl Fn(&Live<Color>) -> El + 'static,
    ) -> Self {
        self.cells.push(Cell {
            length: piece::length(length),
            label: label.into(),
            make: Box::new(make),
        });
        self
    }

    /// The element. `choose` is told which choice was pressed, or reached with an arrow key, or
    /// where the marker was let go: a hand can take it along the row.
    #[must_use = "an element is there only where the view lays it out"]
    pub fn on_choose<S: 'static>(self, choose: impl Fn(&mut S, usize, &mut Tx) + 'static) -> El {
        let choose = Rc::new(choose);
        let row = Row::new(self.cells.iter().map(|c| c.length));
        let total = row.total;
        let span = self.selected.and_then(|index| row.span(index));
        let (axis, thickness, on_fill) = (self.axis, self.thickness, self.on_fill);
        let row = Rc::new(row);
        let (lives, alive, home) = self.stage.marker(&self.place, |marker, env| {
            marker.aim((axis, thickness, total), span, on_fill, env);
            let (lives, alive) = marker.hold();
            (lives, alive, marker.base)
        });
        let (ring, inverse) = match self.ring {
            Some(ring) => (ring, None),
            None => (self.stage.env().ring, Some(opposite(self.stage.env().ring))),
        };
        let yields = self.yields;
        // All that is as long as the row, whatever that is in the end.
        let along = move |el: El, across: f32| match (axis, yields) {
            (Axis::X, false) => el.size(total, across),
            (Axis::Y, false) => el.size(across, total),
            (Axis::X, true) => el.w(total).max_w_full().h(across),
            (Axis::Y, true) => el.h(total).max_h_full().w(across),
        };
        let part = move |length: f32, across: f32| {
            let part = match axis {
                Axis::X => rune::row().size(length, across),
                Axis::Y => rune::row().size(across, length),
            };
            let part = part
                .items_center()
                .justify_center()
                // One less goes with the bar, or it would fade outside the shorter one.
                .transition(rune::Transition::none());
            if yields {
                part.min_w(0.0).min_h(0.0).shrink()
            } else {
                part
            }
        };
        let line = || match axis {
            Axis::X => along(rune::row(), thickness),
            Axis::Y => along(rune::col(), thickness),
        };
        let place = |cell: &Cell| part(cell.length, thickness);
        let short = self
            .cells
            .iter()
            .fold(thickness, |least, cell| least.min(cell.length));
        let radius = self.radius.unwrap_or(short * 0.5);

        // Shares its hover with the choice that takes the presses, which lies on top of everything.
        let hovers = |index: usize| format!("{}/{index}/hover", self.place);
        let answers = self.hover.map(|fill| {
            line()
                .absolute(0.0, 0.0)
                .a11y_hidden()
                .children(self.cells.iter().enumerate().map(|(index, cell)| {
                    let place = place(cell);
                    place
                        .hover_group_shared(hovers(index))
                        .hover_group_pointer()
                        .child(
                            rune::el()
                                .w_full()
                                .h_full()
                                .radius(radius)
                                .fill(Color::TRANSPARENT)
                                .group_fill(fill),
                        )
                }))
        });
        let below = line().children(
            self.cells
                .iter()
                .map(|c| place(c).child((c.make)(&self.ink))),
        );
        // The marker lies over that, and has a layer of its own while the pointer is on its choice.
        let [answer, _] = Ground::answers((self.fill, self.on_fill));
        let marked = self.hover.and(self.selected).map(hovers);
        // The layout puts the marker on the choice in force, by shares of the row and not by points,
        // so it is there in every row and from the first frame on. The live values move it away.
        let part_of = move |[before, after]: [f32; 2], whole: f32| {
            let (before, after) = (Some(before / whole), Some(after / whole));
            match axis {
                Axis::X => rune::el().pin_frac(before, Some(0.0), after, Some(0.0)),
                Axis::Y => rune::el().pin_frac(Some(0.0), before, Some(0.0), after),
            }
        };
        let marker = |way: &WayLives, [before, after]: [f32; 2]| {
            let own = (total - before - after).max(1.0);
            let covered = part_of([-before, -after], own)
                .unmirrored()
                .live_offset(&way.shift)
                .child(
                    line().children(
                        self.cells
                            .iter()
                            .map(|c| place(c).child((c.make)(&lives.ink))),
                    ),
                );
            part_of([before, after], total.max(1.0))
                .unmirrored()
                // Rune would take its place in the layout there on a spring, against the live values.
                .instant_changes()
                // It glides, and does not go from pixel to pixel.
                .pixel_snap(false)
                .origin(0.0, 0.0)
                .live_offset(&way.offset)
                .live_w_frac(&way.wide)
                .live_h_frac(&way.high)
                .live_opacity(&lives.opacity)
                .fill(self.fill)
                // While it stretches a pill stays one.
                .clip_rounded(self.radius.unwrap_or(ROUND))
                // The same edge again: Rune's check for what stands out of its place knows only this
                // way to cut something off.
                .clip_x()
                .a11y_hidden()
                // Not inert, or it would not hover either. The choices lie on top of it and take
                // the presses.
                .children(marked.clone().map(|group| {
                    // The marker has no size in the layout. This is larger than it ever gets.
                    line()
                        .absolute(0.0, 0.0)
                        .hover_group_shared(group)
                        .hover_group_pointer()
                        .child(
                            rune::el()
                                .size(total.max(thickness), total.max(thickness))
                                .fill(Color::TRANSPARENT)
                                .group_fill(answer),
                        )
                }))
                .child(covered.inert())
        };
        let follows = self.follows && axis == Axis::X;
        let marker = if follows {
            let turned = marker(&lives.backward, [home[1], home[0]]);
            either([marker(&lives.forward, home), turned])
        } else {
            marker(&lives.forward, home)
        };
        let (stage, known) = (self.stage.clone(), self.place.clone());
        let below = below.on_layout_any_exact(move |[_, _, wide, high], tx| {
            // Holds the marker in the stage for as long as this element is there.
            let _: &Rc<()> = &alive;
            if yields {
                let room = if axis == Axis::X { wide } else { high };
                stage.marker(&known, |marker, _| marker.has(room));
            }
            tx.live_only();
        });
        // One stop for Tab. The arrow keys go from choice to choice and choose, which is what a
        // group of radio buttons does everywhere, and tabs whose page is there at once
        // (https://www.w3.org/WAI/ARIA/apg/patterns/tabs/).
        let [group, choice] = self.roles;
        let target = self.target.max(thickness);
        let beyond = (thickness - target) * 0.5;
        let mut keys = match axis {
            Axis::X => along(rune::row().absolute(0.0, beyond), target),
            Axis::Y => along(rune::col().absolute(beyond, 0.0), target),
        };
        let (stage, known, selected) = (self.stage.clone(), self.place.clone(), self.selected);
        let (carried, chosen) = (Rc::clone(&row), Rc::clone(&choose));
        keys = keys
            .on_drag(move |state: &mut S, drag, tx| {
                let on = stage.marker(&known, |marker, _| carry(marker, &carried, axis, drag));
                if let Some(index) = on.filter(|on| Some(*on) != selected) {
                    chosen(state, index, tx);
                }
            })
            // A press is one on a choice until it moves along the row.
            .claims_drag_axis(axis == Axis::X)
            .role(group)
            .orientation(match axis {
                Axis::X => Orientation::Horizontal,
                Axis::Y => Orientation::Vertical,
            })
            .focus_group()
            .children(self.cells.iter().enumerate().map(|(index, cell)| {
                let choose = choose.clone();
                let (stage, place_of) = (self.stage.clone(), self.place.clone());
                let pressed = row.span(index);
                let press = move |down: bool, _: &mut Tx| {
                    stage.marker(&place_of, |marker, _| marker.press(pressed.filter(|_| down)));
                };
                let key = format!("{}/{index}", self.key);
                let reach = part(cell.length, target);
                // The ring goes around what the marker would cover and not around the target.
                let ringed = match axis {
                    Axis::X => rune::el().w_full().h(thickness),
                    Axis::Y => rune::el().h_full().w(thickness),
                };
                let ringed = ringed
                    .radius(radius)
                    .inert()
                    .a11y_hidden()
                    .focus_ring(2.0, 0.0, ring)
                    .children(inverse.map(|inverse| {
                        // Around the first: inside of it the marker may have its colour.
                        let stroke = rune::el().w_full().h_full().radius(radius);
                        stroke.focus_ring(1.0, 2.0, inverse)
                    }));
                let reach = if self.hover.is_some() {
                    reach
                        .hover_group_shared(hovers(index))
                        .hover_group_pointer()
                } else {
                    reach
                };
                let chosen = self.selected == Some(index);
                let reach = if choice == "radio" {
                    reach.checked(chosen)
                } else {
                    reach
                };
                reach
                    .child(ringed)
                    .key(key)
                    .label(cell.label.clone())
                    .role(choice)
                    .focus_selected(chosen)
                    .focusable(true)
                    .press_on_return()
                    .no_focus_ring()
                    .on_pressing_change_any(press)
                    .on_press(move |state: &mut S, tx: &mut Tx| choose(state, index, tx))
            }));
        if let Some(label) = self.label {
            keys = keys.label(label);
        }
        if !follows {
            // The keys of a column go down it whichever way words run.
            keys = keys.dir(Direction::Ltr);
        }
        // The first two are pictures of the third, which has the names and takes the presses.
        let whole = if self.follows {
            line()
        } else {
            // The marker is placed from the left, so nothing here may be mirrored.
            line().dir(Direction::Ltr)
        };
        whole
            .children(answers)
            .child(
                below
                    .absolute(0.0, 0.0)
                    .pixel_snap(false)
                    .inert()
                    .a11y_hidden(),
            )
            .child(marker)
            .child(keys)
    }
}

/// `forward` where Rune lays out from left to right and `backward` where it does from right to left,
/// each as large as what this lies in and placed from the left.
///
/// Live values are not mirrored, and nobody is told the direction before the frame after the one
/// that is laid out by it. So both are there, side by side, in a window through which one of them is
/// seen. The layout itself puts the right one there, in the very first frame too.
pub(crate) fn either([forward, backward]: [El; 2]) -> El {
    // The marker goes past the ends of the row by that much.
    let half = |marker: El| {
        let row = rune::el().pin(Some(SLACK), Some(0.0), Some(SLACK), Some(0.0));
        rune::el().w_frac(0.5).h_full().child(row.child(marker))
    };
    rune::el()
        .pin(Some(-SLACK), Some(0.0), Some(-SLACK), Some(0.0))
        .clip_x()
        .a11y_hidden()
        .child(
            rune::row()
                .absolute(0.0, 0.0)
                .unmirrored()
                .w_frac(2.0)
                .h_full()
                .child(half(forward))
                .child(half(backward)),
        )
}

/// The lengths of the choices, one after the other.
#[derive(Debug)]
struct Row {
    /// Where each begins and ends.
    spans: Vec<[f32; 2]>,
    total: f32,
}

impl Row {
    fn new(lengths: impl Iterator<Item = f32>) -> Self {
        let mut total = 0.0;
        let spans = lengths
            .map(|length| {
                let from = total;
                total += length;
                [from, total]
            })
            .collect();
        Self { spans, total }
    }

    fn span(&self, index: usize) -> Option<[f32; 2]> {
        self.spans.get(index).copied()
    }

    /// The choice at this point, or the one nearest to it.
    fn at(&self, along: f32) -> Option<usize> {
        let last = self.spans.len().checked_sub(1)?;
        Some(
            self.spans
                .partition_point(|span| span[1] <= along)
                .min(last),
        )
    }

    /// Where a marker is that is held with its middle at this point: as long as the choices around
    /// it, and past the first and the last one no farther than it can give way.
    fn held(&self, middle: f32) -> Option<[f32; 2]> {
        let centre = |[low, high]: [f32; 2]| f32::midpoint(low, high);
        let (first, last) = (*self.spans.first()?, *self.spans.last()?);
        let within = middle.clamp(centre(first), centre(last));
        let past = SLACK * ((middle - within) / (4.0 * SLACK)).tanh();
        let after = self.spans.partition_point(|span| centre(*span) < within);
        let next = self.span(after).unwrap_or(last);
        let before = after.checked_sub(1).and_then(|at| self.span(at));
        let before = before.unwrap_or(next);
        let way = centre(next) - centre(before);
        let share = if way > 0.0 {
            (within - centre(before)) / way
        } else {
            0.0
        };
        let [from, to] = [before, next].map(|[low, high]| high - low);
        let length = from + (to - from) * share;
        let half = length * 0.5;
        Some([within + past - half, within + past + half])
    }
}

/// One event of a drag along the row. Returns the choice it ends on.
///
/// The hand has the marker from its first move on, and not from the press: when a dialog covers the
/// row in the moment of a press, Rune can tell of the end of it first and then of its beginning, and
/// a marker held from there would never be let go.
fn carry(marker: &mut Marker, row: &Row, axis: Axis, drag: &mut Drag) -> Option<usize> {
    // As if there were room for all of it. No hand is on a bar of no length.
    let share = marker.share().max(0.01);
    let [across, down] = drag.velocity().map(|points| points / share);
    let along = |x: f32, y: f32| match (axis, drag.direction()) {
        (Axis::X, Direction::Rtl) => row.total - x / share,
        (Axis::X, _) => x / share,
        (Axis::Y, _) => y / share,
    };
    let speed = match (axis, drag.direction()) {
        (Axis::X, Direction::Rtl) => -across,
        (Axis::X, _) => across,
        (Axis::Y, _) => down,
    };
    let (from, to) = (along(drag.start_x, drag.start_y), along(drag.x, drag.y));
    match drag.phase {
        Phase::Down => None,
        Phase::Move => {
            if marker.hand != Hand::Holds {
                drag.data = marker.grab(from);
                marker.lead(row.held(from - drag.data)?, false);
            }
            marker.lead(row.held(to - drag.data)?, true);
            None
        }
        Phase::Up => {
            let on = row.at(to - drag.data).filter(|_| !drag.cancelled());
            marker.let_go(on.and_then(|on| row.span(on)), speed);
            on
        }
    }
}

/// Where the marker is, from its place in the layout and as a share of its size there, and how far
/// back what it covers goes in it.
#[derive(Clone, Debug)]
struct WayLives {
    offset: Live<[f32; 2]>,
    wide: Live<f32>,
    high: Live<f32>,
    shift: Live<[f32; 2]>,
}

impl WayLives {
    fn new() -> Self {
        Self {
            offset: Live::new([0.0; 2]),
            wide: Live::new(1.0),
            high: Live::new(1.0),
            shift: Live::new([0.0; 2]),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct MarkerLives {
    /// In a row that runs to the right, or down, and in one that runs to the left.
    forward: WayLives,
    backward: WayLives,
    opacity: Live<f32>,
    ink: Live<Color>,
}

/// What a hand does with a marker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hand {
    Away,
    /// A choice is pressed.
    Presses,
    /// The marker is held, and goes where the hand goes.
    Holds,
}

/// The marker of one selection, across frames.
#[derive(Debug)]
pub(crate) struct Marker {
    key: Rc<str>,
    alive: Weak<()>,
    axis: Axis,
    thickness: f32,
    /// Length of the whole bar, as the choices want it.
    total: f32,
    /// How long it was laid out. All places here are those it would have at its own length.
    room: f32,
    /// What the layout leaves before and after it.
    base: [f32; 2],
    low: Value,
    high: Value,
    /// Whether the marker goes toward higher positions, so that its high edge leads.
    onward: bool,
    shown: Value,
    /// Where the view wants it.
    home: Option<[f32; 2]>,
    hand: Hand,
    lift: Value,
    /// How far it reaches toward a choice that is pressed, back or onward, in points.
    toward: Value,
    /// Nothing travels but what a hand moves.
    calm: bool,
    lives: MarkerLives,
}

impl Marker {
    pub(crate) fn new(key: &str) -> Self {
        Self {
            key: key.into(),
            alive: Weak::new(),
            axis: Axis::X,
            thickness: 0.0,
            total: 0.0,
            room: f32::INFINITY,
            base: [0.0; 2],
            low: Value::resting(0.0),
            high: Value::resting(0.0),
            onward: true,
            shown: Value::resting(0.0),
            home: None,
            hand: Hand::Away,
            lift: Value::resting(0.0),
            toward: Value::resting(0.0),
            calm: false,
            lives: MarkerLives {
                forward: WayLives::new(),
                backward: WayLives::new(),
                opacity: Live::new(0.0),
                ink: Live::new(Color::BLACK),
            },
        }
    }

    pub(crate) fn is(&self, key: &str) -> bool {
        &*self.key == key
    }

    pub(crate) fn alive(&self) -> bool {
        self.alive.strong_count() > 0
    }

    fn hold(&mut self) -> (MarkerLives, Rc<()>) {
        let alive = self.alive.upgrade().unwrap_or_default();
        self.alive = Rc::downgrade(&alive);
        (self.lives.clone(), alive)
    }

    fn aim(
        &mut self,
        (axis, thickness, total): (Axis, f32, f32),
        span: Option<[f32; 2]>,
        ink: Color,
        env: &Env,
    ) {
        let first = !self.alive();
        self.axis = axis;
        self.thickness = thickness;
        self.total = total;
        self.lives.ink.set(ink);
        self.calm = env.reduced_motion;
        self.home = span;
        self.base = span.map_or([0.0; 2], |[low, high]| [low, total - high]);
        if first {
            self.hand = Hand::Away;
            (self.lift, self.toward) = (Value::resting(0.0), Value::resting(0.0));
        }
        if self.hand != Hand::Holds {
            self.shown.to = if span.is_some() { 1.0 } else { 0.0 };
            if let Some(span) = span {
                self.send(span, first);
            }
        }
        if first {
            self.shown.snap();
        }
        // It was laid out in another place.
        self.publish();
    }

    /// The bar was laid out this long.
    fn has(&mut self, room: f32) {
        self.room = room;
        self.publish();
    }

    /// The share of its own length that it has. Whole pixels are not less room.
    fn share(&self) -> f32 {
        if self.room + 0.5 < self.total {
            self.room / self.total
        } else {
            1.0
        }
    }

    /// Gives it another place to go to.
    fn send(&mut self, [low, high]: [f32; 2], at_once: bool) {
        if self.low.to.to_bits() != low.to_bits() || self.high.to.to_bits() != high.to_bits() {
            self.onward = low + high > self.low.at + self.high.at;
        }
        self.low.to = low;
        self.high.to = high;
        // It appears where it is wanted, and does not come sliding in from elsewhere.
        if at_once || self.shown.at <= 0.0 {
            self.low.snap();
            self.high.snap();
        }
    }

    /// A choice is pressed, the one with this place, or none is any more.
    fn press(&mut self, span: Option<[f32; 2]>) {
        self.hand = match (self.hand, span) {
            // A hand that moves on from a choice takes the press from it and has the marker.
            (Hand::Holds, _) => Hand::Holds,
            (_, Some(_)) => Hand::Presses,
            (_, None) => Hand::Away,
        };
        let way = match (span, self.home) {
            (Some(on), Some(home)) if on[0] > home[0] => REACH,
            (Some(on), Some(home)) if on[0] < home[0] => -REACH,
            _ => 0.0,
        };
        self.toward.to = if self.calm { 0.0 } else { way };
    }

    /// A hand takes hold at this point. Returns how far that is from the middle: a marker that was
    /// taken stays in the hand as it is, and one that was not comes there.
    fn grab(&mut self, along: f32) -> f32 {
        self.hand = Hand::Holds;
        let on = self.shown.at > 0.0 && (self.low.at..=self.high.at).contains(&along);
        self.shown.to = 1.0;
        if on {
            along - f32::midpoint(self.low.at, self.high.at)
        } else {
            0.0
        }
    }

    /// The hand that holds it wants it here. As far as the hand has `moved` the edge in front is
    /// there at once, and what it lacks beside that it makes up for on its spring.
    fn lead(&mut self, [low, high]: [f32; 2], moved: bool) {
        let by = (low + high) - (self.low.to + self.high.to);
        if !moved || by == 0.0 {
            self.send([low, high], self.calm);
            return;
        }
        self.onward = by > 0.0;
        let (front, to) = if self.onward {
            (&mut self.high, high)
        } else {
            (&mut self.low, low)
        };
        front.at += to - front.to;
        (self.low.to, self.high.to) = (low, high);
        if self.calm {
            self.low.snap();
            self.high.snap();
        }
        self.publish();
    }

    /// The hand lets go of it over the choice with this place, at `speed`, or gives it back.
    fn let_go(&mut self, span: Option<[f32; 2]>, speed: f32) {
        self.hand = Hand::Away;
        self.shown.to = if span.or(self.home).is_some() {
            1.0
        } else {
            0.0
        };
        let Some(span) = span.or(self.home) else {
            return;
        };
        // The edge in front has moved with the hand and not on its spring, which goes on from there.
        let speed = if speed.is_finite() { speed } else { 0.0 };
        let front = if self.onward {
            &mut self.high
        } else {
            &mut self.low
        };
        front.speed += speed.clamp(-THROW, THROW);
        self.send(span, false);
    }

    fn rests(&self) -> bool {
        let parts = [&self.low, &self.high, &self.shown, &self.lift, &self.toward];
        parts.into_iter().all(Value::rests)
    }

    /// Returns whether it will look different in the next frame.
    pub(crate) fn step(&mut self, dt: f32) -> bool {
        let up = self.hand != Hand::Away && !self.calm;
        self.lift.to = if up { LIFT } else { 0.0 };
        if self.rests() {
            // It may have been moved without motion since the last frame.
            self.publish();
            return false;
        }
        let (low, high) = if self.onward {
            (TRAIL, LEAD)
        } else {
            (LEAD, TRAIL)
        };
        // A hand has it at its place already.
        if self.calm && !(self.low.rests() && self.high.rests()) {
            self.dissolve(dt);
        } else {
            self.low.step(low, dt, 0.02);
            self.high.step(high, dt, 0.02);
            self.shown.step(motion::EFFECT, dt, 0.002);
        }
        self.lift.step(motion::GROW, dt, 0.01);
        self.toward.step(motion::GROW, dt, 0.01);
        self.publish();
        true
    }

    /// With reduced motion it does not go to another choice: it fades where it is and comes back
    /// there, "replacing transitions in x-, y-, and z-axes with fades"
    /// (<https://developer.apple.com/design/human-interface-guidelines/accessibility>).
    fn dissolve(&mut self, dt: f32) {
        let to = std::mem::replace(&mut self.shown.to, 0.0);
        self.shown.step(motion::APPEAR, dt, 0.002);
        self.shown.to = to;
        if self.shown.at < FADED {
            self.low.snap();
            self.high.snap();
            self.shown.speed = 0.0;
        }
    }

    fn publish(&self) {
        // Past the ends of the bar it gives way softly, and stays on the glass.
        let share = self.share();
        let total = self.total * share;
        let soft = |v: f32| {
            let past = v - v.clamp(0.0, total);
            v - past + SLACK * (past / SLACK).tanh()
        };
        let (lift, toward) = (self.lift.at, self.toward.at);
        let low = soft(self.low.at * share - lift + toward.min(0.0));
        let high = soft(self.high.at * share + lift + toward.max(0.0));
        let length = (high - low).max(1.0);
        // The copy inside goes back by as much as the marker goes on. In steps this fine both sums
        // are exact, and the copy stands on the original to the last digit.
        let fine = |v: f32| (v * 256.0).round() / 256.0;
        let (low, length, lift) = (fine(low), fine(length), fine(lift));
        let turned = fine(total) - low - length;
        let [before, after] = self.base.map(|points| points * share);
        let along = length / (total - before - after).max(1.0);
        let across = 1.0 + 2.0 * lift / self.thickness.max(1.0);
        let ways = [
            (&self.lives.forward, low - before),
            (&self.lives.backward, turned - after),
        ];
        for (way, by) in ways {
            let (offset, [wide, high]) = match self.axis {
                Axis::X => ([by, -lift], [along, across]),
                Axis::Y => ([-lift, by], [across, along]),
            };
            way.offset.set(offset);
            way.shift.set(offset.map(|points| -points));
            way.wide.set(wide);
            way.high.set(high);
        }
        self.lives.opacity.set(self.shown.at);
    }
}

#[cfg(test)]
pub(crate) mod tests;
