//! The tone: one curve that is pulled into shape at ten handles, the sound behind it, the curves
//! everybody has and those a person has given a name.
//!
//! What is drawn is what the mixer does. The curve goes through the handles because the engine
//! chooses its filters for that, and between them it is what those filters leave. Every point of
//! it follows on the same spring, and since a spring is linear the handles stay on the curve
//! wherever both are on their way.
//!
//! It costs something only while the page is seen. The sound behind the curve is measured for as
//! long as this asks for it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use rune::{
    Align, Color, Drag, El, LineCap, Live, LiveRev, LiveText, Path, Phase, Shape, Tx, WakeKey,
    canvas, canvas_with_live, col, el, row, text,
};
use sung_language::tr;
use sung_model::{BANDS, Command, OwnTone, Setting, Shape as Change, Shaping, Status, TONES, Tone};
use sung_state::{Curve, PITCHES};
use sung_theme::{Theme, metrics, motion, shape, space, state, type_scale};
use sung_ui::{Button, Look, chip_with, line, ring_on, weighed};

use crate::App;
use crate::app::Naming;
use crate::nav::Page;
use crate::ring::Pose;

/// Points of the curve in each of its ten columns. One of them is in the middle, where the handle
/// is.
const FINE: usize = 11;
const POINTS: usize = FINE * TONES;
/// What the curve has room for each way, in decibels: 12, and a little for the spring.
const ROOM: f32 = 14.0;
/// Half decibels in a decibel.
const HALVES: f32 = 2.0;
/// The line of the curve: the active track of Material's slider is 4 (T `SliderTokens`), and the
/// strokes of its charts are thinner than that.
const STROKE: f32 = 3.0;
/// How strong what is under the curve is, and the sound behind it.
const UNDER: f32 = 0.12;
const BEHIND: f32 = 0.16;
/// Between two pictures while a handle moves, and while only the sound does.
const STEP: f64 = 1.0 / 60.0;
const SLOW: f64 = 1.0 / 30.0;
/// Too little left to wait for.
const SOON: f64 = 0.004;
/// A longer wait than this was no pause between two pictures.
const LONGEST: f64 = 0.1;
/// The range of a band of the sound in decibels, from nothing to all of it. The sound is measured
/// before the curve, so this is what the curve adds to it on screen.
const RANGE: f32 = 54.0;
/// The first and the last pitch of those bands.
const HEARD: [f32; 2] = [40.0, 16_000.0];

/// The curve as it is drawn, and what is being done to it.
#[derive(Debug)]
pub(crate) struct Toning {
    /// Where each point is, in decibels.
    points: Rc<RefCell<Vec<Pose>>>,
    /// Where they go, and the tone that is for.
    to: Vec<f32>,
    of: Tone,
    sound: Rc<Cell<[Pose; BANDS]>>,
    drawn: LiveRev,
    /// How far down each handle is.
    handles: [Live<[f32; 2]>; TONES],
    /// The height it was drawn at last.
    height: Cell<f32>,
    /// What was asked for that the engine has not said yet, and the output it was for.
    asked: Option<(Arc<str>, Tone)>,
    /// The handle that is held, and the tone before that.
    held: Option<(usize, Tone)>,
    /// The band whose level is said over the curve.
    told: Option<usize>,
    words: LiveText,
    /// The sound is heard as it is, for as long as somebody compares.
    original: bool,
    /// The button for that is or was held, so that its release is no press of its own.
    pressed: bool,
    last: Option<f64>,
    /// The curve is on its way, not only the sound.
    moves: bool,
}

impl Default for Toning {
    fn default() -> Self {
        Self {
            points: Rc::new(RefCell::new(vec![Pose::default(); POINTS])),
            to: vec![0.0; POINTS],
            of: [0; TONES],
            sound: Rc::new(Cell::new([Pose::default(); BANDS])),
            drawn: LiveRev::new(),
            handles: std::array::from_fn(|_| Live::new([0.0; 2])),
            height: Cell::new(metrics::TONE),
            asked: None,
            held: None,
            told: None,
            words: LiveText::new(""),
            original: false,
            pressed: false,
            last: None,
            moves: false,
        }
    }
}

