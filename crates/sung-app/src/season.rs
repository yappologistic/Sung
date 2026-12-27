//! A little weather: snow, petals, leaves or fireflies, behind whatever there is to read.
//!
//! What falls is moved on 30 times a second and drawn as plain shapes. It stands still, and costs
//! nothing, while the window is hidden or not in use, on a battery to be spared and with less
//! movement. A new song is a gust, and so is a hand that sweeps through it. Some of what comes down
//! on the player stays there for a while.
//!
//! This is the one thing here that does not move on the theme's springs: nothing holds a flake, so
//! nothing pulls it anywhere.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, SystemTime};

use rune::{
    Color, El, LiveRev, LocalTime, Path as Outline, Shape, Tx, WakeKey, canvas_with,
    canvas_with_live, el,
};
use sung_model::{Season, TrackId};
use sung_theme::weather;

use crate::App;

/// Between two pictures: 30 a second.
const STEP: f64 = 1.0 / 30.0;
/// A longer wait than this was no pause between two pictures.
const LONGEST: f64 = 0.1;
/// So many points of the window for each of them.
const ROOM: f32 = 26_000.0;
/// More are never there.
const MOST: usize = 64;
/// More than these never lie on the player.
const LYING: usize = 26;
/// How long one lies there, in seconds, and how long it takes to go.
const LIES: f32 = 26.0;
const GOES: f32 = 3.0;
/// How far around the pointer the air moves with it.
const NEAR: f32 = 110.0;
/// How strong a gust is that a new song brings, in points a second.
const GUST: f32 = 260.0;
/// How long the air takes to be still again, in seconds, to a third.
const CALMS: f32 = 0.9;
/// One of what falls.
#[derive(Clone, Copy, Debug, Default)]
struct Flake {
    x: f32,
    y: f32,
    /// How near it is, from 0.5 to 1: near ones are larger and fall faster.
    near: f32,
    /// Where it is in its swaying, and how fast that is.
    sway: f32,
    pace: f32,
    /// How it is turned.
    turn: f32,
    /// How the air carries it beside its falling.
    wind: [f32; 2],
    /// Which of the shades it has.
    shade: u8,
    /// How long it has been lying, if it does.
    lies: Option<f32>,
}

/// All of it.
#[derive(Debug, Default)]
pub(crate) struct Weather {
    flakes: Rc<RefCell<Vec<Flake>>>,
    drawn: Option<LiveRev>,
    /// What falls now, and how large the window is that it was made for.
    kind: Option<Season>,
    size: [f32; 2],
    dice: Dice,
    last: Option<f64>,
    /// Where the pointer was, and how fast it goes.
    pointer: Cell<Option<([f32; 2], f64)>>,
    sweep: Cell<([f32; 2], [f32; 2])>,
    song: Option<TrackId>,
}

/// Numbers that look like any.
#[derive(Debug)]
struct Dice(u32);

impl Default for Dice {
    fn default() -> Self {
        Self(0x9e37_79b9)
    }
}

impl Dice {
    /// The next, from 0 to 1 (Marsaglia, "Xorshift RNGs", 2003).
    fn roll(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        let [high, low, ..] = self.0.to_be_bytes();
        f32::from(u16::from_be_bytes([high, low])) / 65_535.0
    }

    fn between(&mut self, from: f32, to: f32) -> f32 {
        from + (to - from) * self.roll()
    }
}

/// The time since 1970, in milliseconds.
fn now_ms() -> i64 {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    since.map_or(0, |since| i64::try_from(since.as_millis()).unwrap_or(0))
}

/// The month it is, from 1.
fn month() -> u8 {
    u8::try_from(LocalTime::at(now_ms()).month).unwrap_or(1)
}

/// What it falls through, in points: the size of the window, and the upper edge of the player with
/// its two ends, if that is there.
#[derive(Clone, Copy, Debug, Default)]
struct Scape {
    size: [f32; 2],
    ledge: Option<[f32; 3]>,
}

impl Flake {
    /// A new one somewhere above the window, or anywhere if it is only being filled.
    fn new(kind: Season, [wide, high]: [f32; 2], dice: &mut Dice, anywhere: bool) -> Self {
        let near = dice.between(0.5, 1.0);
        Self {
            x: dice.between(-0.05, 1.05) * wide,
            y: if anywhere || kind == Season::Fireflies {
                dice.between(0.0, 1.0) * high
            } else {
                -dice.between(16.0, 80.0)
            },
            near,
            sway: dice.between(0.0, std::f32::consts::TAU),
            pace: dice.between(0.7, 1.3),
            turn: dice.between(0.0, std::f32::consts::TAU),
            wind: [0.0; 2],
            shade: if dice.roll() < 0.5 {
                0
            } else if dice.roll() < 0.6 {
                1
            } else {
                2
            },
            lies: None,
        }
    }

