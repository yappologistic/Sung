//! Sliders that take the room there is.

use std::collections::BTreeSet;

use rune::{Color, Cx, Direction, El, Key};
use rusty_glass::components::{Ground, Slider};
use rusty_glass::material3::{Fill, Seed};
use rusty_glass::{Env, Stage};

use crate::history::{Bare, FRAME};
use crate::rig::Dice;

const WINDOW: f32 = 1200.0;
/// The slider's own numbers: half of the handle, the gap beside it, and half of the track.
const HANDLE: f32 = 2.0;
const GAP: f32 = 6.0;
const ROUND: f32 = 8.0;

#[expect(
    clippy::struct_excessive_bools,
    reason = "independent wishes, as in the crate"
)]
#[derive(Clone, Debug, Default)]
struct App {
    glass: Stage,
    room: f32,
    /// How much of it something in the same line takes. Without one it is alone in a column.
    beside: Option<f32>,
    step: Option<f32>,
    value: f32,
    stands: bool,
    backward: bool,
    /// It has a length of its own and does not fill its parent.
    width: Option<f32>,
    /// It is a wave, and whether that runs.
    wavy: Option<bool>,
    calm: bool,
    /// It is not in the window.
    away: bool,
}

fn view(app: &App, cx: &mut Cx<App>) -> El {
    app.glass.set_env(Env {
        reduced_motion: app.calm,
        ..Env::of(cx, Color::BLACK)
    });
    let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
    let page = Fill {
        color: scheme.surface,
        ink: scheme.on_surface,
    };
    let ground = Ground::solid(&scheme, &app.glass, page);
    let mut slider = Slider::new("slider", "Level", app.value)
        .on_change(|app: &mut App, value, _| app.value = value);
    slider = match app.width {
        Some(width) => slider.width(width),
        None => slider.fills(),
    };
    if let Some(step) = app.step {
        slider = slider.step(step);
    }
    if app.stands {
        slider = slider.vertical();
    }
    if let Some(running) = app.wavy {
        slider = slider.wavy(running);
    }
    let slider = match (app.width, app.stands) {
        (Some(_), false) => slider.on(&ground).min_w(0.0).shrink(),
        (Some(_), true) => slider.on(&ground).min_h(0.0).shrink(),
        (None, _) => slider.on(&ground),
    };
    let other = |long: f32| {
        let other = rune::el().shrink_by(0.0);
        if app.stands {
            other.size(20.0, long)
        } else {
            other.size(long, 20.0)
        }
    };
    let content = match (app.beside, app.stands) {
        (Some(long), false) => rune::row().child(slider).child(other(long)),
        (Some(long), true) => rune::col().child(slider).child(other(long)),
        (None, false) => rune::col().child(slider),
        (None, true) => rune::row().child(slider),
    };
    let content = if app.stands {
        content.size(300.0, app.room)
    } else {
        content.size(app.room, 300.0)
    };
    let direction = if app.backward {
        Direction::Rtl
    } else {
        Direction::Ltr
    };
    rune::el().w_full().h_full().fill(scheme.surface).child(
        content
            .absolute(if app.away { 5000.0 } else { 0.0 }, 0.0)
            .dir(direction),
    )
}

fn window(app: App) -> Bare<App> {
    let mut rig = Bare::sized((WINDOW, WINDOW), app, view, |app| &app.glass);
    // The first frame may be the only one, as in a picture of the window.
    rig.frame(FRAME);
    rig
}

fn place(rig: &Bare<App>) -> [f32; 4] {
    let all = rig.runtime.elements();
    let slider = all.iter().find(|el| el.role == "slider");
    slider.unwrap().rect
}

/// How far from the least value the middles of the dots are that can be seen, in order.
fn dots(rig: &Bare<App>) -> Vec<f32> {
    let app = &rig.runtime.state;
    let [x, y, w, h] = place(rig);
    let mut dots: Vec<f32> = (rig.runtime.elements().iter())
        .filter(|el| (el.rect[2] - 4.0).abs() < 0.01 && (el.rect[3] - 4.0).abs() < 0.01)
        .filter(|el| el.visible[2] > 2.0 && el.visible[3] > 2.0)
        .map(|el| {
            let [across, down] = [el.rect[0] + 2.0 - x, el.rect[1] + 2.0 - y];
            // In the middle of the track.
            let (off, along) = match (app.stands, app.backward) {
                (true, _) => (across - w * 0.5, h - down),
                (false, true) => (down - h * 0.5, w - across),
                (false, false) => (down - h * 0.5, across),
            };
            assert!(off.abs() < 0.6, "{off}");
            along
        })
        .collect();
    dots.sort_by(f32::total_cmp);
    dots
}