/// The pitch at a share of the width. The ten bands are an octave apart and stand in the middle of
/// their columns.
fn pitch_at(share: f32) -> f32 {
    #[expect(clippy::cast_precision_loss, reason = "ten")]
    let octave = share * TONES as f32 - 0.5;
    PITCHES.first().copied().unwrap_or(31.5) * octave.exp2()
}

/// The share of the width that the `i`th point is at.
#[expect(clippy::cast_precision_loss, reason = "about a hundred")]
fn share_of(i: usize) -> f32 {
    (i as f32 + 0.5) / POINTS as f32
}

/// The point where the handle of a band is.
fn middle_of(band: usize) -> usize {
    band * FINE + FINE / 2
}

/// How far down a level is, in a curve this high.
fn down(level: f32, height: f32) -> f32 {
    (1.0 - level / ROOM) * height * 0.5
}

/// The level that a place this far down stands for, in half decibels.
#[expect(clippy::cast_possible_truncation, reason = "24 at most")]
fn level_at(y: f32, height: f32) -> i8 {
    let level = (1.0 - 2.0 * y / height.max(1.0)) * ROOM * HALVES;
    let most = f32::from(Shaping::FARTHEST);
    level.round().clamp(-most, most) as i8
}

/// The curve of a tone at every point, in decibels.
fn levels(tone: &Tone) -> Vec<f32> {
    let curve = Curve::new(&tone.map(|band| f32::from(band) / HALVES));
    let levels = (0..POINTS).map(|i| curve.at(pitch_at(share_of(i))));
    levels.collect()
}

/// A pitch as it stands under the curve.
fn short(pitch: f32) -> String {
    if pitch < 1_000.0 {
        format!("{:.0}", pitch.round_ties_even())
    } else {
        format!("{:.0}k", pitch / 1_000.0)
    }
}

/// The same as it is said.
fn spoken(pitch: f32) -> String {
    if pitch < 1_000.0 {
        format!("{} Hz", short(pitch))
    } else {
        format!("{:.0} kHz", pitch / 1_000.0)
    }
}

/// A level as it is said.
fn said(level: i8) -> String {
    crate::tuning::trim_words(f32::from(level) / HALVES)
}

impl App {
    /// The tone of the output in use, as it was last asked for here.
    pub(crate) fn tone(&self) -> Tone {
        let outlet = &self.now.player.outlet.key;
        match &self.toning.asked {
            Some((of, tone)) if of == outlet => *tone,
            _ => self.now.settings.sound.fitted(outlet).tone,
        }
    }

    /// Chooses a tone for the output in use.
    fn choose_tone(&mut self, tone: Tone) {
        if tone == self.tone() {
            return;
        }
        let outlet = Arc::clone(&self.now.player.outlet.key);
        self.toning.asked = Some((Arc::clone(&outlet), tone));
        self.send(Command::Set(Setting::Sound(Change::Tone(outlet, tone))));
    }

    fn set_band(&mut self, band: usize, level: i8) {
        let mut tone = self.tone();
        if let Some(at) = tone.get_mut(band) {
            *at = level.clamp(-Shaping::FARTHEST, Shaping::FARTHEST);
        }
        self.choose_tone(tone);
        self.tell_band(Some(band));
    }

    /// Says the level of a band over the curve, or that of none.
    fn tell_band(&mut self, band: Option<usize>) {
        self.toning.told = band;
        let level = band.and_then(|band| {
            let tone = self.tone();
            Some((PITCHES.get(band)?, *tone.get(band)?))
        });
        self.toning
            .words
            .set(level.map_or_else(String::new, |(pitch, level)| {
                format!("{}  {}", spoken(*pitch), said(level))
            }));
    }

