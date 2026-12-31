//! A value between two others.

use std::fmt;
use std::rc::Rc;

use rune::{AlignContent, Color, Direction, Drag, El, Orientation, Phase, Tx};

use super::progress::watch;
use super::{Ground, RING, TARGET};
use crate::material3::{MotionScheme, state};
use crate::piece::length;
use crate::selection::either;
use crate::wave::{self, Drawn, Run, Way};

/// `SliderTokens.kt`: the track, the handle, the room between the two, and the dot at the end.
const TRACK: f32 = 16.0;
const HANDLE: [f32; 2] = [4.0, 44.0];
const HELD: f32 = 2.0;
const GAP: f32 = 6.0;
const STOP: f32 = 4.0;
/// The track of one that is a wave: `LinearProgressIndicatorTokens.kt`, `ActiveThickness`.
const SLIM: f32 = 4.0;
/// `Slider.kt`, `TrackInsideCornerSize`.
const INSIDE: f32 = 2.0;
/// `Slider.kt`, `drawTrack`: ticks stand between the middles of the two round ends. Nearer to each
/// other than this they would be a dotted line, and are left out.
const TICKS: f32 = 3.0 * STOP;
/// As long as a slider gets that takes the room there is, for as many ticks as may ever show.
const LONGEST: f32 = 2048.0;

/// Gives the element its handlers. They know the state of the app, and the slider does not.
type Wire = Box<dyn FnOnce(El, Scale, f32, bool) -> El>;

/// The values a slider goes through.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Scale {
    low: f32,
    high: f32,
    step: Option<f32>,
}

impl Scale {
    /// The same with ends that are numbers and in order, and a step that leads somewhere.
    fn sound(self) -> Self {
        let number = |v: f32, other| if v.is_finite() { v } else { other };
        let low = number(self.low, 0.0);
        Self {
            low,
            high: number(self.high, low).max(low),
            step: self.step.filter(|step| *step > 0.0 && step.is_finite()),
        }
    }

    /// `value` within the ends, on a step if there are any, and never no number at all.
    fn fit(self, value: f32) -> f32 {
        let (low, high) = (self.low, self.high);
        let value = if value.is_nan() { low } else { value };
        let value = value.max(low).min(high);
        let Some(step) = self.step else {
            return value;
        };
        // The last step that is no further than the end. Three tenths are three steps of a tenth,
        // although the division gives a hair less.
        let last = ((high - low) / step * 1.000_01).floor();
        let stop = low + ((value - low) / step).round().min(last) * step;
        // Steps too small to count are none.
        if stop.is_finite() {
            stop.min(high)
        } else {
            value
        }
    }

    fn share(self, value: f32) -> f32 {
        let room = self.high - self.low;
        if room > 0.0 {
            ((self.fit(value) - self.low) / room).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// The value for a pointer `along` points from the beginning of a slider that is `width` long.
    fn at(self, along: f32, width: f32) -> f32 {
        let [handle, _] = HANDLE;
        let room = (width - handle).max(1.0);
        let share = ((along - handle * 0.5) / room).clamp(0.0, 1.0);
        self.fit(self.low + (self.high - self.low) * share)
    }

    /// What one press of an arrow key adds: a step, or a hundredth of the way (`Slider.kt`).
    fn nudge(self) -> f32 {
        self.step.unwrap_or((self.high - self.low) * 0.01)
    }

    /// Where the ticks stand, by shares of the way between the middles of the two round ends: at
    /// every step but the last value, which has the dot. None where they would be too near to each
    /// other on a track that is `width` long, or as long as this at the most.
    fn ticks(self, width: f32) -> impl Iterator<Item = f32> {
        let least = self.least();
        let step = self.step.unwrap_or(0.0) / (self.high - self.low);
        (0..=u16::MAX)
            .map(move |count| f32::from(count) * step)
            .take_while(move |share| least <= width && *share < 1.0 - 1e-3)
    }

    /// How long a track has to be for its ticks to stand apart.
    fn least(self) -> f32 {
        let least = TICKS * (self.high - self.low) / self.step.unwrap_or(0.0) + TRACK;
        if least > TRACK { least } else { f32::INFINITY }
    }
}

/// A slider that lies on glass, in Material's expressive form (`SliderTokens.kt`): a thick track
/// that parts around an upright handle, a dot where the value stops, and a handle that is half as
/// wide while it is held or has the keyboard.
///
/// With a [`step`](Self::step) it has a tick for each, unless they would stand nearer than 12
/// points.
///
/// It lies, or stands with its least value at the foot if it is [`vertical`](Self::vertical) or on a
/// [`Toolbar`](super::Toolbar) that is.
///
/// The part of the track before the handle is opaque and has the scheme's accent, moved toward the
/// ink of the glass where it could not be seen over everything. The rest lets the glass through.
///
/// The focus ring is around the handle, which is what the keys move. Next to the round end of a bar
/// the slider wants 8 points of room beside it, or above and below if it stands: without them the
/// handle touches the edge of the glass at the ends.
///
/// The arrow keys move it by a [`step`](Self::step), Page Up and Page Down by ten, Home and End to
/// its ends. A press beside the handle takes it there, and a press on it moves nothing yet.
///
/// With [`wavy`](Self::wavy) it is a thin line whose part before the handle is a wave, for the place
/// in a song.
///
/// It is 200 points long, or as long as [`width`](Self::width) says, or as long as there is room if
/// it [`fills`](Self::fills) its parent.
///
/// See the example at [`Ground`].
pub struct Slider {
    key: String,
    label: String,
    value: f32,
    scale: Scale,
    width: f32,
    fills: bool,
    vertical: bool,
    /// It is a thin line, and whether that is a wave now.
    wavy: Option<bool>,
    spoken: Option<String>,
    disabled: bool,
    wire: Option<Wire>,
}

impl fmt::Debug for Slider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Slider")
            .field("key", &self.key)
            .field("value", &self.value)
            .field("scale", &self.scale)
            .finish_non_exhaustive()
    }
}

