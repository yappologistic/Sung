//! How things move from frame to frame, at the pace of real displays. Every test measures pixels to
//! a fraction of one.
#![expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "pixels and frames, all of them small and positive"
)]

use rune::{Color, El, TextStyle};
use rusty_glass::components::{Button, Fab, FabMenu, IconButton, symbol};
use rusty_glass::{Glass, Group};

use crate::components::scheme;
use crate::rig::{Picture, Rig, State, grey, near};

const PACES: [f64; 2] = [1.0 / 60.0, 1.0 / 165.0];

/// Dark glass on a white page: whatever is dark is glass.
fn dark() -> Glass {
    Glass::regular(grey(0.0), Color::WHITE)
}

/// One button that is a pill in one state and has tighter corners in the other.
fn turning(state: &State) -> El {
    let mut group = state.glass.group("one");
    let radius = if state.out { 48.0 } else { 20.0 };
    let piece = group.piece("play", dark()).size(128.0, 96.0).radius(radius);
    let glass = piece.label("play").el();
    rune::el()
        .w_full()
        .h_full()
        .fill(Color::WHITE)
        .child(rune::el().absolute(24.0, 24.0).child(group.el(glass)))
}

/// The radius of the top left corner in points, from how much of the page it leaves open.
fn corner(picture: &Picture) -> f32 {
    let side = 48.0 * picture.scale;
    let from = 24.0 * picture.scale;
    let inside = picture.level(24.0 + 64.0, 24.0 + 48.0);
    let mut open = 0.0;
    for y in 0..side as usize {
        for x in 0..side as usize {
            let [r, g, b] = picture.pixel(from as usize + x, from as usize + y);
            let level = (f32::from(r) + f32::from(g) + f32::from(b)) / 3.0;
            // Half way between glass and page counts as half a pixel. The rim is not page.
            open += ((level - inside - 60.0) / (195.0 - inside)).clamp(0.0, 1.0);
        }
    }
    (open / (1.0 - std::f32::consts::FRAC_PI_4)).sqrt() / picture.scale
}

/// A press that changes the shape is answered in the next frame, by as much as a frame of this
/// display is long, and the corner rings once at most.
#[test]
fn a_corner_answers_in_the_second_frame_and_rings_once() {
    for pace in PACES {
        let Some(mut rig) = Rig::new((176.0, 144.0), 2.0, |s| s.view = turning) else {
            return;
        };
        // Once there and back, so that the pace of the display is known, and then a rest.
        for out in [true, false] {
            rig.stepper.update(|state, _| state.out = out);
            rig.stepper.step_by(pace).unwrap();
            assert!(rig.moving());
            for _ in 0..(1.0 / pace) as usize {
                if rig.moving() {
                    rig.stepper.step_by(pace).unwrap();
                }
            }
            assert!(!rig.moving());
        }
        for out in [true, false] {
            let start = corner(&rig.picture());
            rig.stepper.update(|state, _| state.out = out);
            // After a rest Rune says no more than this about the time that has passed.
            let mut seen = vec![start];
            let mut wait = pace.min(1.0 / 120.0);
            while rig.moving() || seen.len() < 4 {
                rig.stepper.step_by(wait).unwrap();
                wait = pace;
                seen.push(corner(&rig.picture()));
            }
            let end = seen[seen.len() - 1];
            let way = end - start;
            assert!(way.abs() > 20.0, "from {start} to {end}");
            let done: Vec<f32> = seen.iter().map(|r| (r - start) / way).collect();
            assert!(done[1].abs() < 1e-3, "the glass runs ahead: {done:.3?}");
            // From rest a spring covers half its stiffness times the time squared, a little less
            // with its damping. The stiffness is that of Material's fast spatial spring.
            let first = (400.0 * pace * pace) as f32;
            assert!(
                (0.6 * first..1.1 * first).contains(&done[2]),
                "one frame at {pace} is {first}: {done:.3?}"
            );
            // How often it turns round where that can be seen.
            let turns = done
                .array_windows::<3>()
                .filter(|[a, b, c]| (b - a) * (c - b) < 0.0 && (b - 1.0).abs() > 0.02)
                .count();
            assert!(turns <= 1, "it rings {turns} times: {done:.3?}");
        }
    }
}