    /// Goes on for `seconds`.
    fn go(&mut self, kind: Season, seconds: f32) {
        let calm = (-seconds / CALMS).exp();
        self.wind = self.wind.map(|speed| speed * calm);
        self.sway += self.pace * seconds * if kind == Season::Snow { 1.1 } else { 1.7 };
        let (sin, cos) = self.sway.sin_cos();
        let [across, down, turning] = match kind {
            Season::Petals => [16.0 * sin + 6.0, 27.0 + 7.0 * cos, 0.9 * cos],
            // A leaf swings, and falls fastest in the middle of its swing.
            Season::Leaves => [34.0 * cos, 25.0 + 17.0 * cos.abs(), 1.1 * -sin],
            Season::Fireflies => [13.0 * sin, 9.0 * (self.sway * 0.63).cos(), 0.0],
            Season::Snow | Season::Off | Season::Calendar => [8.0 * sin, 30.0, 0.0],
        };
        self.x += (across + self.wind[0]) * self.near * seconds;
        self.y += (down + self.wind[1]) * self.near * seconds;
        self.turn += turning * self.pace * seconds;
    }
}

/// Moves all of them on by `seconds`. The air is moved at a place, and that fast.
fn go(
    flakes: &mut [Flake],
    kind: Season,
    scape: &Scape,
    seconds: f32,
    (place, sweep): ([f32; 2], [f32; 2]),
    gust: f32,
    dice: &mut Dice,
) {
    let [wide, high] = scape.size;
    let mut lying = flakes.iter().filter(|flake| flake.lies.is_some()).count();
    for flake in flakes {
        let off = [flake.x - place[0], flake.y - place[1]];
        let far = off[0].hypot(off[1]);
        let swept = (1.0 - far / NEAR).max(0.0);
        let blown = swept > 0.0 && sweep[0].hypot(sweep[1]) > 60.0;
        if blown {
            for (wind, speed) in flake.wind.iter_mut().zip(sweep) {
                *wind += (speed * 0.5 - *wind) * swept;
            }
        }
        if gust != 0.0 {
            flake.wind[0] += gust * dice.between(0.6, 1.4);
            flake.wind[1] -= gust.abs() * dice.between(0.0, 0.35);
        }
        if let Some(since) = &mut flake.lies {
            *since += seconds;
            let ends = scape.ledge.filter(|_| gust == 0.0 && !blown);
            match ends {
                Some([top, left, right]) if (left..=right).contains(&flake.x) => {
                    flake.y = top;
                    if *since > LIES {
                        *flake = Flake::new(kind, scape.size, dice, false);
                        lying -= 1;
                    }
                    continue;
                }
                _ => {
                    flake.lies = None;
                    lying -= 1;
                }
            }
        }
        let before = flake.y;
        flake.go(kind, seconds);
        if let Some([top, left, right]) = scape.ledge
            && kind != Season::Fireflies
            && before < top
            && flake.y >= top
            && (left..=right).contains(&flake.x)
            && lying < LYING
        {
            flake.y = top;
            flake.lies = Some(dice.between(0.0, 0.4) * LIES);
            lying += 1;
        } else if kind == Season::Fireflies {
            flake.x = flake.x.rem_euclid(wide.max(1.0));
            flake.y = flake.y.rem_euclid(high.max(1.0));
        } else if flake.y > high + 20.0 || !(-80.0..=wide + 80.0).contains(&flake.x) {
            *flake = Flake::new(kind, scape.size, dice, false);
        }
    }
}

/// The colour of one of them, in the dark and in the light.
fn one_of(shades: &[[weather::Shade; 2]], flake: &Flake) -> [weather::Shade; 2] {
    let mut round = shades.iter().cycle();
    round
        .nth(usize::from(flake.shade))
        .copied()
        .unwrap_or(weather::SNOW)
}