impl Slider {
    /// A slider named `label` that stands at `value`, between 0 and 1.
    pub fn new(key: &str, label: impl Into<String>, value: f32) -> Self {
        Self {
            key: key.to_owned(),
            label: label.into(),
            value,
            scale: Scale {
                low: 0.0,
                high: 1.0,
                step: None,
            },
            width: 200.0,
            fills: false,
            vertical: false,
            wavy: None,
            spoken: None,
            disabled: false,
            wire: None,
        }
    }

    /// The least and the greatest value.
    #[must_use]
    pub fn range(mut self, low: f32, high: f32) -> Self {
        self.scale.low = low;
        self.scale.high = high;
        self
    }

    /// It stops at every `step` from the least value on. Where they do not go into the range evenly,
    /// the last one is the end.
    #[must_use]
    pub fn step(mut self, step: f32) -> Self {
        self.scale.step = Some(step);
        self
    }

    /// How long it is, in points: 200 without this, and [`TARGET`](super::TARGET) at least. One that
    /// stands is as high.
    #[must_use]
    pub fn width(mut self, points: f32) -> Self {
        self.width = length(points).max(TARGET);
        self.fills = false;
        self
    }

    /// It takes the room there is: the whole width of a column, and in a row what the others leave.
    /// One that stands does so with the height. The parent needs a size of its own, or one from its
    /// parent, and it never gets shorter than 48 points.
    ///
    /// ```
    /// use rune::{Color, El, row, text};
    /// use rusty_glass::Stage;
    /// use rusty_glass::components::{Ground, Slider};
    /// use rusty_glass::material3::{Fill, Seed};
    ///
    /// struct Sound { glass: Stage, volume: f32 }
    ///
    /// fn volume(sound: &Sound) -> El {
    ///     let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
    ///     let page = Fill { color: scheme.surface, ink: scheme.on_surface };
    ///     let ground = Ground::solid(&scheme, &sound.glass, page);
    ///     let slider = Slider::new("volume", "Volume", sound.volume)
    ///         .fills()
    ///         .on_change(|sound: &mut Sound, volume, _| sound.volume = volume);
    ///     let words = text("Volume").live_text_color(ground.ink());
    ///     row().w_full().items_center().gap(16.0).child(words).child(slider.on(&ground))
    /// }
    /// # let _ = volume(&Sound { glass: Stage::new(), volume: 0.5 });
    /// ```
    #[must_use]
    pub fn fills(mut self) -> Self {
        self.fills = true;
        self
    }

    /// It stands, and up is more, as with the arrow keys.
    #[must_use]
    pub fn vertical(mut self) -> Self {
        self.vertical = true;
        self
    }