    fn drag_band(&mut self, band: usize, drag: &Drag, tx: &mut Tx) {
        let (_, before) = *self.toning.held.get_or_insert((band, self.tone()));
        if drag.phase == Phase::Up {
            self.toning.held = None;
            if drag.cancelled() {
                self.choose_tone(before);
                self.tell_band(Some(band));
                return;
            }
        }
        self.set_band(band, level_at(drag.y, self.toning.height.get()));
        tx.animated();
    }

    /// Lets the sound be heard as it is, or as it was chosen.
    fn compare(&mut self, original: bool) {
        if std::mem::replace(&mut self.toning.original, original) != original {
            self.send(Command::Original(original));
        }
    }

    /// Takes what the engine says: an answer to what was asked for here, or news.
    pub(crate) fn settle_tone(&mut self) {
        let outlet = &self.now.player.outlet.key;
        let is = self.now.settings.sound.fitted(outlet).tone;
        self.toning
            .asked
            .take_if(|(of, tone)| of != outlet || *tone == is);
    }

    /// Moves the curve on, while its page is seen. Returns whether something else is to be drawn.
    pub(crate) fn follow_tone(&mut self, clock: f64, key: WakeKey, tx: &mut Tx) -> bool {
        let seen = *self.nav.page() == Page::Sound && self.full.is_none() && !self.mini.open;
        if !seen || !tx.window_visible() {
            self.toning.last = None;
            return false;
        }
        let tone = self.tone();
        let tone_is_known = tone == self.toning.of;
        if !tone_is_known {
            self.toning.of = tone;
            self.toning.to = levels(&tone);
        }
        // While only the sound moves it is looked at as often as that is worth, however often the
        // window is drawn for something else.
        if let Some(last) = self.toning.last.filter(|_| !self.toning.moves) {
            let left = SLOW - (clock - last);
            if tone_is_known && left > SOON {
                tx.wake_after_key(key, Duration::from_secs_f64(left));
                return false;
            }
        }
        let still = self.still();
        let track = self.now.player.track.as_ref();
        let plays = !self.rests()
            && self.now.player.status == Status::Playing
            && track.is_some_and(|track| track.sounds_here());
        let bands = if plays {
            self.engine.bands()
        } else {
            [0.0; BANDS]
        };
        let toning = &mut self.toning;
        let passed = toning.last.map_or(0.0, |last| clock - last);
        #[expect(clippy::cast_possible_truncation, reason = "a tenth at most")]
        let passed = passed.clamp(0.0, LONGEST) as f32;
        let (mut moves, mut changed) = (false, false);
        for (point, to) in toning.points.borrow_mut().iter_mut().zip(&toning.to) {
            let before = point.at.to_bits();
            if still {
                *point = Pose::resting(*to);
            } else {
                moves |= point.go(motion::FAST_SPATIAL, *to, passed);
            }
            changed |= point.at.to_bits() != before;
        }
        let mut sound = toning.sound.get();
        let mut sounds = false;
        for (band, to) in sound.iter_mut().zip(bands) {
            let to = if to.is_finite() {
                to.clamp(0.0, 1.0)
            } else {
                0.0
            };
            sounds |= band.go(motion::FAST_EFFECTS, to, passed);
        }
        toning.sound.set(sound);
        toning.moves = moves;
        if changed {
            toning.place(toning.height.get());
        }
        if changed || sounds || plays {
            toning.drawn.bump();
        }
        if moves || sounds || plays {
            toning.last = Some(clock);
            let step = if moves { STEP } else { SLOW };
            tx.wake_after_key(key, Duration::from_secs_f64(step));
        } else {
            toning.last = None;
        }
        false
    }
}

impl Toning {
    /// Puts the handles where the curve is, in a picture this high.
    fn place(&self, height: f32) {
        self.height.set(height);
        let points = self.points.borrow();
        for (band, handle) in self.handles.iter().enumerate() {
            let level = points.get(middle_of(band)).map_or(0.0, |point| point.at);
            handle.set([0.0, down(level, height)]);
        }
    }
}

