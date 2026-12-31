//! The progress indicators, read back as pixels and as a screen reader has them.

use rune::{Color, Direction, El, ScrollSpec};
use rusty_glass::components::{Ground, Progress};
use rusty_glass::material3::Fill;
use rusty_glass::{Env, Stage};

use crate::components::{rig, scheme};
use crate::rig::{Rig, State, contrast, grey};

const BAR: [f32; 2] = [40.0, 40.0];
const RING: [f32; 2] = [40.0, 80.0];

type View = fn(&State) -> El;

/// The value of a test, in hundredths. A `page` past them is work of unknown length.
fn value(state: &State) -> Option<f32> {
    let hundredths = u8::try_from(state.page).ok().filter(|at| *at <= 100)?;
    Some(f32::from(hundredths) / 100.0)
}

/// The two as an app has them, plain or as waves.
fn pair<const WAVY: bool>(state: &State) -> [Progress; 2] {
    let words = format!("{} of 100 files", state.page);
    let bar = Progress::linear("bar", "Copy").spoken(words);
    let ring = Progress::circular("ring", "Save");
    [bar, ring].map(|one| {
        let one = one.value(value(state));
        if WAVY { one.wavy() } else { one }
    })
}

fn both<const WAVY: bool>(state: &State, ground: &Ground<'_>) -> El {
    let at = |[x, y]: [f32; 2], el: El| rune::el().absolute(x, y).child(el);
    let [bar, ring] = pair::<WAVY>(state);
    rune::el()
        .size(400.0, 200.0)
        .child(at(BAR, bar.on(ground)))
        .child(at(RING, ring.on(ground)))
}

fn on_a_page<const WAVY: bool>(state: &State) -> El {
    let scheme = scheme(state);
    let page = Fill {
        color: scheme.surface,
        ink: scheme.on_surface,
    };
    let ground = Ground::solid(&scheme, &state.glass, page);
    rune::el()
        .w_full()
        .h_full()
        .fill(page.color)
        .child(both::<WAVY>(state, &ground))
}

fn on_glass<const WAVY: bool>(state: &State) -> El {
    let scheme = scheme(state);
    let mut group = state.glass.group("card");
    let piece = group
        .piece("card", scheme.glass())
        .size(400.0, 200.0)
        .radius(28.0)
        .shown(!state.out);
    let ground = Ground::of(&scheme, &piece);
    let content = both::<WAVY>(state, &ground);
    let card = piece.child(content).el();
    rune::el()
        .w_full()
        .h_full()
        .fill(grey(0.6))
        .child(group.el(rune::row().child(card)))
}

/// In a page that scrolls, below what can be seen.
fn far_down<const WAVY: bool>(state: &State) -> El {
    rune::col()
        .w_full()
        .h_full()
        .scroll(ScrollSpec::default())
        .key("page")
        .child(
            rune::col()
                .w_full()
                .child(
                    rune::el()
                        .w_full()
                        .h(if state.out { 2000.0 } else { 100.0 }),
                )
                .child(on_a_page::<WAVY>(state).h(300.0)),
        )
}

fn near(a: Color, b: Color) -> bool {
    let apart = |a: f32, b: f32| (a - b).abs() < 0.02;
    apart(a.r, b.r) && apart(a.g, b.g) && apart(a.b, b.b)
}

/// How many frames of `count` are asked for.
fn asked(rig: &mut Rig, count: usize) -> usize {
    let mut asked = 0;
    for _ in 0..count {
        rig.frames(1);
        asked += usize::from(rig.moving());
    }
    asked
}

#[test]
fn a_value_is_drawn_where_it_is() {
    let Some(mut rig) = rig(on_a_page::<false>, |state| state.page = 25) else {
        return;
    };
    let scheme = scheme(&rig.stepper.runtime().state);
    let picture = rig.picture();
    let [x, y] = BAR;
    let at = |along: f32| picture.colour(x + along, y + 2.0);
    assert!(near(at(10.0), scheme.primary) && near(at(58.0), scheme.primary));
    assert!(near(at(64.0), scheme.surface), "the gap is open");
    let track = at(150.0);
    assert!(!near(track, scheme.surface) && !near(track, scheme.primary));
    assert!(near(at(238.0), scheme.primary), "the dot at the end");
    // A quarter of the ring is that between twelve and three.
    let [x, y] = RING;
    let on = |degrees: f32| {
        let (sin, cos) = degrees.to_radians().sin_cos();
        picture.colour(x + 20.0 + 18.0 * sin, y + 20.0 - 18.0 * cos)
    };
    for degrees in [3.0, 45.0, 87.0] {
        assert!(near(on(degrees), scheme.primary), "at {degrees}");
    }
    assert!(near(on(103.0), scheme.surface), "the gap is open");
    assert!(near(on(347.0), scheme.surface), "the gap is open");
    for degrees in [135.0, 225.0, 315.0] {
        assert!(near(on(degrees), track), "at {degrees}");
    }
}