    /// It is a line 4 points thin, and what lies before the handle is a wave that runs while
    /// `running`: the place in a song or a film, as Android's media controls show it. The wave is
    /// that of a [`Progress`](super::Progress), and as slow as Android's.
    ///
    /// Without `running` it lies straight, as it does for as long as somebody holds the handle and
    /// where motion is reduced. It rises and lies down softly. All else is as it was: values, steps,
    /// keys, and the size of what can be pressed. Ticks have no room on it and are left out.
    ///
    /// The wave moves without a run of the view. Only one that is seen asks for frames, and one that
    /// lies straight asks for none.
    ///
    /// ```
    /// use rune::{Color, El, row};
    /// use rusty_glass::Stage;
    /// use rusty_glass::components::{Slider, Toolbar};
    /// use rusty_glass::material3::Seed;
    ///
    /// struct Player { glass: Stage, playing: bool, seconds: f32, long: f32 }
    ///
    /// fn place(player: &Player) -> El {
    ///     let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(true);
    ///     let mut group = player.glass.group("player");
    ///     let place = Slider::new("place", "Place in the song", player.seconds)
    ///         .range(0.0, player.long)
    ///         .wavy(player.playing)
    ///         .on_change(|player: &mut Player, seconds, _| player.seconds = seconds);
    ///     let bar = Toolbar::new(&scheme, "player", "Player")
    ///         .child(|ground| row().px(12.0).child(place.on(ground)))
    ///         .el(&mut group);
    ///     group.el(row().child(bar))
    /// }
    /// # let _ = place(&Player { glass: Stage::new(), playing: true, seconds: 42.0, long: 200.0 });
    /// ```
    #[must_use]
    pub fn wavy(mut self, running: bool) -> Self {
        self.wavy = Some(running);
        self
    }

    /// What a screen reader says for the value, such as "2 minutes 10". Without this it says the
    /// number.
    #[must_use]
    pub fn spoken(mut self, words: impl Into<String>) -> Self {
        self.spoken = Some(words.into());
        self
    }