/// A path through points, straight from one to the next: they lie closer than anyone sees. Those on
/// a level part are left out, for a line made of short ones is drawn with a bead at each.
fn through(points: &[[f32; 2]]) -> Path {
    let level = |a: [f32; 2], b: [f32; 2]| (a[1] - b[1]).abs() < 0.01;
    let mut path = Path::new();
    for (i, at) in points.iter().enumerate() {
        let before = i.checked_sub(1).and_then(|i| points.get(i));
        let after = points.get(i + 1);
        path = match (before, after) {
            (None, _) => path.move_to(*at),
            (Some(before), Some(after)) if level(*before, *at) && level(*at, *after) => path,
            _ => path.line_to(*at),
        };
    }
    path
}

/// The lines behind the curve: level, and as far as it goes each way.
fn lines(t: &Theme, width: f32, height: f32) -> Shape {
    [-12.0, -6.0, 0.0, 6.0, 12.0]
        .into_iter()
        .fold(Shape::new(), |shape, level: f32| {
            let ink = if level == 0.0 {
                t.outline
            } else {
                t.outline_variant.alpha(0.6)
            };
            let y = down(level, height).round() - 0.5;
            shape.line([0.0, y], [width, y], 1.0, LineCap::Butt, ink)
        })
}

/// The sound with what the curve makes of it.
fn sound_path(sound: &[Pose; BANDS], points: &[Pose], [width, height]: [f32; 2]) -> Path {
    let [first, last] = HEARD;
    let tops = sound.iter().enumerate().map(|(i, band)| {
        #[expect(clippy::cast_precision_loss, reason = "36 of them")]
        let pitch = first * (last / first).powf((i as f32 + 0.5) / BANDS as f32);
        #[expect(clippy::cast_precision_loss, reason = "ten")]
        let share = ((pitch / PITCHES[0]).log2() + 0.5) / TONES as f32;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "about a hundred, not below 0"
        )]
        let point = (share.clamp(0.0, 1.0) * POINTS as f32) as usize;
        let raised = points.get(point).map_or(0.0, |point| point.at / RANGE);
        let strength = if band.at > 0.01 {
            band.at + raised
        } else {
            0.0
        };
        [
            share * width,
            height * (1.0 - strength.clamp(0.0, 1.0) * 0.9),
        ]
    });
    let tops: Vec<[f32; 2]> = tops.collect();
    let ends = [[0.0, height], [width, height]];
    // The edge between two bands is rounded, or it would look like a graph of something.
    let mut path = Path::new().move_to(ends[0]);
    let mut before = [0.0, tops.first().map_or(height, |top| top[1])];
    path = path.line_to(before);
    for top in tops {
        let half = f32::midpoint(before[0], top[0]);
        path = path.cubic_to([half, before[1]], [half, top[1]], top);
        before = top;
    }
    path.line_to([width, before[1]]).line_to(ends[1]).close()
}

/// The curve with its handles, `width` wide.
pub(crate) fn curve(app: &App, width: f32) -> El {
    let t = &app.theme();
    let toning = &app.toning;
    let height = if app.layout.get().height < metrics::TONE_LOW {
        metrics::TONE_FLAT
    } else {
        metrics::TONE
    };
    toning.place(height);
    let tone = app.tone();
    let (points, sound) = (Rc::clone(&toning.points), Rc::clone(&toning.sound));
    let (ink, under, behind) = (
        t.primary,
        t.primary.alpha(UNDER),
        t.on_surface_variant.alpha(BEHIND),
    );
    let picture = canvas_with_live(&toning.drawn, move |size, _, shape| {
        draw(
            shape,
            &points.borrow(),
            &sound.get(),
            size,
            [ink, under, behind],
        )
    });
    #[expect(clippy::cast_precision_loss, reason = "ten")]
    let wide = width / TONES as f32;
    let bands = PITCHES.iter().zip(tone).enumerate();
    let handles = bands.map(|(band, (pitch, level))| {
        let live = toning.handles.get(band);
        handle(t, band, *pitch, level, [wide, height], live)
    });
    let names = PITCHES.iter().map(|pitch| {
        text(short(*pitch))
            .font(weighed(type_scale::LABEL_MEDIUM))
            .color(t.on_surface_variant)
            .align(Align::Center)
            .w(wide)
    });
    col()
        .w(width)
        .child(
            el().size(width, height)
                .child(
                    canvas(lines(t, width, height))
                        .absolute(0.0, 0.0)
                        .size(width, height)
                        .a11y_hidden(),
                )
                .child(picture.absolute(0.0, 0.0).size(width, height).a11y_hidden())
                .child(
                    row()
                        .absolute(0.0, 0.0)
                        .role("group")
                        .label(tr!("Tone"))
                        .children(handles),
                ),
        )
        .child(row().pt(space::S).a11y_hidden().children(names))
}