/// The page itself stays where it is, and only the two turn.
fn turned<const WAVY: bool>(state: &State) -> El {
    let scheme = scheme(state);
    let (color, ink) = (scheme.surface, scheme.on_surface);
    let ground = Ground::solid(&scheme, &state.glass, Fill { color, ink });
    let at = |[x, y]: [f32; 2], el: El| {
        rune::el()
            .absolute(x, y)
            .child(rune::el().dir(Direction::Rtl).child(el))
    };
    let [bar, ring] = pair::<WAVY>(state);
    rune::el()
        .w_full()
        .h_full()
        .fill(color)
        .child(at(BAR, bar.on(&ground)))
        .child(at(RING, ring.on(&ground)))
}

#[test]
fn from_right_to_left_a_bar_is_a_mirror_and_a_ring_is_not() {
    // A wave is at rest only where the work has just begun.
    let views: [(usize, [View; 2]); 2] = [
        (30, [on_a_page::<false>, turned::<false>]),
        (5, [on_a_page::<true>, turned::<true>]),
    ];
    for (from, [one, other]) in views {
        let (Some(mut one), Some(mut other)) = (
            rig(one, |state| state.page = from),
            rig(other, |state| state.page = from),
        ) else {
            return;
        };
        for rig in [&mut one, &mut other] {
            rig.stepper.update(|state, _| state.page = 60);
        }
        for frame in 0..12 {
            one.frames(1);
            other.frames(1);
            let (a, b) = (one.picture(), other.picture());
            for (x, y) in (0..240).flat_map(|x| (40..50).map(move |y| (x, y))) {
                let same = a.pixel(40 + x, y) == b.pixel(279 - x, y);
                assert!(same, "bar at {x}, {y} in frame {frame}");
            }
            for (x, y) in (30..90).flat_map(|x| (70..130).map(move |y| (x, y))) {
                assert_eq!(a.pixel(x, y), b.pixel(x, y), "ring in frame {frame}");
            }
        }
    }
}

/// How much of each point across the bar is its line, from its beginning to the first gap, and the
/// first and the last row with any of it.
fn line(rig: &mut Rig) -> (Vec<f32>, [usize; 2]) {
    let scheme = scheme(&rig.stepper.runtime().state);
    let picture = rig.picture();
    let level = |color: Color| (color.r + color.g + color.b) / 3.0;
    let (page, accent) = (level(scheme.surface), level(scheme.primary));
    let mut rows = [usize::MAX, 0];
    let ink = (0_u8..240).map(|x| {
        let ink = (36_u8..56).map(|y| {
            let color = picture.colour(BAR[0] + f32::from(x) + 0.5, f32::from(y) + 0.5);
            let ink = ((page - level(color)) / (page - accent)).clamp(0.0, 1.0);
            if ink > 0.1 {
                rows = [rows[0].min(y.into()), rows[1].max(y.into())];
            }
            ink
        });
        ink.sum()
    });
    let line: Vec<f32> = ink.collect();
    let end = line.iter().position(|ink| *ink < 0.05).unwrap();
    (line[..end].to_vec(), rows)
}

/// As a wave it is as long as it is without, equally thick everywhere, and no higher than it says.
/// What has only begun and what is nearly done is straight, and so is all where motion is reduced.
#[test]
fn a_wave_is_the_same_line_but_for_its_waves() {
    for page in [5, 40, 60, 80, 97] {
        for calm in [false, true] {
            let with = |state: &mut State| {
                state.page = page;
                state.env = Some(Env {
                    reduced_motion: calm,
                    ..Env::default()
                });
            };
            let views = [on_a_page::<false>, on_a_page::<true>];
            let [Some(mut plain), Some(mut wavy)] = views.map(|view| {
                let mut rig = Rig::new((400.0, 200.0), 1.0, |state| {
                    state.view = view;
                    with(state);
                })?;
                rig.frames(90);
                Some(rig)
            }) else {
                return;
            };
            let waves = !calm && (10..95).contains(&page);
            let (known, _) = line(&mut plain);
            let mut all = [usize::MAX, 0];
            for frame in 0..if waves { 60 } else { 3 } {
                wavy.frames(1);
                let (ink, rows) = line(&mut wavy);
                all = [all[0].min(rows[0]), all[1].max(rows[1])];
                assert!(ink.len().abs_diff(known.len()) <= 1, "{page} in {frame}");
                // Steepest it leans by 1 to 2, and a cut through it is longer by a ninth.
                let whole = &ink[3..ink.len() - 3];
                let thick = whole.iter().all(|ink| (3.6..4.8).contains(ink));
                assert!(thick, "{page} in {frame}: {whole:?}");
            }
            let high = if waves { [40, 49] } else { [43, 46] };
            assert_eq!(all, high, "{page}, {calm}");
        }
    }
}