/// Draws them into a window that is dark or not, as seen from a place in it.
fn draw(mut shape: Shape, flakes: &[Flake], kind: Season, dark: bool, from: [f32; 2]) -> Shape {
    let ink = |[dim, bright]: [weather::Shade; 2]| {
        let [red, green, blue] = if dark { dim } else { bright };
        Color::srgb_u8(red, green, blue)
    };
    for flake in flakes {
        let at = [flake.x - from[0], flake.y - from[1]];
        let left = flake
            .lies
            .map_or(1.0, |since| ((LIES - since) / GOES).clamp(0.0, 1.0));
        match kind {
            Season::Petals => {
                let shade = one_of(&weather::PETALS, flake);
                // It is a little bowl that shows its side as it turns.
                let flat = if flake.lies.is_some() {
                    0.4
                } else {
                    0.45 + 0.55 * flake.sway.cos().abs()
                };
                let size = 9.5 * flake.near;
                let petal = petal(at, size, size * 0.72 * flat).rotated(flake.turn, at);
                shape = shape.fill_path(&petal, ink(shade).alpha(left));
            }
            Season::Leaves => {
                let shade = one_of(&weather::LEAVES, flake);
                let flat = if flake.lies.is_some() {
                    0.45
                } else {
                    0.4 + 0.6 * (flake.sway * 0.7).cos().abs()
                };
                let size = 14.0 * flake.near;
                let turn = if flake.lies.is_some() {
                    0.25 * flake.turn.sin()
                } else {
                    flake.turn
                };
                let leaf = leaf(at, size, size * 0.46 * flat).rotated(turn, at);
                let (sin, cos) = turn.sin_cos();
                let stem = |far: f32| [at[0] + cos * far, at[1] + sin * far];
                shape = shape.fill_path(&leaf, ink(shade).alpha(left)).line(
                    stem(size),
                    stem(size * 1.42),
                    1.0,
                    rune::LineCap::Round,
                    ink(shade).alpha(left),
                );
            }
            Season::Fireflies => {
                let ink = ink(weather::FIREFLY);
                let [dim, bright] = weather::GLOW;
                let glow = if dark { dim } else { bright };
                // It lights up for a moment and is dark for longer.
                let lit = (flake.sway * 0.9 + flake.turn).sin().max(0.0).powi(3) * glow;
                if lit > 0.01 {
                    // Rings so faint and so close that they are one glow.
                    let each = 1.0 - (1.0 - weather::HALO).powf(1.0 / f32::from(RINGS));
                    for ring in 1..=RINGS {
                        let size = 17.0 * f32::from(ring) / f32::from(RINGS);
                        shape = round(shape, at, size * flake.near, ink.alpha(lit * each));
                    }
                    shape = round(shape, at, 2.0 * flake.near, ink.alpha(lit));
                }
            }
            Season::Snow | Season::Off | Season::Calendar => {
                let size = 1.2 + 2.8 * (flake.near - 0.5) * 2.0;
                let there = left * (0.45 + 0.55 * flake.near);
                shape = round(shape, at, size, ink(weather::SNOW).alpha(there));
            }
        }
    }
    shape
}

/// A disc around `at`.
fn round(shape: Shape, [x, y]: [f32; 2], radius: f32, ink: Color) -> Shape {
    let place = [x - radius, y - radius, 2.0 * radius, 2.0 * radius];
    shape.rounded_rect_corners(place, [radius; 4], ink)
}

/// A petal around `at`: round at one end and notched at the other.
fn petal([x, y]: [f32; 2], long: f32, wide: f32) -> Outline {
    Outline::new()
        .move_to([x - long, y])
        .cubic_to(
            [x - long * 0.5, y - wide * 1.25],
            [x + long * 0.7, y - wide * 1.2],
            [x + long, y - wide * 0.35],
        )
        .line_to([x + long * 0.72, y])
        .line_to([x + long, y + wide * 0.35])
        .cubic_to(
            [x + long * 0.7, y + wide * 1.2],
            [x - long * 0.5, y + wide * 1.25],
            [x - long, y],
        )
        .close()
}

/// A leaf around `at`, with a point at either end.
fn leaf([x, y]: [f32; 2], long: f32, wide: f32) -> Outline {
    Outline::new()
        .move_to([x - long, y])
        .cubic_to(
            [x - long * 0.45, y - wide * 1.5],
            [x + long * 0.35, y - wide * 1.3],
            [x + long, y],
        )
        .cubic_to(
            [x + long * 0.35, y + wide * 1.3],
            [x - long * 0.45, y + wide * 1.5],
            [x - long, y],
        )
        .close()
}