fn draw(
    shape: Shape,
    points: &[Pose],
    sound: &[Pose; BANDS],
    [width, height]: [f32; 2],
    [ink, under, behind]: [Color; 3],
) -> Shape {
    let at = |(i, point): (usize, &Pose)| [share_of(i) * width, down(point.at, height)];
    let middle = down(0.0, height);
    // The ends go on level to the edges.
    let edge =
        |x: f32, point: Option<&Pose>| [x, down(point.map_or(0.0, |point| point.at), height)];
    let whole = std::iter::once(edge(0.0, points.first()))
        .chain(points.iter().enumerate().map(at))
        .chain([edge(width, points.last())]);
    let whole: Vec<[f32; 2]> = whole.collect();
    let area = through(&whole)
        .line_to([width, middle])
        .line_to([0.0, middle])
        .close();
    let shape = if sound.iter().any(|band| band.at > 0.0) {
        shape.fill_path(&sound_path(sound, points, [width, height]), behind)
    } else {
        shape
    };
    shape
        .fill_path(&area, under)
        .stroke_path(&through(&whole), STROKE, LineCap::Round, ink)
}

/// One of the ten: a slider to the keyboard and to a screen reader, and a handle on the curve to
/// the eye. All of its column takes the pointer.
fn handle(
    t: &Theme,
    band: usize,
    pitch: f32,
    level: i8,
    [wide, height]: [f32; 2],
    place: Option<&Live<[f32; 2]>>,
) -> El {
    let key = format!("tone {band}");
    let side = metrics::TONE_HANDLE;
    let round = shape::full(side);
    let knob = el()
        .absolute((wide - side) * 0.5, -side * 0.5)
        .size(side, side)
        .radius(round)
        .fill(t.primary)
        .border(2.0, t.surface_container)
        .group_fill(state::hovered(t.primary, t.on_primary))
        .group_press()
        .press_fill(state::pressed(t.primary, t.on_primary))
        // Larger while it is held, as the thumb of a switch is (T `SwitchTokens`,
        // `PressedHandleWidth`: 28 to 24).
        .group_press_scale_xy(28.0 / 24.0, 28.0 / 24.0)
        .child(ring_on(t, &key, round));
    let knob = match place {
        Some(place) => knob.live_offset(place),
        None => knob,
    };
    let farthest = f64::from(Shaping::FARTHEST) / f64::from(HALVES);
    el().key(&*key)
        .size(wide, height)
        .role("slider")
        .label(spoken(pitch))
        .a11y_value(said(level))
        .range_value(f64::from(level) / f64::from(HALVES), -farthest, farthest)
        .range_step(1.0 / f64::from(HALVES))
        .focusable(true)
        .no_focus_ring()
        .hover_group()
        .press_group()
        .child(knob)
        .on_drag(move |app: &mut App, drag: &mut Drag, tx: &mut Tx| {
            app.drag_band(band, drag, tx);
        })
        .on_hover_change(move |app: &mut App, inside, _| {
            if app.toning.held.is_none() {
                app.tell_band(inside.then_some(band));
            }
        })
        .on_focus_change(move |app: &mut App, on, _| {
            if on || app.toning.told == Some(band) {
                app.tell_band(on.then_some(band));
            }
        })
        .on_step(move |app: &mut App, steps, _: &mut Tx| {
            let level = i32::from(app.tone().get(band).copied().unwrap_or_default());
            let most = i32::from(Shaping::FARTHEST);
            let level = (level + steps).clamp(-most, most);
            app.set_band(band, i8::try_from(level).unwrap_or_default());
        })
        .on_step_limit(move |app: &mut App, last, _: &mut Tx| {
            let most = Shaping::FARTHEST;
            app.set_band(band, if last { most } else { -most });
        })
        .on_set_value(move |app: &mut App, value, _: &mut Tx| {
            #[expect(clippy::cast_possible_truncation, reason = "24 at most")]
            let level = (value.clamp(-farthest, farthest) * f64::from(HALVES)).round() as i8;
            app.set_band(band, level);
        })
}