/// It is as long as the room, a press anywhere on it gives the value of that place, and each step
/// has its tick there, unless they would stand too near to each other.
#[test]
fn a_slider_fills_its_parent() {
    let mut dice = Dice::new(7);
    let [mut ticked, mut plain] = [0; 2];
    for round in 0..160 {
        let step = [None, Some(0.5), Some(0.2), Some(0.05), Some(0.01)][round % 5];
        let app = App {
            room: 50.0 + 1100.0 * dice.next() * dice.next(),
            beside: (dice.next() < 0.5).then(|| 60.0 * dice.next()),
            step,
            value: dice.next(),
            stands: dice.next() < 0.3,
            backward: dice.next() < 0.5,
            ..App::default()
        };
        let room = app.room - app.beside.unwrap_or(0.0);
        let mut tell = format!("{app:?}");
        tell.replace_range(..tell.find("room").unwrap(), "");
        let (stands, backward) = (app.stands, app.backward);
        let mut rig = window(app);
        for again in 0..2 {
            let [x, y, w, h] = place(&rig);
            let (long, across) = if stands { (h, w) } else { (w, h) };
            assert!((long - room.max(48.0)).abs() < 0.6, "{tell}: {long}");
            assert!((across - 48.0).abs() < 0.1, "{tell}: {across}");
            let value = rig.runtime.state.value;
            let stop = step.map_or(value, |step| (value / step).round() * step);
            let handle = HANDLE + stop.min(1.0) * (long - 2.0 * HANDLE);
            let every = step.filter(|step| step * (long - 2.0 * ROUND) >= 12.0);
            let mut wanted = Vec::new();
            for count in 0..=100_u8 {
                let share = every.map_or(0.0, |step| f32::from(count) * step);
                if share < 1.0 - 1e-3 && (count == 0 || share > 0.0) && every.is_some() {
                    wanted.push(ROUND + share * (long - 2.0 * ROUND));
                }
            }
            wanted.push(long - ROUND);
            // Under the handle and in the gaps beside it is no track to stand on.
            let clear = |at: &f32| (at - handle).abs() > HANDLE + GAP + 2.0;
            let seen = dots(&rig);
            for at in wanted.iter().filter(|at| clear(at)) {
                let twice = seen.iter().filter(|dot| (*dot - at).abs() < 0.6).count();
                assert_eq!(twice, 1, "{tell}: {at} of {long} in {seen:?}");
            }
            for dot in seen.iter().filter(|dot| clear(dot)) {
                let known = wanted.iter().any(|at| (dot - at).abs() < 0.6);
                assert!(known, "{tell}: {dot} of {long}, {wanted:?}");
            }
            ticked += usize::from(every.is_some());
            plain += usize::from(step.is_some() && every.is_none());
            // Beside the handle, which moves nothing until it is dragged.
            let share = if again == 0 { 0.93 } else { 0.07 };
            let share = if (share - stop).abs() * long < 14.0 {
                1.0 - share
            } else {
                share
            };
            let along = HANDLE + share * (long - 2.0 * HANDLE);
            let [px, py] = match (stands, backward) {
                (true, _) => [x + w * 0.5, y + h - along],
                (false, true) => [x + w - along, y + h * 0.5],
                (false, false) => [x + along, y + h * 0.5],
            };
            rig.runtime.pointer_move(px, py);
            rig.runtime.pointer_down(px, py);
            rig.runtime.pointer_up(px, py);
            rig.rest();
            let wanted = step.map_or(share, |step| (share / step).round() * step);
            let value = rig.runtime.state.value;
            if (share - stop).abs() * long > 14.0 {
                assert!((value - wanted).abs() < 0.02, "{tell}: {value}, {wanted}");
            }
        }
    }
    assert!(ticked > 40 && plain > 40, "{ticked}, {plain}");
}

