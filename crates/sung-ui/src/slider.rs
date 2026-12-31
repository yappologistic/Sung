//! Sliders: where in the song, and how loud.
//!
//! Material's extra-small slider (T `SliderTokens`): a played part, a gap, an upright handle, a
//! gap and the rest, with a dot at the far end. The played part of a song that is playing is a
//! wave (M `/components/progress-indicators/specs`: 40 long, 3 high). The wave stands still and
//! the handle uncovers it, so a playing song costs nothing between one second and the next.

use std::cell::Cell;
use std::rc::Rc;

use rune::{
    Color, Drag, El, LineCap, Live, LiveRev, Path, Shape, canvas, canvas_with_live, el, row,
};
use sung_language::tr;
use sung_theme::{Theme, metrics, motion, shape};

use crate::focus::ring;

/// The length of one wave and how far it swings.
const WAVE: (f32, f32) = (40.0, 3.0);
/// The stroke of the played part.
const STROKE: f32 = metrics::PROGRESS;

/// Where a drag at `drag` is on a slider `width` wide, from 0 to 1.
pub fn value_at(drag: &Drag, width: f32) -> f32 {
    let (from, room) = travel(width);
    ((drag.x - from) / room).clamp(0.0, 1.0)
}

/// The handle's first place and how far it goes.
fn travel(width: f32) -> (f32, f32) {
    let half = metrics::HANDLE.0 * 0.5;
    (half, (width - metrics::HANDLE.0).max(1.0))
}

/// A slider.
#[derive(Debug)]
pub struct Slider<'a> {
    t: &'a Theme,
    key: String,
    label: String,
    width: f32,
    ink: Color,
    wave: Option<bool>,
    swell: Option<&'a Swell>,
    centred: bool,
    known: bool,
    spoken: String,
}

impl<'a> Slider<'a> {
    /// A slider `width` wide.
    pub fn new(t: &'a Theme, key: impl Into<String>, label: impl Into<String>, width: f32) -> Self {
        Self {
            t,
            key: key.into(),
            label: label.into(),
            width,
            ink: t.primary,
            wave: None,
            swell: None,
            centred: false,
            known: true,
            spoken: String::new(),
        }
    }

    /// Draws the played part as a wave, flat unless `moving`.
    #[must_use]
    pub fn wave(mut self, moving: bool) -> Self {
        self.wave = Some(moving);
        self
    }

    /// Draws the wave as high as this says at every moment, if it is given, and not as Material does.
    #[must_use]
    pub fn swell(mut self, swell: Option<&'a Swell>) -> Self {
        self.swell = swell;
        self
    }

    /// Fills the track from its middle to the handle, for a value that is more or less than what
    /// it is by itself (M `/components/sliders/guidelines`: centred).
    #[must_use]
    pub fn centred(mut self) -> Self {
        self.centred = true;
        self
    }

    /// Draws the played part in another ink.
    #[must_use]
    pub fn ink(mut self, ink: Color) -> Self {
        self.ink = ink;
        self
    }

    /// Whether there is a value at all. Without one there is only the track.
    #[must_use]
    pub fn known(mut self, known: bool) -> Self {
        self.known = known;
        self
    }

    /// What a screen reader says for the value.
    #[must_use]
    pub fn spoken(mut self, words: impl Into<String>) -> Self {
        self.spoken = words.into();
        self
    }

    /// The element, showing where `place` is and following it without the view being built
    /// again. Chain `on_drag` and `on_step` to it.
    pub fn build(self, place: &Place) -> El {
        let t = self.t;
        let height = metrics::TARGET;
        let middle = height * 0.5;
        let (handle_w, handle_h) = metrics::HANDLE;
        let (width, ink) = (self.width, self.ink);
        let empty = el()
            .absolute(0.0, middle - STROKE * 0.5)
            .size(width, STROKE)
            .radius(STROKE * 0.5)
            .fill(t.on_surface.alpha(REST));
        if !self.known {
            return el()
                .size(width, height)
                .key(self.key)
                .role("slider")
                .label(self.label)
                .a11y_value(tr!("Unknown length"))
                .disabled(true)
                .child(empty);
        }
        place.fit(width);
        let track = if self.centred {
            self.both_ways(place)
        } else {
            self.rising(place)
        };
        let handle = el()
            .absolute(0.0, middle - handle_h * 0.5)
            .size(handle_w, handle_h)
            .radius(handle_w * 0.5)
            .fill(ink)
            // Half as wide while it is held (S `Slider.kt`, `Thumb`).
            .group_press_scale_xy(0.5, 1.0)
            .live_offset(&place.shift);
        let slider = el()
            .size(width, height)
            .key(self.key)
            .role("slider")
            .label(self.label)
            .a11y_value(self.spoken)
            .range_value(f64::from(place.value.get()), 0.0, 1.0)
            .range_step(STEP)
            .focusable(true)
            .radius(shape::SMALL)
            .press_group()
            // Both parts begin a gap before the slider, where there is nothing of them to see.
            .child(el().size(width, height).clip_x().child(track))
            .child(handle);
        ring(t, slider)
    }