/// What stands over the curve: whose it is, and the level of the band somebody is at.
pub(crate) fn over(app: &App) -> El {
    let t = &app.theme();
    let outlet = &app.now.player.outlet;
    let whose = match (&*outlet.name, outlet.ears) {
        ("", _) => tr!("For this output").to_owned(),
        (name, false) => tr!("For {output}", output = name),
        (name, true) => tr!("For headphones, {output}", output = name),
    };
    row()
        .w_full()
        .center_y()
        .gap(space::L)
        .child(
            line(whose, type_scale::BODY_MEDIUM, t.on_surface_variant)
                .key("tone outlet")
                .grow(1.0)
                .min_w(0.0),
        )
        .child(
            text(app.toning.words.get().to_string())
                .font(weighed(type_scale::tabular(type_scale::LABEL_LARGE)))
                .color(t.on_surface)
                .key("tone level")
                .a11y_hidden()
                .live_text(&app.toning.words),
        )
}

/// A curve small enough for a chip.
fn small(tone: &Tone, ink: Color) -> El {
    let (width, height) = metrics::TONE_SMALL;
    let room = height * 0.5 - 1.0;
    #[expect(clippy::cast_precision_loss, reason = "ten")]
    let points: Vec<[f32; 2]> = tone
        .iter()
        .enumerate()
        .map(|(i, level)| {
            let share = i as f32 / (TONES - 1) as f32;
            let up = f32::from(*level) / f32::from(Shaping::FARTHEST);
            [1.0 + share * (width - 2.0), height * 0.5 - up * room]
        })
        .collect();
    let mut path = Path::new();
    for pair in points.windows(2) {
        if let [from, to] = *pair {
            if from[0] <= 1.0 {
                path = path.move_to(from);
            }
            let half = f32::midpoint(from[0], to[0]);
            path = path.cubic_to([half, from[1]], [half, to[1]], to);
        }
    }
    let shape = Shape::new().stroke_path(&path, 1.5, LineCap::Round, ink);
    canvas(shape).size(width, height).a11y_hidden()
}

/// The curves to choose from.
pub(crate) fn presets(app: &App, width: f32) -> El {
    let t = &app.theme();
    let now = app.tone();
    let one = |key: String, name: &str, tone: Tone| {
        chip_with(t, &key, name, tone == now, |ink| small(&tone, ink))
            .max_w(width)
            .on_press(move |app: &mut App| app.choose_tone(tone))
    };
    let everybody = Shaping::PRESETS
        .iter()
        .map(|(name, tone)| one(format!("tone preset {name}"), tr(name), *tone));
    let own = app.now.settings.sound.own.iter();
    let own = own.map(|own| one(format!("tone own {}", own.name), &own.name, own.tone));
    row()
        .key("tone presets")
        .w_full()
        .flex_wrap()
        .gap(space::S)
        .role("radiogroup")
        .label(tr!("Curves"))
        .focus_group()
        .children(everybody.chain(own))
}