    /// Greys it out and stops it from answering.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The value was moved. The last argument is false while a pointer still holds the handle, for
    /// work that should wait until it lets go. A drag that is taken back, with Escape, moves the
    /// value back to where it was.
    #[must_use]
    pub fn on_change<S: 'static>(mut self, change: impl Fn(&mut S, f32, bool) + 'static) -> Self {
        self.wire = Some(Box::new(move |el, scale, value, stands| {
            wire(el, scale, value, stands, &Rc::new(change))
        }));
        self
    }

    /// The slider on its ground.
    #[must_use = "an element is there only where the view lays it out"]
    pub fn on(mut self, ground: &Ground<'_>) -> El {
        self.scale = self.scale.sound();
        let [handle, height] = HANDLE;
        let stands = self.vertical || ground.stands();
        // Everything is laid out from the least value to the greatest, and across that way.
        let sized = |el: El, along: f32, across: f32| {
            if stands {
                el.size(across, along)
            } else {
                el.size(along, across)
            }
        };
        let pinned = |el: El, low: Option<f32>, high: Option<f32>, across: f32| {
            if stands {
                el.pin(Some(across), high, None, low)
            } else {
                el.pin(low, Some(across), high, None)
            }
        };
        let rounded = |el: El, low: f32, high: f32| {
            el.corners(if stands {
                [high, high, low, low]
            } else {
                [low, high, high, low]
            })
        };
        let share = self.scale.share(self.value);
        // `DisabledActiveTrackColor`: one that cannot be used has no colour.
        let accent = if self.disabled {
            ground.line()
        } else {
            ground.accent(ground.scheme().primary)
        };
        let wave = self.wave(ground, accent);
        let thick = if wave.is_some() { SLIM } else { TRACK };
        let (round, low_edge) = (thick * 0.5, (thick - STOP) * 0.5);
        let longest = if self.fills { LONGEST } else { self.width };
        let ticks = self.scale.ticks(longest).filter(|_| wave.is_none());
        let ticks: Vec<f32> = ticks.collect();
        let apart = self.scale.least();
        // One on the track that is filled lies on the accent, and the others on the glass.
        let dot = |color: Color, high: bool| {
            let dot = rune::el().size(STOP, STOP).radius(STOP * 0.5).a11y_hidden();
            if high {
                ground.filled(dot, color)
            } else {
                ground.filled_over(dot, color, accent)
            }
        };
        // All that moves with a new value does so on one spring, or a key would send the handle over
        // the track ahead of it.
        let together = MotionScheme::EXPRESSIVE.fast_effects;
        let track = |share: f32, high: f32, part: El| {
            let room = rune::row().flex_basis(0.0).grow(share).motion(together);
            if stands {
                let part = part.w(high).clip_y().a11y_hidden();
                room.min_h(0.0).w(TRACK).clip_y().child(part)
            } else {
                let part = part.h(high).clip_x().a11y_hidden();
                room.min_w(0.0).h(TRACK).clip_x().child(part)
            }
        };
        // The ticks have their places on the whole track, whose length only the layout knows, and each
        // part of the track shows those that lie on it. `part` is its share of the way of the handle:
        // it is as long as that, less the gap.
        let marks = |part: f32, high: bool, color: Color| {
            let beyond = -(GAP / part + handle);
            let whole = |el: El, long: f32| {
                let el = pinned(el, (!high).then_some(0.0), high.then_some(0.0), 0.0);
                if stands {
                    el.w(TRACK).h_frac(long)
                } else {
                    el.h(TRACK).w_frac(long)
                }
            };
            let track = if high {
                pinned(rune::el(), Some(beyond), Some(0.0), 0.0)
            } else {
                pinned(rune::el(), Some(0.0), Some(beyond), 0.0)
            };
            // No nearer to the handle than one step they are all on the other part.
            let near = ticks.get(1).copied().unwrap_or(1.0);
            let on = ticks.iter().filter(|tick| {
                if high {
                    **tick > share - near
                } else {
                    **tick < share + near
                }
            });
            let on = on.map(|tick| {
                let (low, across) = (Some(*tick), Some(low_edge / TRACK));
                if stands {
                    dot(color, high).pin_frac(across, None, None, low)
                } else {
                    dot(color, high).pin_frac(low, across, None, None)
                }
            });
            let ends = [round - STOP * 0.5, round + STOP * 0.5];
            let across = if stands {
                rune::el().w(TRACK)
            } else {
                rune::el().h(TRACK)
            };
            let on = pinned(across, Some(ends[0]), Some(ends[1]), 0.0).children(on);
            // Where they would be too near to each other they go to a second line, out of sight.
            let on = rune::el()
                .grow(1.0)
                .shrink_by(0.0)
                .flex_basis(apart)
                .child(on);
            let line = if stands {
                let line = rune::col().h_full().w(TRACK);
                line.child(rune::el().w(TRACK)).child(on.w(TRACK)).clip_x()
            } else {
                let line = rune::row().w_full().h(TRACK);
                line.child(rune::el().h(TRACK)).child(on.h(TRACK)).clip_y()
            };
            whole(rune::el(), 1.0 / part)
                .child(track.child(line.flex_wrap().align_content(AlignContent::Start)))
        };
        let shows = |part: f32| !ticks.is_empty() && part > 1.0 / LONGEST;
        // Each part of the track keeps the gap from the handle, and is gone where there is no room
        // for more than that.
        let before = if let Some((drawn, _)) = &wave {
            // A wave is higher than the track is thick, and keeps the gap from the handle itself.
            let whole = pinned(rune::el(), Some(0.0), Some(0.0), 0.0);
            track(share, TRACK, whole.child(running(drawn, stands)))
        } else {
            let before = pinned(rune::el(), Some(0.0), Some(GAP), 0.0);
            let marks = shows(share).then(|| {
                let color = Ground::over(accent, ground.scheme().on_primary);
                marks(share, false, color)
            });
            let before = ground.filled(before, accent).children(marks);
            track(share, thick, rounded(before, round, INSIDE))
        };
        // `SliderTokens` has the dot 4 from the end, and `drawTrack` of `Slider.kt` does not use that:
        // its middle is that of the round end, as here.
        let end = Some(round - STOP * 0.5);
        let after = pinned(rune::el(), Some(GAP), Some(0.0), (TRACK - thick) * 0.5)
            .fill(ground.track())
            .children(shows(1.0 - share).then(|| marks(1.0 - share, true, ground.line())))
            .child(pinned(dot(ground.line(), true), None, end, low_edge));
        // Its sides are a border, which goes while it has the keyboard, and reaches under the
        // middle so that no line shows between the two.
        let side = (handle - HELD) * 0.5;
        let rib = if stands {
            rune::el().absolute(0.0, side)
        } else {
            rune::el().absolute(side, 0.0)
        };
        let core = sized(rib, HELD, height).radius(HELD * 0.5);
        let grip = ground
            .edged(sized(rune::row(), handle, height), side + 0.5, accent)
            .shrink_by(0.0)
            .center()
            .radius(handle * 0.5)
            .focus_border(Color::TRANSPARENT)
            .focus_ring(RING[0], RING[0], ground.line())
            .motion(together)
            .child(ground.filled(core, accent));
        let (low, high) = (self.scale.low, self.scale.high);
        let narrow = HELD / handle;
        let grip = ground.squeezed(grip, if stands { [1.0, narrow] } else { [narrow, 1.0] });
        let after = track(1.0 - share, thick, rounded(after, INSIDE, round));
        let line = if stands {
            rune::col().child(after).child(grip).child(before)
        } else {
            rune::row().child(before).child(grip).child(after)
        };
        // As long as the element is in the end, whatever the app or the parent makes of it.
        let mut line = line.w_full().h_full().items_center();
        if self.disabled {
            line = line.layer_opacity(state::DISABLED);
        }
        let slider = if self.fills {
            // In a row what it grows by says how long it is, in a column the width.
            let slider = rune::row().grow(1.0);
            let slider = slider.min_w(TARGET).min_h(TARGET);
            if stands {
                slider.h_full().max_w(TARGET)
            } else {
                slider.w_full().max_h(TARGET)
            }
        } else {
            sized(rune::row(), self.width, TARGET)
        };
        let mut slider = slider
            .key(&*self.key)
            .role("slider")
            .orientation(if stands {
                Orientation::Vertical
            } else {
                Orientation::Horizontal
            })
            .label(self.label)
            .range_value(
                f64::from(self.scale.fit(self.value)),
                f64::from(low),
                f64::from(high),
            )
            .range_step(f64::from(self.scale.nudge()))
            .disabled(self.disabled)
            .focusable(true)
            .radius(TRACK * 0.5)
            .no_focus_ring()
            .press_group()
            .child(ground.paced(line));
        if let Some((_, alive)) = wave {
            let (stage, key) = (ground.stage().clone(), ground.scoped(&self.key));
            let (seen, held) = ((stage.clone(), key.clone()), self.wire.is_some());
            slider = slider
                .child(watch(alive, move |on| {
                    let (stage, key) = &seen;
                    stage.wave(key, |wave| wave.see(on));
                }))
                .on_pressing_change_any(move |down, tx| {
                    stage.wave(&key, |wave| wave.hold(down && held));
                    tx.live_only();
                });
        }
        if let Some(words) = self.spoken {
            slider = slider.a11y_value(words);
        }
        match self.wire {
            Some(wire) if !self.disabled => wire(slider, self.scale, self.value, stands),
            _ => slider,
        }
    }

    /// What it draws before the handle where it is a wave, in this colour, and what has to be held
    /// for as long as it is there.
    fn wave(&self, ground: &Ground<'_>, color: Color) -> Option<(Drawn, Rc<()>)> {
        let run = Run {
            on: self.wavy?,
            calm: ground.env().reduced_motion,
            color,
            tint: ground.on_its_way(color, None),
        };
        let key = ground.scoped(&self.key);
        Some(ground.stage().wave(&key, |wave| wave.aim(run)))
    }
}