/// A few of what falls, on a ground of this size, to choose by.
pub(crate) fn sketch(kind: Season, dark: bool, size: [f32; 2]) -> El {
    let mut dice = Dice::default();
    let mut flakes: Vec<Flake> = (0..FEW)
        .map(|_| Flake::new(kind, size, &mut dice, true))
        .collect();
    for (flake, place) in flakes.iter_mut().zip(PLACES) {
        (flake.x, flake.y) = (place[0] * size[0], place[1] * size[1]);
        // Each of them lit, for a picture that stands still.
        flake.turn = std::f32::consts::FRAC_PI_2 - flake.sway * 0.9;
    }
    canvas_with(move |_, _| draw(Shape::new(), &flakes, kind, dark, [0.0; 2]))
        .size(size[0], size[1])
}

/// The rings of the light around a firefly.
const RINGS: u8 = 11;

/// How many a sketch has, and where, in shares of it.
const FEW: usize = 8;
const PLACES: [[f32; 2]; FEW] = [
    [0.14, 0.24],
    [0.36, 0.62],
    [0.52, 0.2],
    [0.68, 0.76],
    [0.84, 0.36],
    [0.2, 0.84],
    [0.92, 0.84],
    [0.6, 0.48],
];

impl App {
    /// What falls at this time of the year.
    pub(crate) fn in_season(&self) -> Season {
        Season::in_month(month(), self.engine.is_north())
    }

    /// What is to fall.
    fn wanted(&self) -> Season {
        match self.now.settings.stage.season {
            Season::Calendar => self.in_season(),
            one => one,
        }
    }

    /// Whether there is weather to be seen at all.
    fn has_weather(&self) -> bool {
        self.now.settings.stage.season != Season::Off && !self.still()
    }

