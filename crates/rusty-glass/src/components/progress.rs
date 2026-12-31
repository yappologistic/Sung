//! How far work has come.

use std::fmt;
use std::rc::Rc;

use rune::{Color, El, IntersectionSpec, LineCap, Live, Shape};

use super::Ground;
use crate::piece::length;
use crate::progress::{Form, PARTS, ProgressLives};
use crate::selection::either;
use crate::wave::{self, Way};

/// `LinearProgressIndicatorTokens.kt`: `ActiveThickness`, `TrackActiveSpace` and `StopSize`, of
/// which the first two are those of `CircularProgressIndicatorTokens.kt` too.
const THICK: f32 = 4.0;
const GAP: f32 = 4.0;
const STOP: f32 = 4.0;
/// `ProgressIndicator.kt`, `LinearIndicatorWidth`, and `CircularProgressIndicatorTokens.kt`, `Size`.
const BAR: f32 = 240.0;
const RING: f32 = 40.0;
/// `CircularProgressIndicatorTokens.kt`, `LargeSize`: a ring that is a wave, from crest to crest.
const WAVY_RING: f32 = 48.0;
/// Corners of the line that a ring is drawn as. On one 240 wide it is nowhere more than 1/50 of a
/// point beside the circle.
const CORNERS: u8 = 180;

/// How far work has come, as a bar or a ring (`ProgressIndicatorTokens.kt`, and the token files of
/// both), on glass or on a page.
///
/// With a [`value`](Self::value) it says how much is done. Without one something is going on, and
/// nobody knows for how long. It goes over from one to the other without a jump, so an app writes
/// what it knows: nothing at first, and a value once the server has said how much there is.
///
/// It is opaque and lies on its [`Ground`], like a [`Slider`](super::Slider), whose colours it has:
/// the accent of the scheme, moved toward the ink where it could not be seen over everything. Glass
/// is for what can be pressed, so an indicator is no glass itself.
///
/// Where motion is reduced a value is there at once, and work of unknown length is a whole bar or
/// ring that slowly gets fainter and stronger. An indicator that is out of sight, scrolled away or on
/// a piece that is not [`shown`](crate::Piece::shown), asks for no frames, and neither does one
/// whose value stands still, unless it is [`wavy`](Self::wavy).
///
/// A symbol for work of less than a fifth of a second only flickers: show it when the work has
/// taken that long. Below five seconds Material has its loading indicator, which this crate does
/// not draw. A ring takes its place.
///
/// ```
/// use rune::{Color, El, row};
/// use rusty_glass::Stage;
/// use rusty_glass::components::{Progress, Toolbar};
/// use rusty_glass::material3::Seed;
///
/// struct Download { glass: Stage, done: u64, size: Option<u64> }
///
/// fn state(download: &Download) -> El {
///     let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
///     let mut group = download.glass.group("download");
///     let share = download.size.map(|size| download.done as f32 / size as f32);
///     let progress = Progress::linear("done", "Download").value(share);
///     let bar = Toolbar::new(&scheme, "download", "Download")
///         .child(|ground| row().px(16.0).child(progress.on(ground)))
///         .el(&mut group);
///     group.el(row().child(bar))
/// }
/// # let _ = state(&Download { glass: Stage::new(), done: 3, size: Some(9) });
/// ```
pub struct Progress {
    key: String,
    label: String,
    value: Option<f32>,
    ring: bool,
    /// `None` is the usual size.
    size: Option<f32>,
    wavy: bool,
    spoken: Option<String>,
}

impl fmt::Debug for Progress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Progress")
            .field("key", &self.key)
            .field("value", &self.value)
            .field("ring", &self.ring)
            .finish_non_exhaustive()
    }
}

impl Progress {
    /// A bar, for work that something on the page waits for. `label` says what goes on, to screen
    /// readers. `key` tells it from every other indicator of the window.
    pub fn linear(key: &str, label: impl Into<String>) -> Self {
        Self::new(key, label.into(), false)
    }

    /// A ring, for a small place: a row, a card, a button that was pressed.
    pub fn circular(key: &str, label: impl Into<String>) -> Self {
        Self::new(key, label.into(), true)
    }

    fn new(key: &str, label: String, ring: bool) -> Self {
        Self {
            key: key.to_owned(),
            label,
            value: None,
            ring,
            size: None,
            wavy: false,
            spoken: None,
        }
    }