const RED: Color = Color {
    r: 1.0,
    g: 0.0,
    b: 0.0,
    a: 1.0,
};

/// Two dark pieces with a word and an icon in red, beside or below the one they come out of.
fn marked(state: &State, down: bool) -> El {
    let mut group = state.glass.group("marked");
    let mut line = if down { rune::col() } else { rune::row() };
    line = line.gap(8.0);
    for key in ["play", "side"] {
        let mut piece = group.piece(key, dark()).size(96.0, 96.0).radius(28.0);
        if key == "side" {
            piece = piece.behind("play").shown(state.out);
            piece = if state.page == 0 {
                piece.child(
                    rune::text("Hi")
                        .font(TextStyle::new(32.0, 700.0))
                        .color(RED),
                )
            } else {
                piece.child(rune::icon(&BARS, 32.0).color(RED))
            };
        }
        line = line.child(piece.el());
    }
    rune::el()
        .w_full()
        .h_full()
        .fill(Color::WHITE)
        .child(rune::row().absolute(24.0, 24.0).child(group.el(line)))
}

static BARS: rune::Icon = rune::Icon {
    name: "bars",
    view: 24.0,
    body: r#"<path d="M4 4h5v16H4zM15 4h5v16h-5z"/>"#,
};

/// Where the dark stretch on a line across the picture ends, in points and to a fraction of a
/// pixel: the first way from dark to light, seen from the far end.
fn far_edge(picture: &Picture, down: bool, across: f32) -> f32 {
    let line = (across * picture.scale) as usize;
    let length = if down { picture.height } else { picture.width };
    let level = |at: usize| {
        let [x, y] = if down { [line, at] } else { [at, line] };
        picture.pixel(x, y).map(f32::from).iter().sum::<f32>() / 3.0
    };
    let end = (0..length).rev().find(|at| level(*at) < 128.0).unwrap();
    let (dark, light) = (level(end - 4), level(end + 4));
    let open: f32 = (end - 3..end + 4)
        .map(|at| ((level(at) - dark) / (light - dark)).clamp(0.0, 1.0))
        .sum();
    ((end + 4) as f32 - open) / picture.scale
}

/// The middle of everything red, in points. `None` once it has faded to less than about a quarter,
/// of which nobody can tell the middle to a fraction of a pixel.
fn red(picture: &Picture, down: bool) -> Option<f32> {
    let (mut sum, mut weight) = (0.0_f64, 0.0_f64);
    for y in 0..picture.height {
        for x in 0..picture.width {
            let [r, g, b] = picture.pixel(x, y).map(f64::from);
            let much = (r - g.max(b) - 12.0).max(0.0);
            sum += much * (if down { y } else { x } as f64 + 0.5);
            weight += much;
        }
    }
    let enough = 2e4 * f64::from(picture.scale).powi(2);
    (weight > enough).then(|| (sum / weight) as f32 / picture.scale)
}