/// Also one with a length of its own that the app gave less room: its ticks are where its steps are.
#[test]
fn a_slider_without_enough_room_keeps_its_ticks_on_its_steps() {
    for backward in [false, true] {
        for stands in [false, true] {
            for (room, count) in [(90.0, 5), (130.0, 5), (60.0, 1), (400.0, 5)] {
                let app = App {
                    room,
                    beside: Some(10.0),
                    step: Some(0.25),
                    value: 1.0,
                    stands,
                    backward,
                    width: Some(300.0),
                    ..App::default()
                };
                let rig = window(app);
                let [_, _, w, h] = place(&rig);
                let long = if stands { h } else { w };
                assert!((long - (room - 10.0).min(300.0)).abs() < 0.6, "{long}");
                let seen = dots(&rig);
                // The last is under the handle at the end.
                assert!(seen.len() + 1 >= count, "{room}: {seen:?}");
                for (index, dot) in seen.iter().enumerate().take(count - 1) {
                    #[expect(clippy::cast_precision_loss, reason = "a handful")]
                    let at = ROUND + index as f32 * 0.25 * (long - 2.0 * ROUND);
                    assert!((dot - at).abs() < 0.6, "{room}: {dot}, {at}");
                }
            }
        }
    }
}

#[test]
fn a_slider_in_no_room_at_all_still_paints_and_answers() {
    for room in [0.0, 1.0, f32::NAN, f32::INFINITY, -40.0, 1e9] {
        for step in [None, Some(0.1), Some(1e-9), Some(f32::NAN)] {
            for value in [0.0, 1e-9, 0.5, 1.0, f32::NAN] {
                let mut rig = window(App {
                    room,
                    step,
                    value,
                    ..App::default()
                });
                rig.runtime.pointer_move(20.0, 24.0);
                rig.runtime.pointer_down(20.0, 24.0);
                rig.runtime.pointer_move(40.0, 24.0);
                rig.runtime.pointer_up(40.0, 24.0);
                rig.rest();
                let elements = rig.runtime.elements().len();
                assert!(elements < 500, "{room}, {step:?}: {elements}");
            }
        }
    }
}

/// Every way it can lie: how it stands, and which way it is read.
const WAYS: [(bool, bool); 3] = [(false, false), (false, true), (true, false)];

/// Whatever a person does with it: a wave is a slider like any other, and as large.
#[test]
fn a_wave_is_a_slider_like_any_other() {
    let mut dice = Dice::new(3);
    for (stands, backward) in WAYS {
        for step in [None, Some(0.2)] {
            let app = App {
                room: 300.0,
                value: 0.4,
                step,
                stands,
                backward,
                ..App::default()
            };
            let mut plain = window(app.clone());
            let mut wavy = window(App {
                wavy: Some(true),
                ..app
            });
            for _ in 0..60 {
                let mut place = || (dice.next() * 330.0, dice.next() * 60.0);
                let (along, across) = place();
                let at = if stands {
                    (across, along)
                } else {
                    (along, across)
                };
                let what = dice.next();
                for rig in [&mut plain, &mut wavy] {
                    let runtime = &mut rig.runtime;
                    match what {
                        0.0..0.2 => runtime.pointer_down(at.0, at.1),
                        0.2..0.4 => runtime.pointer_up(at.0, at.1),
                        0.4..0.7 => {
                            runtime.pointer_move(at.0, at.1);
                        }
                        0.7..0.75 => rig.key(Key::Tab),
                        0.75..0.8 => rig.key(Key::Home),
                        0.8..0.85 => rig.key(Key::End),
                        0.85..0.9 => rig.key(Key::PageUp),
                        _ => rig.key(Key::Left),
                    }
                    rig.frame(FRAME);
                }
                let [a, b] = [&plain, &wavy].map(|rig| rig.runtime.state.value);
                assert_eq!(a.to_bits(), b.to_bits(), "{what}: {a}, {b}");
                let [a, b] = [&plain, &wavy].map(|rig| {
                    let all = rig.runtime.elements();
                    let el = all.into_iter().find(|el| el.role == "slider").unwrap();
                    (el.rect.map(f32::to_bits), el.focusable, el.accessible_name)
                });
                assert_eq!(a, b);
            }
        }
    }
}