/// A wave runs for as long as it is there and in sight, and for no view.
#[test]
fn a_wave_keeps_the_window_awake_only_while_it_runs() {
    let Some(mut one) = rig(on_a_page::<true>, |state| state.page = 5) else {
        return;
    };
    assert_eq!(asked(&mut one, 10), 0, "it has only begun");
    one.stepper.update(|state, _| state.page = 40);
    one.frames(5);
    let views = one.stepper.runtime().state.views.get();
    assert_eq!(asked(&mut one, 120), 120);
    assert_eq!(one.stepper.runtime().state.views.get(), views);
    one.stepper.update(|state, _| state.page = 97);
    assert!((10..120).contains(&one.settle()), "it is nearly done");
    for view in [on_glass::<true>, far_down::<true>] as [fn(&State) -> El; 2] {
        let Some(mut rig) = rig(view, |state| (state.page, state.out) = (40, true)) else {
            return;
        };
        for out in [true, false, true] {
            rig.stepper.update(|state, _| state.out = out);
            rig.frames(60);
            let want = if out { 0 } else { 20 };
            assert_eq!(asked(&mut rig, 20), want, "out of sight: {out}");
        }
    }
}

#[test]
fn a_screen_reader_hears_what_is_done_or_that_nobody_knows() {
    let Some(mut rig) = rig(on_a_page::<false>, |state| state.page = 40) else {
        return;
    };
    let read = |rig: &Rig, name: &str| {
        let tree = rig.stepper.runtime().accessibility_json().to_string();
        let (_, after) = tree.split_once(&format!("\"{name}\"")).unwrap();
        after.chars().take(300).collect::<String>()
    };
    let (bar, ring) = (read(&rig, "Copy"), read(&rig, "Save"));
    assert!(bar.contains("40 of 100 files"), "{bar}");
    assert!(ring.contains("0.4"), "{ring}");
    rig.stepper.update(|state, _| state.page = 200);
    rig.frames(2);
    assert!(!read(&rig, "Save").contains("0.4"));
}

#[test]
fn only_what_is_seen_and_unknown_keeps_the_window_awake() {
    // Known work rests.
    let Some(mut one) = rig(on_a_page::<false>, |state| state.page = 40) else {
        return;
    };
    one.settle();
    assert_eq!(asked(&mut one, 10), 0);
    // It moves without its view.
    one.stepper.update(|state, _| state.page = 200);
    one.frames(5);
    let views = one.stepper.runtime().state.views.get();
    assert_eq!(asked(&mut one, 60), 60);
    assert_eq!(one.stepper.runtime().state.views.get(), views);
    one.stepper.update(|state, _| state.page = 70);
    assert!((10..120).contains(&one.settle()));
    // Hidden with its glass, or scrolled away, it asks for nothing, and it goes on after that.
    for view in [on_glass::<false>, far_down::<false>] as [fn(&State) -> El; 2] {
        let Some(mut rig) = rig(view, |state| (state.page, state.out) = (200, true)) else {
            return;
        };
        rig.frames(60);
        assert_eq!(asked(&mut rig, 20), 0, "out of sight");
        rig.stepper.update(|state, _| state.out = false);
        rig.frames(60);
        assert_eq!(asked(&mut rig, 20), 20, "in sight");
        rig.stepper.update(|state, _| state.out = true);
        rig.frames(60);
        assert_eq!(asked(&mut rig, 20), 0, "out of sight again");
    }
}

/// An app may begin again with a new stage. What it shows then goes on, though it never went out of
/// sight.
#[test]
fn it_goes_on_when_the_app_begins_again() {
    let Some(mut rig) = rig(on_a_page::<false>, |state| state.page = 40) else {
        return;
    };
    rig.stepper.update(|state, _| state.page = 200);
    rig.frames(5);
    for _ in 0..3 {
        assert_eq!(asked(&mut rig, 30), 30);
        rig.stepper.update(|state, _| state.glass = Stage::new());
        rig.frames(3);
    }
}

/// A line and its track can be told from the glass over any page, however clear it is.
#[test]
fn it_can_be_seen_on_glass() {
    for (round, strength) in [(0, 0.0), (0, 1.0), (1, 0.0), (1, 1.0)] {
        let Some(mut rig) = rig(on_glass::<false>, |state| {
            (state.page, state.round) = (50, round);
            state.env = Some(Env {
                strength,
                ..Env::default()
            });
        }) else {
            return;
        };
        let picture = rig.picture();
        let [x, y] = BAR;
        let glass = picture.colour(x + 60.0, y + 12.0);
        let line = contrast(picture.colour(x + 60.0, y + 2.0), glass);
        assert!(line >= 3.0, "{line} at {strength}, theme {round}");
    }
}
