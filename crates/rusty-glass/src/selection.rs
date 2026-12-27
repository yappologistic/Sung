//! A solid marker that slides over a bar of choices.
//!
//! The marker is content on the glass and not glass itself: glass on glass has nothing left to
//! show (<https://developer.apple.com/videos/play/wwdc2025/219/>). Its two edges move on their own
//! springs. The one in front is quick and the one behind is slow, so the marker stretches on its
//! way and comes together where it stops.
//!
//! What stands on the bar is laid out twice: once in the ink of the glass, and once in the ink of
//! the marker, inside the marker, which cuts it off at its own edge. So each icon changes colour
//! exactly where the marker covers it, and at no moment is there a mixed colour.

use std::fmt;
use std::rc::{Rc, Weak};

use rune::{Color, El, Live, Tx};

use crate::env::Env;
use crate::motion::{LEAD, TRAIL, Value};
use crate::stage::Stage;

/// Farthest the marker goes past the ends of the bar, in points.
const SLACK: f32 = 4.0;

type Make = Box<dyn Fn(&Live<Color>) -> El>;

struct Cell {
    length: f32,
    label: String,
    make: Make,
}

/// A row of choices with one marked.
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
    label: Option<String>,
    selected: Option<usize>,
    thickness: f32,
    target: f32,
    radius: Option<f32>,
    fill: Color,
    on_fill: Color,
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
    /// Choices on a piece whose ink is `ink`. `selected` counts from 0. `None` marks nothing.
    pub fn new(stage: &Stage, key: &str, selected: Option<usize>, ink: &Live<Color>) -> Self {
        Self {
            stage: stage.clone(),
            key: key.to_owned(),
            label: None,
            selected,
            thickness: 40.0,
            target: 0.0,
            radius: None,
            fill: Color::WHITE,
            on_fill: Color::BLACK,
            ink: ink.clone(),
            cells: Vec::new(),
        }
    }

    /// Name of the whole bar for screen readers.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Height of the row, in points.
    #[must_use]
    pub fn thickness(mut self, points: f32) -> Self {
        self.thickness = points;
        self
    }

    /// How far across a choice answers a press, if that is more than the thickness. The piece has to
    /// be as large.
    #[must_use]
    pub fn target(mut self, points: f32) -> Self {
        self.target = points;
        self
    }

    /// Corner radius of the marker. Half its shorter side without this.
    #[must_use]
    pub fn radius(mut self, points: f32) -> Self {
        self.radius = Some(points);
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

    /// Adds a choice, `length` points long. `make` builds what stands in it and is called twice,
    /// once for each ink. It must give the same layout both times. `label` is for screen readers.
    #[must_use]
    pub fn cell(
        mut self,
        length: f32,
        label: impl Into<String>,
        make: impl Fn(&Live<Color>) -> El + 'static,
    ) -> Self {
        self.cells.push(Cell {
            // Less than nothing, or no number at all, is no room.
            length: length.max(0.0),
            label: label.into(),
            make: Box::new(make),
        });
        self
    }

    /// The element. `choose` is told which choice was pressed, or reached with an arrow key.
    pub fn on_choose<S: 'static>(self, choose: impl Fn(&mut S, usize, &mut Tx) + 'static) -> El {
        let choose = Rc::new(choose);
        let total: f32 = self.cells.iter().map(|c| c.length).sum();
        let span = self.selected.and_then(|index| {
            let start: f32 = self.cells.iter().take(index).map(|c| c.length).sum();
            let cell = self.cells.get(index)?;
            Some([start, start + cell.length])
        });
        let (thickness, on_fill) = (self.thickness, self.on_fill);
        let (lives, alive) = self.stage.marker(&self.key, |marker, env| {
            marker.aim((thickness, total), span, on_fill, env);
            marker.hold()
        });
        let ring = self.stage.env().ring;
        let line = || rune::row().size(total, thickness);
        let place = |cell: &Cell| {
            let room = rune::row().size(cell.length, thickness);
            // One less goes with the bar, or it would fade outside the shorter one.
            room.items_center()
                .justify_center()
                .transition(rune::Transition::none())
        };
        let short = self
            .cells
            .iter()
            .fold(thickness, |least, cell| least.min(cell.length));
        let radius = self.radius.unwrap_or(short * 0.5);

        let below = line().children(
            self.cells
                .iter()
                .map(|c| place(c).child((c.make)(&self.ink))),
        );
        let covered = line()
            .absolute(0.0, 0.0)
            .live_offset(&lives.shift)
            .children(
                self.cells
                    .iter()
                    .map(|c| place(c).child((c.make)(&lives.ink))),
            );
        let marker = rune::el()
            .pin(Some(0.0), Some(0.0), None, None)
            // It glides, and does not go from pixel to pixel.
            .pixel_snap(false)
            .live_rect(&lives.rect)
            .live_opacity(&lives.opacity)
            .fill(self.fill)
            .clip_rounded(radius)
            .inert()
            .a11y_hidden()
            .on_layout_any(move |_, tx| {
                // Holds the marker in the stage for as long as this element is there.
                let _: &Rc<()> = &alive;
                tx.live_only();
            })
            .child(covered);
        // One stop for Tab. The arrow keys go from choice to choice and choose, which is what a
        // group of radio buttons does everywhere.
        let target = self.target.max(thickness);
        let beyond = (thickness - target) * 0.5;
        let mut keys = rune::row()
            .absolute(0.0, beyond)
            .size(total, target)
            .role("radiogroup")
            .focus_group()
            .children(self.cells.iter().enumerate().map(|(index, cell)| {
                let choose = choose.clone();
                let key = format!("{}/{index}", self.key);
                // The ring goes around what the marker would cover and not around the target.
                let ringed = place(cell)
                    .radius(radius)
                    .inert()
                    .a11y_hidden()
                    .focus_ring_for(&key, 2.0, 0.0, ring);
                rune::row()
                    .size(cell.length, target)
                    .items_center()
                    .justify_center()
                    .child(ringed)
                    .key(key)
                    .label(cell.label.clone())
                    .role("radio")
                    .checked(self.selected == Some(index))
                    .focus_selected(self.selected == Some(index))
                    .focusable(true)
                    .press_on_return()
                    .no_focus_ring()
                    .on_press(move |state: &mut S, tx: &mut Tx| choose(state, index, tx))
            }));
        if let Some(label) = self.label {
            keys = keys.label(label);
        }
        // The first two are pictures of the third, which has the names and takes the presses.
        line()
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

#[derive(Clone, Debug)]
pub(crate) struct MarkerLives {
    rect: Live<[f32; 4]>,
    shift: Live<[f32; 2]>,
    opacity: Live<f32>,
    ink: Live<Color>,
}

/// The marker of one selection, across frames.
#[derive(Debug)]
pub(crate) struct Marker {
    key: Rc<str>,
    alive: Weak<()>,
    thickness: f32,
    /// Length of the whole bar.
    total: f32,
    low: Value,
    high: Value,
    /// Whether the marker goes toward higher positions, so that its high edge leads.
    onward: bool,
    shown: Value,
    lives: MarkerLives,
}

impl Marker {
    pub(crate) fn new(key: &str) -> Self {
        Self {
            key: key.into(),
            alive: Weak::new(),
            thickness: 0.0,
            total: 0.0,
            low: Value::resting(0.0),
            high: Value::resting(0.0),
            onward: true,
            shown: Value::resting(0.0),
            lives: MarkerLives {
                rect: Live::new([0.0; 4]),
                shift: Live::new([0.0; 2]),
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
        (thickness, total): (f32, f32),
        span: Option<[f32; 2]>,
        ink: Color,
        env: &Env,
    ) {
        let first = !self.alive();
        self.thickness = thickness;
        self.total = total;
        self.lives.ink.set(ink);
        self.shown.to = if span.is_some() { 1.0 } else { 0.0 };
        if let Some([low, high]) = span {
            if self.low.to.to_bits() != low.to_bits() || self.high.to.to_bits() != high.to_bits() {
                self.onward = low + high > self.low.at + self.high.at;
            }
            self.low.to = low;
            self.high.to = high;
            // It appears where it is wanted, and does not come sliding in from elsewhere.
            if first || env.reduced_motion || self.shown.at <= 0.0 {
                self.low.snap();
                self.high.snap();
            }
        }
        if first {
            self.shown.snap();
            self.publish();
        }
    }

    fn rests(&self) -> bool {
        self.low.rests() && self.high.rests() && self.shown.rests()
    }

    /// Returns whether it will look different in the next frame.
    pub(crate) fn step(&mut self, dt: f32) -> bool {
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
        self.low.step(low, dt, 0.02);
        self.high.step(high, dt, 0.02);
        self.shown.step(crate::motion::EFFECT, dt, 0.002);
        self.publish();
        true
    }

    fn publish(&self) {
        // Past the ends of the bar it gives way softly, and stays on the glass.
        let soft = |v: f32| {
            let past = v - v.clamp(0.0, self.total);
            v - past + SLACK * (past / SLACK).tanh()
        };
        let (low, high) = (soft(self.low.at), soft(self.high.at));
        let length = (high - low).max(1.0);
        // The copy inside goes back by as much as the marker goes on. In steps this fine both sums
        // are exact, and the copy stands on the original to the last digit.
        let fine = |v: f32| (v * 256.0).round() / 256.0;
        let (low, length) = (fine(low), fine(length));
        let back = -low;
        self.lives.rect.set([low, 0.0, length, self.thickness]);
        self.lives.shift.set([back, 0.0]);
        self.lives.opacity.set(self.shown.at);
    }
}