    /// How much is done, from 0 to 1, or `None` while nobody knows. A new value is reached on a
    /// spring.
    #[must_use]
    pub fn value(mut self, value: impl Into<Option<f32>>) -> Self {
        // What is no number says nothing, such as a share of nothing.
        let value = value.into().filter(|value| !value.is_nan());
        self.value = value.map(|value| value.clamp(0.0, 1.0));
        self
    }

    /// How long the bar is, or how wide the ring, in points: 240 and 40 without this, and 48 for a
    /// ring that is [`wavy`](Self::wavy). A ring that is smaller than that is thinner in proportion.
    #[must_use]
    pub fn size(mut self, points: f32) -> Self {
        self.size = Some(length(points));
        self
    }

    /// Its line is a wave that runs, as in Material's expressive form
    /// (`WavyProgressIndicator.kt`). The rest of the bar or ring stays straight. It is for work that
    /// somebody waits for and looks at, a few times in an app and not in every row.
    ///
    /// Known work is a wave from a tenth on, and lies straight again from 95 hundredths, for the end
    /// to be a calm one. It rises and lies down softly. Where motion is reduced it always lies
    /// straight.
    ///
    /// A bar is 10 points high then, and not 4. The wave moves without a run of the view, but it
    /// asks for frames for as long as it runs and can be seen, also while the value stands still.
    ///
    /// ```
    /// use rune::{Color, El};
    /// use rusty_glass::Stage;
    /// use rusty_glass::components::{Ground, Progress};
    /// use rusty_glass::material3::{Fill, Seed};
    ///
    /// fn upload(glass: &Stage, done: f32) -> El {
    ///     let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
    ///     let page = Fill { color: scheme.surface, ink: scheme.on_surface };
    ///     let ground = Ground::solid(&scheme, glass, page);
    ///     Progress::linear("upload", "Upload").value(done).wavy().on(&ground)
    /// }
    /// # let _ = upload(&Stage::new(), 0.4);
    /// ```
    #[must_use]
    pub fn wavy(mut self) -> Self {
        self.wavy = true;
        self
    }

    /// What a screen reader says for the value, such as "3 of 12 files". Without this it says the
    /// number.
    #[must_use]
    pub fn spoken(mut self, words: impl Into<String>) -> Self {
        self.spoken = Some(words.into());
        self
    }

    /// The indicator on its ground.
    #[must_use = "an element is there only where the view lays it out"]
    pub fn on(self, ground: &Ground<'_>) -> El {
        let (size, form) = self.form();
        let accent = ground.accent(ground.scheme().primary);
        let tint = self.wavy.then(|| ground.on_its_way(accent, None));
        let (lives, alive) = ground.stage().progress(&self.key, |progress, env| {
            progress.wear(accent, tint.flatten());
            progress.aim(form, self.value, env)
        });
        let track = ground.track();
        let face = if self.ring {
            ring(size, &form, &lives, [accent, track])
        } else {
            let bar = |at: usize| bar(ground, &form, &lives, at);
            rune::el()
                .size(size, form.thick + 2.0 * form.high())
                .child(either([bar(0), bar(1)]).inert())
        };
        let (stage, key) = (ground.stage().clone(), self.key.clone());
        let watch = watch(alive, move |seen| {
            stage.progress(&key, |progress, _| progress.see(seen));
        });
        let mut indicator = face
            .child(watch)
            .key(self.key)
            .role("progressbar")
            .label(self.label);
        if let Some(value) = self.value {
            indicator = indicator.range_value(f64::from(value), 0.0, 1.0);
        }
        if let Some(words) = self.spoken {
            indicator = indicator.a11y_value(words);
        }
        indicator
    }

    /// How large it is, from end to end, and what the stage has to know of that.
    fn form(&self) -> (f32, Form) {
        if !self.ring {
            let size = self.size.unwrap_or(BAR);
            let form = Form {
                length: size,
                thick: THICK,
                gap: GAP,
                ring: false,
                wave: self.wavy.then_some(wave::BAR),
            };
            return (size, form);
        }
        let usual = if self.wavy { WAVY_RING } else { RING };
        let size = self.size.unwrap_or(usual);
        let small = (size / usual).min(1.0);
        let thick = THICK * small;
        let mut form = Form {
            length: 0.0,
            thick,
            gap: GAP * small,
            ring: true,
            wave: self.wavy.then(|| wave::RING.map(|v| v * small)),
        };
        form.length = radius(size, &form) * std::f32::consts::TAU;
        (size, form)
    }
}

/// From the middle of a ring to the middle of its stroke, about which a wave swings.
fn radius(size: f32, form: &Form) -> f32 {
    ((size - form.thick) * 0.5 - form.high()).max(0.0)
}