    /// The played part, a wave or not, and what is left.
    fn rising(&self, place: &Place) -> El {
        let t = self.t;
        let (width, ink) = (self.width, self.ink);
        let (height, handle_w) = (metrics::TARGET, metrics::HANDLE.0);
        let middle = height * 0.5;
        let swing = if self.wave == Some(true) { WAVE.1 } else { 0.0 };
        let played = if let Some(swell) = self.swell {
            let high = Rc::clone(&swell.height);
            canvas_with_live(&swell.drawn, move |_, _, canvas| {
                let line = wave(width, middle, high.get());
                canvas.stroke_path(&line, STROKE, LineCap::Round, ink)
            })
        } else {
            canvas(Shape::new()).shape_between_morph(
                [],
                swing,
                motion::DEFAULT_SPATIAL,
                |from, to, at| from + (to - from) * at,
                move |_: Option<[[f32; 4]; 0]>, pose, canvas| {
                    let line = wave(width, middle, *pose.unwrap_or(&swing));
                    canvas.stroke_path(&line, STROKE, LineCap::Round, ink)
                },
            )
        };
        let played = played.size(width, height).a11y_hidden();
        // Both parts of the track end one gap from the handle. The first is a window that widens
        // over a line that stays where it is, the second is what is left of the width.
        let gap = metrics::HANDLE_GAP;
        let before = row()
            .h(height)
            .shrink_by(0.0)
            .clip_x()
            .live_width(&place.before)
            .child(el().size(gap, height))
            .child(played);
        // A dot at the far end shows where the value stops (T `SliderTokens`,
        // `StopIndicatorSize`: 4), and is gone when the handle is there.
        let stop = el()
            .size(STROKE, STROKE)
            .pin(None, Some(0.0), Some(0.0), None)
            .radius(STROKE * 0.5)
            .fill(ink);
        let after = el()
            .key(format!("{}/rest", self.key))
            .grow(1.0)
            .min_w(0.0)
            .h(STROKE)
            .radius(STROKE * 0.5)
            .fill(t.on_surface.alpha(REST))
            .clip_x()
            .a11y_hidden()
            .child(stop);
        row()
            .absolute(-gap, 0.0)
            .size(width + gap, height)
            .center_y()
            .child(before)
            .child(el().w(handle_w + 2.0 * gap).shrink_by(0.0))
            .child(after)
    }

    /// What is left on the one side, the part between the middle and the handle, and what is
    /// left on the other.
    fn both_ways(&self, place: &Place) -> El {
        let t = self.t;
        let part = |fill: Color| {
            el().absolute(0.0, (metrics::TARGET - STROKE) * 0.5)
                .h(STROKE)
                .radius(STROKE * 0.5)
                .fill(fill)
                .clip_x()
                .a11y_hidden()
        };
        let stop = |left, right| {
            el().size(STROKE, STROKE)
                .pin(left, Some(0.0), right, None)
                .radius(STROKE * 0.5)
                .fill(self.ink)
        };
        let rest = t.on_surface.alpha(REST);
        let [low, lit, high] = &place.parts;
        el().absolute(0.0, 0.0)
            .size(self.width, metrics::TARGET)
            .child(
                part(rest)
                    .live_offset(&low.0)
                    .live_width(&low.1)
                    .child(stop(Some(0.0), None)),
            )
            .child(
                part(self.ink)
                    .key(format!("{}/lit", self.key))
                    .live_offset(&lit.0)
                    .live_width(&lit.1),
            )
            .child(
                part(rest)
                    .live_offset(&high.0)
                    .live_width(&high.1)
                    .child(stop(None, Some(0.0))),
            )
    }
}