/// The line before the handle, as long as its parent but for the gap.
fn running(drawn: &Drawn, stands: bool) -> El {
    // `way` leads from the least value on, and the parent is so long that way.
    let line = |way: fn([f32; 2]) -> (Way, f32)| {
        drawn.on(
            rune::el().w_full().h_full(),
            move |shape, size, scale, shown| {
                let (way, long) = way(size);
                let span = [0.0, long - GAP];
                wave::line(shape, way, span, SLIM, scale, (shown.crest, shown.color))
            },
        )
    };
    if stands {
        line(|[w, h]| (Way::Straight([w * 0.5, h], [0.0, -1.0]), h))
    } else {
        either([
            line(|[w, h]| (Way::Straight([0.0, h * 0.5], [1.0, 0.0]), w)),
            line(|[w, h]| (Way::Straight([w, h * 0.5], [-1.0, 0.0]), w)),
        ])
    }
}

fn wire<S: 'static, F: Fn(&mut S, f32, bool) + 'static>(
    slider: El,
    scale: Scale,
    value: f32,
    stands: bool,
    change: &Rc<F>,
) -> El {
    let hand = || Rc::clone(change);
    let (dragged, stepped, ended, set) = (hand(), hand(), hand(), hand());
    slider
        // A finger that goes across it moves the page.
        .touch_drag_axis(!stands)
        .on_drag(move |state: &mut S, drag, tx| {
            drag_to(scale, value, stands, drag, tx, |to, done| {
                dragged(state, to, done);
            });
        })
        .on_step(move |state: &mut S, steps, _| {
            #[expect(clippy::cast_precision_loss, reason = "one or ten steps")]
            let to = scale.fit(scale.fit(value) + steps as f32 * scale.nudge());
            stepped(state, to, true);
        })
        .on_step_limit(move |state: &mut S, last, _| {
            ended(
                state,
                scale.fit(if last { scale.high } else { scale.low }),
                true,
            );
        })
        .on_set_value(move |state: &mut S, to, _| {
            #[expect(clippy::cast_possible_truncation, reason = "a number on a slider")]
            set(state, scale.fit(to as f32), true);
        })
}