/// An element that lies over its parent and says when any of it comes in sight or goes. It holds
/// `alive`, by which the stage knows that it is there.
pub(super) fn watch(alive: Rc<()>, see: impl Fn(bool) + 'static) -> El {
    // Rune says once that something came in sight. Where an app begins with a new stage this is
    // another element, and hears it again.
    rune::el()
        .key(format!("{:p}", Rc::as_ptr(&alive)))
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .inert()
        .a11y_hidden()
        // The smallest part of it that shows is enough. It starts as if out of sight.
        .on_intersection_any(IntersectionSpec::default(), move |entry, tx| {
            // Holds it in the stage for as long as this element is there.
            let _: &Rc<()> = &alive;
            see(entry.is_intersecting);
            tx.live_only();
        })
}

/// A bar that runs to the right, or `at` 1 to the left.
fn bar(ground: &Ground<'_>, form: &Form, lives: &ProgressLives, at: usize) -> El {
    let accent = ground.accent(ground.scheme().primary);
    let track = ground.track();
    let part = |rect: &Live<[f32; 4]>| {
        rune::el()
            .pin(Some(0.0), Some(0.0), None, None)
            .unmirrored()
            .pixel_snap(false)
            .live_rect(rect)
            .radius(form.thick * 0.5)
    };
    let end = if at == 0 { form.length - STOP } else { 0.0 };
    let high = form.thick + 2.0 * form.high();
    let stop = rune::el()
        .absolute(end, (high - STOP) * 0.5)
        .unmirrored()
        .size(STOP, STOP)
        .radius(STOP * 0.5)
        .live_opacity(&lives.known);
    let stop = ground.filled(stop, accent);
    // A wave is both lines in one.
    let rects = if form.wave.is_some() {
        PARTS - 2
    } else {
        PARTS
    };
    let parts = lives.bars.get(at).into_iter().flatten().enumerate();
    let parts = parts.take(rects);
    let way = if at == 0 {
        Way::Straight([0.0, high * 0.5], [1.0, 0.0])
    } else {
        Way::Straight([form.length, high * 0.5], [-1.0, 0.0])
    };
    let wave = form.wave.map(|_| {
        waves(lives, way)
            .size(form.length, high)
            .live_opacity(&lives.strength)
    });
    rune::el()
        .size(form.length, high)
        .children(parts.map(|(place, rect)| {
            // The track comes first, in three parts, and then the two lines.
            if place + 2 < PARTS {
                part(rect).fill(track)
            } else {
                ground
                    .filled(part(rect), accent)
                    .live_opacity(&lives.strength)
            }
        }))
        .children(wave)
        .child(stop)
}

/// The lines of an indicator as waves on their `way`.
fn waves(lives: &ProgressLives, way: Way) -> El {
    let el = rune::el().absolute(0.0, 0.0).unmirrored();
    lives.wave.on(el, move |shape, _, scale, shown| {
        let add = |shape, [from, to, pen]: [f32; 3]| {
            wave::line(
                shape,
                way,
                [from, to],
                pen,
                scale,
                (shown.crest, shown.color),
            )
        };
        shown.lines.into_iter().fold(shape, add)
    })
}

/// A ring that begins at the top and goes round with the clock, wherever a line begins.
fn ring(size: f32, form: &Form, lives: &ProgressLives, [accent, track]: [Color; 2]) -> El {
    let radius = radius(size, form);
    let round = |color: Color, span: &Live<[f32; 2]>| {
        let points: Vec<[f32; 2]> = (0..=CORNERS)
            .map(|at| {
                let angle = f32::from(at) / f32::from(CORNERS) * std::f32::consts::TAU;
                let (sin, cos) = angle.sin_cos();
                [size * 0.5 + radius * sin, size * 0.5 - radius * cos]
            })
            .collect();
        rune::el()
            .absolute(0.0, 0.0)
            .size(size, size)
            .shape(Shape::new().stroke_with(points, false, form.thick, LineCap::Round, color))
            .live_trim(span)
    };
    let arc = if form.wave.is_some() {
        waves(lives, Way::Round([size * 0.5; 2], radius)).size(size, size)
    } else {
        round(accent, &lives.arc)
    };
    let both = rune::el()
        .size(size, size)
        .live_rotation(&lives.turn)
        .child(round(track, &lives.track).live_opacity(&lives.known))
        .child(arc.live_opacity(&lives.strength));
    rune::el()
        .size(size, size)
        .child(both.inert().a11y_hidden())
}