/// Text and icons stay where they are on glass that travels, in both directions and at scales that
/// are no whole number. On whole pixels they would hop by up to half a one.
#[test]
fn text_and_icons_glide_with_their_glass() {
    for (scale, down, page) in [
        (1.0, false, 0),
        (1.0, true, 1),
        (1.6, false, 1),
        (1.6, true, 0),
    ] {
        let size = if down { (144.0, 256.0) } else { (256.0, 144.0) };
        let view = if down {
            |state: &State| marked(state, true)
        } else {
            |state: &State| marked(state, false)
        };
        let Some(mut rig) = Rig::new(size, scale, |s| {
            s.view = view;
            s.out = true;
            s.page = page;
        }) else {
            return;
        };
        rig.settle();
        rig.stepper.update(|state, _| state.out = false);
        let mut apart: Vec<f32> = vec![];
        let mut way = (f32::MAX, f32::MIN);
        for _ in 0..90 {
            rig.stepper.step_by(PACES[1]).unwrap();
            let picture = rig.picture();
            let Some(mark) = red(&picture, down) else {
                break;
            };
            let glass = far_edge(&picture, down, 24.0 + 32.0);
            apart.push(glass - mark);
            way = (way.0.min(mark), way.1.max(mark));
        }
        assert!(way.1 - way.0 > 10.0, "it hardly moved: {way:?}");
        // Not in the first frame: text at rest stands on whole pixels, where it is sharpest.
        let [least, most] =
            [f32::min, f32::max].map(|f| apart[1..].iter().copied().reduce(f).unwrap());
        // The letters are of a font of the system, and where they are on the pixels makes some of
        // them heavier. Their middle is seen less exactly there, but a hop is a whole pixel.
        let most_apart = if cfg!(target_os = "linux") { 0.3 } else { 0.6 };
        assert!(
            most - least < most_apart / scale,
            "at {scale}, down {down}: {apart:.3?}"
        );
    }
}

/// The marker of a selection arrives like everything else, and not from pixel to pixel: its speed
/// falls evenly, and the picture in it stands still.
#[test]
fn a_marker_glides_into_its_place() {
    let Some(mut rig) = Rig::new((320.0, 160.0), 1.6, |s| s.view = crate::screens::pages) else {
        return;
    };
    rig.settle();
    rig.stepper.update(|state, _| state.page = 1);
    let mut edges = vec![];
    for _ in 0..70 {
        rig.stepper.step_by(PACES[1]).unwrap();
        edges.push(far_edge(&rig.picture(), false, 32.0 + 12.0));
    }
    let way = edges[edges.len() - 1] - edges[0];
    assert!((way - 80.0).abs() < 1.0, "it went {way}: {edges:.3?}");
    // The slow end, where a step of a pixel would be seen for what it is: 0.6 points here.
    for near in edges[20..].windows(3) {
        let change = (near[2] - near[1]) - (near[1] - near[0]);
        assert!(change.abs() < 0.35, "a step of {change}: {edges:.3?}");
    }
}

static PLAY: rune::Icon = rune::Icon {
    name: "play",
    view: 24.0,
    body: r#"<path d="M5 3l16 9-16 9z"/>"#,
};

/// The buttons whose symbol a view can change, each with another one while `out`.
const CHANGING: [fn(&State, &mut Group) -> El; 5] = [
    |state, group| {
        let piece = group.piece("one", dark()).size(56.0, 56.0).label("one");
        let sign = symbol(sign(state), 24.0, &piece.ink());
        piece.child(sign).el()
    },
    |state, group| {
        let scheme = scheme(state);
        let button = IconButton::new(&scheme, "one", &PLAY, "one");
        button
            .icon_checked(&BARS)
            .checked(state.out)
            .on_press(turn)
            .el(group)
    },
    |state, group| {
        let scheme = scheme(state);
        let button = Button::new(&scheme, "one", "one");
        button.icon(sign(state)).on_press(turn).el(group)
    },
    |state, group| {
        let scheme = scheme(state);
        let button = Fab::new(&scheme, "one", sign(state), "one");
        button.on_press(turn).el(group)
    },
    |state, group| {
        let scheme = scheme(state);
        let menu = FabMenu::new(&scheme, "one", &PLAY, "one", state.out);
        menu.item(&BARS, "Item").on_toggle(turn).el(group)
    },
];

fn sign(state: &State) -> &'static rune::Icon {
    if state.out { &BARS } else { &PLAY }
}

fn turn(state: &mut State) {
    state.out = !state.out;
}

/// How much of every pixel around `middle` is covered by the symbol there, whatever its ink is and
/// the glass that it stands on.
fn covered(picture: &Picture, middle: (f32, f32)) -> Vec<f32> {
    let [x, y] = [middle.0, middle.1].map(|v| v as usize - 12);
    let level = |x, y| picture.pixel(x, y).map(f32::from).iter().sum::<f32>();
    let glass = level(x, y);
    let apart = (0..24 * 24).map(|at| (level(x + at % 24, y + at / 24) - glass).abs());
    let apart: Vec<f32> = apart.collect();
    let most = apart.iter().copied().fold(1.0, f32::max);
    apart.iter().map(|apart| apart / most).collect()
}