/// The curve with a name of its own that is chosen, if it is one.
fn chosen(app: &App) -> Option<&OwnTone> {
    let now = app.tone();
    app.now
        .settings
        .sound
        .own
        .iter()
        .find(|own| own.tone == now)
}

/// What can be done with the curve.
pub(crate) fn deeds(app: &App) -> El {
    let t = &app.theme();
    let now = app.tone();
    let sound = &app.now.settings.sound;
    let known = Shaping::PRESETS.iter().any(|(_, tone)| *tone == now);
    let own = chosen(app);
    let has_room = sound.own.len() < Shaping::OWN;
    // It is a button that is held. A screen reader has no holding, so for one it stays in until it
    // is pressed again or left. Whatever takes the button away lets go of it and takes the focus,
    // so nobody leaves the sound like that.
    let on = app.toning.original;
    let compare = Button::new(
        t,
        "tone original",
        tr!("Hold to hear the original"),
        Look::Tonal,
    )
    .build()
    .checked(on)
    .on_pressing_change(|app: &mut App, held, _: &mut Tx| {
        app.toning.pressed |= held;
        app.compare(held);
    })
    .on_press(|app: &mut App| {
        if !std::mem::take(&mut app.toning.pressed) {
            app.compare(!app.toning.original);
        }
    })
    .on_focus_change(|app: &mut App, on, _| {
        if !on {
            app.compare(false);
        }
    });
    let mut deeds = vec![compare];
    let text = |key: &str, words: &str| Button::new(t, key, words, Look::Text).build();
    if let Some(own) = own {
        let (name, gone) = (Arc::clone(&own.name), Arc::clone(&own.name));
        deeds.push(
            text("tone rename", tr!("Rename"))
                .on_press(move |app: &mut App| app.ask_name(Naming::RenameTone(name.clone()))),
        );
        deeds.push(
            text("tone delete", tr!("Delete")).on_press(move |app: &mut App| {
                app.send(Command::Set(Setting::Sound(Change::Forget(gone.clone()))));
            }),
        );
    } else if !known && has_room {
        deeds.push(
            text("tone save", tr!("Save"))
                .on_press(move |app: &mut App| app.ask_name(Naming::Tone(now))),
        );
    }
    row()
        .w_full()
        .flex_wrap()
        .gap(space::S)
        .center_y()
        .children(deeds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curve_goes_through_its_handles() {
        for (_, tone) in Shaping::PRESETS {
            let levels = levels(&tone);
            for (band, wanted) in tone.iter().enumerate() {
                let is = levels[middle_of(band)];
                assert!(
                    (is - f32::from(*wanted) / HALVES).abs() < 0.1,
                    "{band}: {is}"
                );
            }
        }
    }

    #[test]
    fn a_place_is_the_level_that_is_drawn_there() {
        for height in [160.0, 224.0] {
            for level in -Shaping::FARTHEST..=Shaping::FARTHEST {
                let y = down(f32::from(level) / HALVES, height);
                assert_eq!(level_at(y, height), level);
            }
            assert_eq!(level_at(-500.0, height), Shaping::FARTHEST);
            assert_eq!(level_at(5_000.0, height), -Shaping::FARTHEST);
        }
    }

    #[test]
    fn bands_have_the_names_people_know() {
        let names: Vec<String> = PITCHES.iter().map(|pitch| short(*pitch)).collect();
        let known = [
            "32", "63", "125", "250", "500", "1k", "2k", "4k", "8k", "16k",
        ];
        assert_eq!(names, known);
        assert_eq!(spoken(PITCHES[5]), "1 kHz");
    }

    #[test]
    fn odd_sound_is_drawn_within_the_picture() {
        let mut sound = [Pose::default(); BANDS];
        for band in &mut sound {
            *band = Pose::resting(1.0);
        }
        let points = vec![Pose::resting(12.0); POINTS];
        let path = sound_path(&sound, &points, [400.0, 200.0]);
        assert!(!path.is_empty());
    }
}