/// How strong the track is where nothing has been played yet. Material uses
/// `secondary_container`, which glass has no room for; ink at this strength is as clear on glass
/// as on a pane.
pub const REST: f32 = 0.24;

/// A key press moves a slider by this much. The caller decides what that means.
const STEP: f64 = 0.01;

/// A line from edge to edge that swings `swing` up and down.
fn wave(width: f32, middle: f32, swing: f32) -> Path {
    let from = STROKE * 0.5;
    let path = Path::new().move_to([from, middle]);
    if swing.abs() < 0.05 {
        return path.line_to([width - from, middle]);
    }
    // A quadratic from crest to crest would need its control points off the curve; 2 px steps
    // are under half a pixel from the sine and cost nothing, because the path is built once.
    let step = 2.0;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a slider is a few hundred points wide"
    )]
    let steps = ((width - STROKE) / step) as u16;
    (1..=steps).fold(path, |path, i| {
        let x = f32::from(i) * step;
        let y = middle - swing * (x / WAVE.0 * std::f32::consts::TAU).sin();
        path.line_to([from + x, y])
    })
}

/// Where the parts of a centred track `width` wide begin and end when the handle begins at
/// `left`: the rest, the part from the middle to the handle, the rest. A gap parts them, as it
/// parts them from the handle.
fn centred(width: f32, left: f32) -> [[f32; 2]; 3] {
    let gap = metrics::HANDLE_GAP;
    let (before, after) = (left - gap, left + metrics::HANDLE.0 + gap);
    let middle = width * 0.5;
    let (low, high) = (middle - gap * 0.5, middle + gap * 0.5);
    let lit = if left + metrics::HANDLE.0 * 0.5 < middle {
        [after, low]
    } else {
        [high, before]
    };
    [[0.0, low.min(before)], lit, [high.max(after), width]]
}

/// How high the wave of a played part is, in points, for one that follows something.
///
/// Belongs to whoever knows the height and outlives the views drawn from it. Setting it draws the
/// wave again and builds nothing.
#[derive(Clone, Debug, Default)]
pub struct Swell {
    height: Rc<Cell<f32>>,
    drawn: LiveRev,
}

impl Swell {
    /// The height now.
    pub fn height(&self) -> f32 {
        self.height.get()
    }

    /// Gives the wave another height. One nobody could tell from the last draws nothing.
    pub fn set(&self, height: f32) {
        if (self.height.get() - height).abs() > 0.02 {
            self.height.set(height);
            self.drawn.bump();
        }
    }
}

/// Where a slider's handle is.
///
/// Belongs to whoever owns the value and outlives the views drawn from it. Setting it moves the
/// handle on the next frame and builds nothing.
#[derive(Debug)]
pub struct Place {
    value: Cell<f32>,
    width: Cell<f32>,
    before: Live<f32>,
    shift: Live<[f32; 2]>,
    /// Where the three parts of a centred track begin and how wide they are.
    parts: [(Live<[f32; 2]>, Live<f32>); 3],
}

impl Default for Place {
    fn default() -> Self {
        Self {
            value: Cell::new(0.0),
            width: Cell::new(0.0),
            before: Live::new(0.0),
            shift: Live::new([0.0; 2]),
            parts: std::array::from_fn(|_| (Live::new([0.0; 2]), Live::new(0.0))),
        }
    }
}

impl Place {
    /// The value being shown, from 0 to 1.
    pub fn value(&self) -> f32 {
        self.value.get()
    }

    /// Moves the handle to `value`, from 0 to 1.
    pub fn set(&self, value: f32) {
        self.value.set(value.clamp(0.0, 1.0));
        let left = self.value.get() * travel(self.width.get()).1;
        self.before.set(left);
        self.shift.set([left, 0.0]);
        for ((offset, wide), [from, to]) in self.parts.iter().zip(centred(self.width.get(), left)) {
            offset.set([from, 0.0]);
            wide.set((to - from).max(0.0));
        }
    }

    /// Takes on the width the slider is drawn at.
    fn fit(&self, width: f32) {
        if (self.width.get() - width).abs() > f32::EPSILON {
            self.width.set(width);
            self.set(self.value.get());
        }
    }
}