fn differ(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a - b).abs()).sum()
}

/// A symbol that becomes another one goes over into it. In one frame it would be a jump cut on a
/// button whose glass is still on its way.
#[test]
fn a_symbol_goes_over_into_another_one() {
    for which in 0..CHANGING.len() {
        let Some(mut rig) = Rig::new((240.0, 280.0), 1.0, |s| {
            s.page = which;
            s.view = |state| {
                let mut group = state.glass.group("one");
                let button = CHANGING[state.page](state, &mut group);
                let button = rune::el().absolute(80.0, 120.0).child(group.el(button));
                rune::el()
                    .w_full()
                    .h_full()
                    .fill(Color::WHITE)
                    .child(button)
            };
        }) else {
            return;
        };
        rig.settle();
        let (x, y) = rig.place("one");
        // Of the button with words, whose symbol stands at its start.
        let middle = if which == 2 { (106.0, y) } else { (x, y) };
        let first = covered(&rig.picture(), middle);
        rig.stepper.update(|state, tx| {
            turn(state);
            // As a press would.
            tx.animated();
        });
        let mut last = first.clone();
        let mut most = 0.0_f32;
        for _ in 0..60 {
            rig.stepper.step_by(PACES[0]).unwrap();
            let now = covered(&rig.picture(), middle);
            most = most.max(differ(&last, &now));
            last = now;
        }
        let all = differ(&first, &last);
        assert!(all > 60.0, "{which} changes by {all}");
        assert!(most < 0.6 * all, "{which}: {most} of {all} in one frame");
    }
}

/// Light glass with a dark piece that comes out of its end, on green.
fn joined(state: &State) -> El {
    let mut group = state.glass.group("joined");
    let light = Glass::regular(grey(0.95), Color::BLACK);
    let play = group.piece("play", light).size(128.0, 96.0).radius(48.0);
    let play = play.label("play").el();
    let side = group.piece("side", dark()).behind("play").shown(state.out);
    let side = side.size(64.0, 96.0).radius(32.0).label("side").el();
    let row = rune::row().gap(8.0).child(play).child(side);
    rune::el()
        .w_full()
        .h_full()
        .fill(Color::srgb(0x0000_c000))
        .child(rune::row().absolute(24.0, 24.0).child(group.el(row)))
}

/// Two pieces are one drop until they part, and in one drop a colour runs into the other one. An
/// edge between the two would be the outline of a piece inside the glass.
#[test]
fn colours_run_into_each_other_until_two_pieces_part() {
    let Some(mut rig) = Rig::new((248.0, 144.0), 1.0, |s| s.view = joined) else {
        return;
    };
    for out in [true, false] {
        rig.settle();
        rig.stepper.update(|state, _| state.out = out);
        let mut soft = 0;
        let mut hard = 0;
        for _ in 0..60 {
            rig.stepper.step_by(PACES[0]).unwrap();
            let picture = rig.picture();
            // From inside the light one to inside the dark one, where the two are one drop.
            let line: Vec<[u8; 3]> = (88..190).map(|x| picture.pixel(x, 72)).collect();
            if line.iter().any(|pixel| near(*pixel, [0, 192, 0], 6)) {
                continue;
            }
            let steps = line.array_windows().map(|[a, b]| {
                let each = a.iter().zip(b).map(|(a, b)| f32::from(a.abs_diff(*b)));
                each.sum::<f32>() / 3.0
            });
            if steps.fold(0.0, f32::max) < 16.0 {
                soft += 1;
            } else {
                hard += 1;
            }
        }
        // The two outlines meet in what is left of the neck, for less than a tenth of a second.
        assert!(soft > 5 && hard < 6, "{out}: {soft} soft and {hard} hard");
    }
}