    /// Moves the weather on. Returns whether another one has come, or the last has gone.
    pub(crate) fn blow(&mut self, clock: f64, key: WakeKey, tx: &mut Tx) -> bool {
        if !self.has_weather() {
            let was = self.weather.kind.is_some();
            if was {
                self.weather = Weather::default();
            }
            return was;
        }
        let kind = self.wanted();
        let other = self.weather.kind.replace(kind) != Some(kind);
        // Asked for only while there is somebody to see it.
        let seen = tx.window_visible() && self.glass.env().focused && !self.is_video_wide();
        let runs = seen && !self.now.saves_power();
        let layout = self.layout.get();
        let size = [layout.width, layout.height];
        let song = self.now.player.track.as_ref().map(|track| track.id.clone());
        let covered = self.full.is_some() && !crate::playing::wants_bar(self);
        let ledge = layout.bar.filter(|_| !covered).map(|bar| {
            let top = layout.height - layout.floating();
            let round = sung_theme::metrics::PLAYER * 0.4;
            [top, bar.x + round, bar.end() - round]
        });
        let weather = &mut self.weather;
        let fresh = other || weather.drawn.is_none();
        if weather.drawn.is_none() {
            weather.drawn = Some(LiveRev::new());
        }
        if fresh || weather.size.map(f32::to_bits) != size.map(f32::to_bits) {
            let count = (size[0] * size[1] / ROOM).round().clamp(0.0, 64.0);
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "64 at most"
            )]
            let count = (count as usize).min(MOST);
            let mut flakes = weather.flakes.borrow_mut();
            if fresh {
                flakes.clear();
            }
            flakes.truncate(count);
            while flakes.len() < count {
                flakes.push(Flake::new(kind, size, &mut weather.dice, true));
            }
            weather.size = size;
        }
        if !runs {
            weather.last = None;
            weather.song = song;
            return fresh;
        }
        let gust = if song.is_some() && weather.song.is_some() && song != weather.song {
            if weather.dice.roll() < 0.5 {
                -GUST
            } else {
                GUST
            }
        } else {
            0.0
        };
        weather.song = song;
        let passed = weather.last.map_or(0.0, |last| clock - last);
        if passed + 0.002 < STEP && gust == 0.0 && weather.last.is_some() {
            // Somebody else asked for this picture.
            tx.wake_after_key(key, Duration::from_secs_f64(STEP - passed));
            return fresh;
        }
        weather.last = Some(clock);
        #[expect(clippy::cast_possible_truncation, reason = "a tenth at most")]
        let passed = passed.clamp(0.0, LONGEST) as f32;
        let scape = Scape { size, ledge };
        let sweep = weather.sweep.take();
        let mut flakes = weather.flakes.borrow_mut();
        go(
            &mut flakes,
            kind,
            &scape,
            passed,
            sweep,
            gust,
            &mut weather.dice,
        );
        drop(flakes);
        if let Some(drawn) = &weather.drawn {
            drawn.bump();
        }
        tx.wake_after_key(key, Duration::from_secs_f64(STEP));
        fresh
    }

    /// The pointer goes through the weather.
    pub(crate) fn stir(&self, at: [f32; 2], clock: f64) {
        let before = self.weather.pointer.replace(Some((at, clock)));
        if let Some((from, then)) = before
            && clock > then
        {
            #[expect(clippy::cast_possible_truncation, reason = "a moment")]
            let passed = (clock - then).clamp(0.004, 1.0) as f32;
            let speed = |to: f32, from: f32| ((to - from) / passed).clamp(-900.0, 900.0);
            let speeds = [speed(at[0], from[0]), speed(at[1], from[1])];
            self.weather.sweep.set((at, speeds));
        }
    }

    /// The weather behind a part of the window that begins at `at` and is so large.
    pub(crate) fn weather(&self, at: [f32; 2], [wide, high]: [f32; 2]) -> Option<El> {
        let kind = self.weather.kind.filter(|_| self.has_weather())?;
        let flakes = Rc::clone(&self.weather.flakes);
        let dark = self.theme().dark;
        let drawn = self.weather.drawn.as_ref()?;
        let picture = canvas_with_live(drawn, move |_, _, shape| {
            draw(shape, &flakes.borrow(), kind, dark, at)
        });
        Some(
            el().key(format!("weather {}", kind.name()))
                .absolute(0.0, 0.0)
                .size(wide, high)
                .clip_rounded(0.0)
                .inert()
                .a11y_hidden()
                .child(picture.absolute(0.0, 0.0).size(wide, high)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCAPE: Scape = Scape {
        size: [1200.0, 800.0],
        ledge: Some([700.0, 100.0, 1100.0]),
    };
    const KINDS: [Season; 4] = [
        Season::Snow,
        Season::Petals,
        Season::Fireflies,
        Season::Leaves,
    ];

    fn filled(kind: Season, dice: &mut Dice) -> Vec<Flake> {
        let new = |_| Flake::new(kind, SCAPE.size, dice, true);
        (0..MOST).map(new).collect()
    }

    /// For ten minutes, with a gust now and then and a hand in it: each stays near the window, the
    /// numbers stay numbers, and only so many lie on the player, on its edge and within its ends.
    #[test]
    fn it_never_leaves_nor_piles_up() {
        for kind in KINDS {
            let mut dice = Dice::default();
            let mut flakes = filled(kind, &mut dice);
            let mut lay = 0;
            for step in 0..18_000 {
                let gust = if step % 5_000 == 4_999 { GUST } else { 0.0 };
                let sweep = if step % 900 < 5 { 700.0 } else { 0.0 };
                let sweep = ([600.0, 690.0], [sweep, -100.0]);
                go(
                    &mut flakes,
                    kind,
                    &SCAPE,
                    1.0 / 30.0,
                    sweep,
                    gust,
                    &mut dice,
                );
                let lying = flakes.iter().filter(|flake| flake.lies.is_some());
                let count = lying.clone().count();
                assert!(count <= LYING);
                lay = lay.max(count);
                for flake in lying {
                    assert_eq!(flake.y, 700.0);
                    assert!((100.0..=1100.0).contains(&flake.x));
                }
                for flake in &flakes {
                    assert!((-100.0..=1300.0).contains(&flake.x), "{kind:?} {flake:?}");
                    assert!((-140.0..=840.0).contains(&flake.y), "{kind:?} {flake:?}");
                }
            }
            let most = if kind == Season::Fireflies { 0 } else { LYING };
            assert_eq!(
                lay, most,
                "{kind:?}: as many as may, or the bound is not tried"
            );
        }
    }

    #[test]
    fn a_new_song_blows_the_player_clean() {
        let mut dice = Dice::default();
        let mut flakes = filled(Season::Snow, &mut dice);
        let calm = ([0.0; 2], [0.0; 2]);
        for _ in 0..3_000 {
            go(
                &mut flakes,
                Season::Snow,
                &SCAPE,
                1.0 / 30.0,
                calm,
                0.0,
                &mut dice,
            );
        }
        assert!(flakes.iter().any(|flake| flake.lies.is_some()));
        go(
            &mut flakes,
            Season::Snow,
            &SCAPE,
            1.0 / 30.0,
            calm,
            GUST,
            &mut dice,
        );
        assert!(flakes.iter().all(|flake| flake.lies.is_none()));
        assert!(flakes.iter().all(|flake| flake.wind[0] > 0.0));
    }
}
