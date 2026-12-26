//! Every motion of the crate, frame by frame at 60 frames a second, one sheet per motion.
//!
//! `cargo run -p rusty-glass --example strips -- <directory> [motion] [ground]`
//!
//! It opens no window. Pointer events go through Rune as in an application and the springs run
//! as they do on screen. Sheets are portable pixmaps, which most viewers open.

#[path = "../gallery/covers.rs"]
mod covers;
#[path = "../gallery/icons.rs"]
#[expect(dead_code, reason = "drawn for the gallery, and not all are in a film")]
mod icons;
#[path = "../gallery/leaves.rs"]
mod leaves;
#[path = "../gallery/menu.rs"]
mod menu;

use std::fs;
use std::io::{self, Write};
use std::path::Path;

use icons::icon;
use rune::tooling::HeadlessStepperConfig;
use rune::{App, AppSpec, Color, Cx, El, Pixels, SurfaceFit, TextStyle};
use rusty_glass::{Env, Glass, GlassCompositor, Selection, Stage};

/// Points around the glass on every side.
const MARGIN: f32 = 32.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Motion {
    Transport,
    Menu,
    Pages,
    Materials,
}

#[derive(Clone, Copy)]
enum Event {
    Down(&'static str),
    Up(&'static str),
    /// How much glass, seen at rest.
    Strength(f32),
}

struct Film {
    name: &'static str,
    motion: Motion,
    /// Whether the pieces are out at the start.
    out: bool,
    size: (f32, f32),
    frames: u32,
    columns: usize,
    events: &'static [(u32, Event)],
}

use Event::{Down, Strength, Up};

const TRANSPORT: (f32, f32) = (272.0 + MARGIN * 2.0, 96.0 + MARGIN * 2.0);
const MENU: (f32, f32) = (196.0 + MARGIN * 2.0, 276.0 + MARGIN * 2.0);
const PAGES: (f32, f32) = (352.0 + MARGIN * 2.0, 52.0 + MARGIN * 2.0);

const MATERIALS: (f32, f32) = (296.0 + MARGIN * 2.0, 164.0 + MARGIN * 2.0);

const FILMS: [Film; 10] = [
    Film {
        name: "split",
        motion: Motion::Transport,
        out: false,
        size: TRANSPORT,
        frames: 64,
        columns: 8,
        events: &[(1, Down("play")), (6, Up("play"))],
    },
    Film {
        name: "tuck",
        motion: Motion::Transport,
        out: true,
        size: TRANSPORT,
        frames: 56,
        columns: 8,
        events: &[(1, Down("play")), (6, Up("play"))],
    },
    Film {
        name: "press",
        motion: Motion::Transport,
        out: true,
        size: TRANSPORT,
        frames: 96,
        columns: 8,
        events: &[(1, Down("next")), (44, Up("next"))],
    },
    Film {
        name: "tap",
        motion: Motion::Transport,
        out: true,
        size: TRANSPORT,
        frames: 64,
        columns: 8,
        events: &[(1, Down("back")), (3, Up("back"))],
    },
    Film {
        name: "split-reversed",
        motion: Motion::Transport,
        out: false,
        size: TRANSPORT,
        frames: 64,
        columns: 8,
        events: &[
            (1, Down("play")),
            (4, Up("play")),
            (20, Down("play")),
            (23, Up("play")),
        ],
    },
    Film {
        name: "pages",
        motion: Motion::Pages,
        out: true,
        size: PAGES,
        frames: 60,
        columns: 6,
        events: &[
            (1, Down("pages/2")),
            (2, Up("pages/2")),
            (30, Down("pages/0")),
            (31, Up("pages/0")),
        ],
    },
    Film {
        name: "menu-open",
        motion: Motion::Menu,
        out: false,
        size: MENU,
        frames: 60,
        columns: 10,
        events: &[(1, Down("menu-button")), (4, Up("menu-button"))],
    },
    Film {
        name: "menu-close",
        motion: Motion::Menu,
        out: true,
        size: MENU,
        frames: 60,
        columns: 10,
        events: &[(1, Down("menu-button")), (4, Up("menu-button"))],
    },
    Film {
        name: "menu-reversed",
        motion: Motion::Menu,
        out: false,
        size: MENU,
        frames: 60,
        columns: 10,
        events: &[
            (1, Down("menu-button")),
            (4, Up("menu-button")),
            (20, Down("menu-button")),
            (23, Up("menu-button")),
        ],
    },
    Film {
        name: "strength",
        motion: Motion::Materials,
        out: true,
        size: MATERIALS,
        frames: 5,
        columns: 5,
        events: &[
            (0, Strength(0.0)),
            (1, Strength(0.25)),
            (2, Strength(0.5)),
            (3, Strength(0.75)),
            (4, Strength(1.0)),
        ],
    },
];

#[derive(Clone, Copy)]
enum Ground {
    Cover(usize),
    Leaves,
    Plain(f32),
}

const GROUNDS: [(&str, Ground, bool); 8] = [
    ("light-leaves", Ground::Leaves, false),
    ("dark-leaves", Ground::Leaves, true),
    ("light-cover", Ground::Cover(4), false),
    ("dark-cover", Ground::Cover(5), true),
    ("light-white", Ground::Plain(1.0), false),
    ("light-black", Ground::Plain(0.0), false),
    ("dark-white", Ground::Plain(1.0), true),
    ("dark-black", Ground::Plain(0.0), true),
];

struct State {
    glass: Stage,
    covers: Vec<Pixels>,
    leaves: Pixels,
    ground: Ground,
    dark: bool,
    motion: Motion,
    out: bool,
    page: usize,
    strength: f32,
}

impl Default for State {
    fn default() -> Self {
        Self {
            glass: Stage::new(),
            covers: covers::all(),
            leaves: leaves::picture(),
            ground: Ground::Plain(1.0),
            dark: false,
            motion: Motion::Transport,
            out: false,
            page: 0,
            strength: 0.5,
        }
    }
}

fn grey(encoded: f32) -> Color {
    let v = ((encoded + 0.055) / 1.055).powf(2.4);
    Color {
        r: v,
        g: v,
        b: v,
        a: 1.0,
    }
}

fn transport(state: &State, quiet: Glass, loud: Glass) -> El {
    let mut group = state.glass.group("transport");
    let mut row = rune::row().gap(8.0);
    for (key, label, sign, size, radius) in [
        ("back", "Previous", &icons::BACK, 64.0, 32.0),
        ("play", "Play", &icons::PAUSE, 128.0, 28.0),
        ("next", "Next", &icons::NEXT, 64.0, 32.0),
    ] {
        let middle = key == "play";
        // The middle one changes colour with the state, as a toggle does.
        let glass = if middle && state.out { loud } else { quiet };
        let sign = if middle && !state.out {
            &icons::PLAY
        } else {
            sign
        };
        let mut piece = group
            .piece(key, glass)
            .label(label)
            .size(size, 96.0)
            .radius(radius);
        if !middle {
            piece = piece.behind("play").shown(state.out);
        }
        let piece = piece.on_press(move |state: &mut State| {
            if middle {
                state.out = !state.out;
            }
        });
        row = row.child(piece.inked(icon(sign, 30.0)).el());
    }
    group.el(row)
}

fn pages(state: &State, quiet: Glass, strong: (Color, Color)) -> El {
    let mut group = state.glass.group("pages");
    let bar = group.piece("bar", quiet);
    let mut pages = Selection::new(&state.glass, "pages", Some(state.page), &bar.ink())
        .thickness(40.0)
        .marker(strong.0, strong.1);
    for (name, sign) in [
        ("Songs", &icons::LIST),
        ("Albums", &icons::DISC),
        ("Artists", &icons::STAR),
        ("Mixes", &icons::HEART),
    ] {
        pages = pages.cell(84.0, name, move |ink| {
            rune::row()
                .gap(6.0)
                .items_center()
                .child(icon(sign, 18.0).live_text_color(ink))
                .child(
                    rune::text(name)
                        .font(TextStyle::new(12.0, 550.0))
                        .live_text_color(ink),
                )
        });
    }
    let pages = pages.on_choose(|state: &mut State, page, _| state.page = page);
    let bar = bar.size(352.0, 52.0).pill().child(pages).el();
    group.el(rune::row().child(bar))
}

/// Every kind of glass: for text, for symbols, the loud one of each, and clear.
fn materials(state: &State, tone: [Color; 4]) -> El {
    let [tone, ink, strong, on_strong] = tone;
    let mut group = state.glass.group("materials");
    let words = |name: &'static str| rune::text(name).font(TextStyle::new(14.0, 550.0));
    let text = group
        .piece("text", Glass::regular(tone, ink))
        .size(168.0, 56.0)
        .pill()
        .inked(words("Recently played"))
        .el();
    let loud = group
        .piece("loud", Glass::regular(strong, on_strong).prominent())
        .size(120.0, 56.0)
        .pill()
        .inked(words("Play all"))
        .el();
    let mut row = rune::row().gap(8.0);
    for (key, glass, size, sign) in [
        ("icon", Glass::icon(tone, ink), 64.0, &icons::BACK),
        (
            "main",
            Glass::icon(strong, on_strong).prominent(),
            128.0,
            &icons::PAUSE,
        ),
        ("clear", Glass::clear(), 88.0, &icons::HEART),
    ] {
        let piece = group.piece(key, glass).size(size, 96.0).radius(32.0);
        row = row.child(piece.inked(icon(sign, 30.0)).el());
    }
    let above = rune::row().gap(8.0).child(text).child(loud);
    group.el(rune::col().gap(12.0).child(above).child(row))
}

fn view(state: &State, cx: &mut Cx<State>) -> El {
    let (tone, ink, strong, on_strong) = if state.dark {
        (0.15, 0.94, 0.93, 0.07)
    } else {
        (0.97, 0.09, 0.09, 1.0)
    };
    let [tone, ink, strong, on_strong] = [tone, ink, strong, on_strong].map(grey);
    state.glass.set_env(Env {
        strength: state.strength,
        ..Env::of(cx, ink)
    });
    let quiet = Glass::regular(tone, ink);
    let ground = rune::el().absolute(0.0, 0.0).w_full().h_full();
    let ground = match state.ground {
        Ground::Plain(v) => ground.fill(grey(v)),
        Ground::Leaves => ground.pixels_fit(&state.leaves, SurfaceFit::Fill),
        Ground::Cover(index) => match state.covers.get(index) {
            Some(picture) => ground.pixels_fit(picture, SurfaceFit::Fill),
            None => ground,
        },
    };
    let glass = match state.motion {
        Motion::Transport => transport(
            state,
            Glass::icon(tone, ink),
            Glass::icon(strong, on_strong).prominent(),
        ),
        Motion::Materials => materials(state, [tone, ink, strong, on_strong]),
        Motion::Pages => pages(state, quiet, (strong, on_strong)),
        Motion::Menu => menu::menu(
            &state.glass,
            quiet,
            state.out,
            &[
                menu::Item {
                    icon: &icons::LIST,
                    name: "Add to queue",
                },
                menu::Item {
                    icon: &icons::PLUS,
                    name: "Add to playlist",
                },
                menu::Item {
                    icon: &icons::DISC,
                    name: "Go to album",
                },
                menu::Item {
                    icon: &icons::STAR,
                    name: "Rate",
                },
            ],
            |state: &mut State| state.out = !state.out,
            |_, _| {},
        ),
    };
    rune::el()
        .w_full()
        .h_full()
        .child(ground)
        .child(rune::row().absolute(MARGIN, MARGIN).child(glass))
}

/// Runs one film and lays its frames out in a sheet.
fn shoot(
    film: &Film,
    ground: Ground,
    dark: bool,
    scale: f32,
) -> Result<(usize, usize, Vec<u8>), String> {
    let app = App::new(AppSpec::<State> {
        ..AppSpec::new("strips", film.size, State::default, view)
    })
    .compositor(GlassCompositor::new(|state: &State| &state.glass));
    let config = HeadlessStepperConfig::default()
        .scale(scale)
        .dark(dark)
        .gpu_timestamps(false);
    let mut stepper = app.headless_stepper(config)?;
    let (motion, out) = (film.motion, film.out);
    stepper.update(|state, _| {
        state.ground = ground;
        state.dark = dark;
        state.motion = motion;
        state.out = out;
    });
    for _ in 0..3 {
        stepper.step_frame()?;
    }
    let mut sheet = Vec::new();
    let (mut width, mut height) = (0, 0);
    let rows = (film.frames as usize).div_ceil(film.columns);
    for frame in 0..film.frames {
        for (at, event) in film.events {
            if *at != frame {
                continue;
            }
            let (Down(key) | Up(key)) = event else {
                if let Strength(strength) = *event {
                    stepper.update(|state, _| state.strength = strength);
                    stepper.step_frame()?;
                    stepper.runtime_mut().state.glass.settle();
                    stepper.step_frame()?;
                }
                continue;
            };
            let runtime = stepper.runtime_mut();
            let (x, y) = runtime
                .find(key)
                .ok_or_else(|| format!("no element {key}"))?;
            match event {
                Down(_) => {
                    runtime.pointer_move(x, y);
                    runtime.pointer_down(x, y);
                }
                Up(_) | Strength(_) => runtime.pointer_up(x, y),
            }
        }
        stepper.step_frame()?;
        let picture = stepper.read_rgba_buffer()?;
        (width, height) = (picture.width as usize, picture.height as usize);
        sheet.resize(width * film.columns * height * rows * 3, 0_u8);
        let place = frame as usize;
        let (left, top) = (place % film.columns * width, place / film.columns * height);
        for (y, line) in picture.bytes.chunks_exact(width * 4).enumerate() {
            let from = ((top + y) * width * film.columns + left) * 3;
            let target = sheet.iter_mut().skip(from).take(width * 3);
            let source = line
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| p.iter().take(3));
            for (to, from) in target.zip(source) {
                *to = *from;
            }
        }
    }
    Ok((width * film.columns, height * rows, sheet))
}

fn main() -> io::Result<()> {
    let mut arguments = std::env::args().skip(1);
    let Some(folder) = arguments.next() else {
        return Err(io::Error::other("name a directory for the sheets"));
    };
    let (motion, ground) = (arguments.next(), arguments.next());
    let scale = arguments.next().and_then(|v| v.parse().ok()).unwrap_or(1.0);
    fs::create_dir_all(&folder)?;
    for film in &FILMS {
        if motion
            .as_ref()
            .is_some_and(|m| m != film.name && m != "all")
        {
            continue;
        }
        for (name, surface, dark) in GROUNDS {
            if ground.as_ref().is_some_and(|g| g != name) {
                continue;
            }
            let (width, height, sheet) =
                shoot(film, surface, dark, scale).map_err(io::Error::other)?;
            let path = Path::new(&folder).join(format!("{}-{name}.ppm", film.name));
            let mut file = io::BufWriter::new(fs::File::create(path)?);
            write!(file, "P6\n{width} {height}\n255\n")?;
            file.write_all(&sheet)?;
        }
    }
    Ok(())
}