/// How many pixels have the accent across each point along a slider in a window of this size, from
/// the least value on.
fn ink(rig: &mut Bare<App>, size: usize) -> Vec<usize> {
    let pixels = rig.paint(0.0, true);
    let app = &rig.runtime.state;
    // The accent is more red than green, and nothing else here is by as much.
    let tint = |x: usize, y: usize| {
        let at = (y * size + x) * 4;
        pixels[at].abs_diff(pixels[at + 1]) > 25
    };
    let across = |along: usize| {
        let inked = (0..48).filter(|across| match (app.stands, app.backward) {
            (true, _) => tint(*across, size - 1 - along),
            (_, true) => tint(size - 1 - along, *across),
            _ => tint(along, *across),
        });
        inked.count()
    };
    (0..size).map(across).collect()
}

/// The handle takes the wave along with its gap, wherever it goes and however quickly.
#[test]
fn a_wave_ends_before_the_handle_in_every_frame() {
    for (stands, backward) in WAYS {
        let mut rig = Bare::sized(
            (300.0, 300.0),
            App {
                room: 300.0,
                value: 0.5,
                wavy: Some(true),
                stands,
                backward,
                ..App::default()
            },
            view,
            |app| &app.glass,
        );
        rig.frame(FRAME);
        rig.key(Key::Tab);
        let mut places = BTreeSet::new();
        for key in [Key::End, Key::PageDown, Key::Home, Key::PageUp, Key::End] {
            rig.key(key.clone());
            for frame in 0..30 {
                rig.frame(FRAME);
                let ink = ink(&mut rig, 300);
                let name = format!("{key:?} in {frame}, {stands} {backward}");
                places.insert(ink.iter().position(|ink| *ink > 20));
                let handle = ink.iter().position(|ink| *ink > 20).expect(&name);
                let end = ink[..handle].iter().rposition(|ink| *ink > 0);
                if let Some(end) = end.filter(|end| *end > 5 && *end + 2 < handle) {
                    let gap = handle - end - 1;
                    assert!((5..=7).contains(&gap), "{gap} at {name}");
                    assert!(ink[3..end - 1].iter().all(|ink| *ink > 2), "{name}");
                } else {
                    assert!(handle < 14, "no line at {name}");
                }
            }
        }
        assert!(places.len() > 20, "it leaps: {places:?}");
    }
}

type Change = fn(&mut App);

/// It runs while what it stands for does, and is quiet in a hand, out of sight and in peace.
#[test]
fn a_wave_asks_for_frames_only_while_it_runs() {
    let mut rig = window(App {
        room: 300.0,
        value: 0.5,
        wavy: Some(false),
        ..App::default()
    });
    let runs = |rig: &mut Bare<App>| {
        // Until it is up or down.
        for _ in 0..90 {
            rig.frame(FRAME);
        }
        let all = (0..20).filter(|_| {
            rig.frame(FRAME);
            rig.pass.animating()
        });
        let count = all.count();
        assert!(count == 0 || count == 20, "{count}");
        count > 0
    };
    assert!(!runs(&mut rig), "it stands still");
    let changes: [(Change, bool); 8] = [
        (|app| app.wavy = Some(true), true),
        (|app| app.calm = true, false),
        (|app| app.calm = false, true),
        (|app| app.away = true, false),
        (|app| app.away = false, true),
        // The app begins again with a new stage.
        (|app| app.glass = Stage::new(), true),
        (|app| app.wavy = None, false),
        (|app| app.wavy = Some(true), true),
    ];
    for (at, (change, wanted)) in changes.into_iter().enumerate() {
        rig.runtime.update(|app, _| change(app));
        assert_eq!(runs(&mut rig), wanted, "{at}");
    }
    rig.runtime.pointer_move(150.0, 24.0);
    rig.runtime.pointer_down(150.0, 24.0);
    assert!(!runs(&mut rig), "in a hand");
    rig.runtime.pointer_move(190.0, 24.0);
    assert!(!runs(&mut rig), "in a hand that moves");
    rig.runtime.pointer_up(190.0, 24.0);
    assert!(runs(&mut rig), "let go");
}