/// One event of a drag. A press on the handle takes hold of it where it is, and one beside it
/// brings it there.
fn drag_to(
    scale: Scale,
    value: f32,
    stands: bool,
    drag: &mut Drag,
    tx: &mut Tx,
    change: impl FnOnce(f32, bool),
) {
    let backward = drag.direction() == Direction::Rtl;
    let (along, width) = match (stands, backward) {
        (true, _) => (drag.h - drag.y, drag.h),
        (false, true) => (drag.w - drag.x, drag.w),
        (false, false) => (drag.x, drag.w),
    };
    if drag.phase == Phase::Down {
        let [handle, _] = HANDLE;
        let middle = handle * 0.5 + scale.share(value) * (width - handle).max(1.0);
        let off = along - middle;
        // The gaps belong to the handle: nobody hits 4 points.
        let held = off.abs() <= handle * 0.5 + GAP;
        // Kept for the rest of the drag: how far from its middle it is held, and where it was.
        drag.set_data_xy([if held { off } else { 0.0 }, value]);
        if held {
            return;
        }
    }
    let [off, before] = drag.data_xy();
    // The handle is where the pointer is, and not on its way there.
    tx.instant();
    if drag.cancelled() {
        change(before, true);
    } else {
        change(scale.at(along - off, width), drag.phase == Phase::Up);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_stays_within_its_ends_and_on_its_steps() {
        let scale = |low, high, step| Scale { low, high, step };
        let plain = scale(0.0, 1.0, None);
        for (value, fitted) in [(-1.0, 0.0), (0.3, 0.3), (7.0, 1.0), (f32::NAN, 0.0)] {
            assert!((plain.fit(value) - fitted).abs() < 1e-6, "{value}");
        }
        let steps = scale(1.0, 2.0, Some(0.3));
        for (value, fitted) in [(1.1, 1.0), (1.2, 1.3), (1.99, 1.9), (2.0, 1.9)] {
            assert!((steps.fit(value) - fitted).abs() < 1e-5, "{value}");
        }
        // Ends that make no sense, and a width that does not either.
        for odd in [scale(3.0, 1.0, None), scale(1.0, 1.0, Some(0.0))] {
            let odd = odd.sound();
            assert!(odd.share(2.0).abs() < 1e-6);
            assert!(odd.at(f32::NAN, 0.0).is_finite());
        }
        // Ticks between the middles of the round ends, without the one that has the dot.
        let quarters = scale(0.0, 1.0, Some(0.25));
        let ticks: Vec<f32> = quarters.ticks(116.0).collect();
        assert_eq!(ticks, [0.0, 0.25, 0.5, 0.75]);
        assert_eq!(steps.ticks(116.0).count(), 4);
        for none in [
            plain,
            scale(0.0, 1.0, Some(0.05)),
            scale(0.0, 1.0, Some(0.0)),
            scale(0.0, 1.0, Some(f32::NAN)),
            scale(1.0, 1.0, Some(1.0)),
        ] {
            assert_eq!(none.ticks(116.0).count(), 0, "{none:?}");
        }
        // The handle's middle goes from 2 to 98 on a slider 100 long.
        assert!((plain.at(2.0, 100.0)).abs() < 1e-6);
        assert!((plain.at(50.0, 100.0) - 0.5).abs() < 1e-6);
        assert!((plain.at(98.0, 100.0) - 1.0).abs() < 1e-6);
    }
}
