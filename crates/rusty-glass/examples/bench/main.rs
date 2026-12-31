//! What the glass costs, scene by scene, without a window.
//!
//! `cargo run --release --example bench [scene]`
//!
//! Every number is what a frame with glass takes more than the same page without any. For each
//! frame of a scene the best of several rounds counts, so that other programs disturb little, and
//! then the mean over the frames.
//!
//! - *view*: writing the pieces and making their elements, each time something changed.
//! - *stage*: reading the layout, moving everything on, publishing it to the elements.
//! - *encode*: recording the blur and the draws on the processor.
//! - *card*: what the graphics device needs, by its own clock. Where that is a software renderer
//!   it is the processor time of its threads, which other programs disturb less. That shows how
//!   much work one scene is against another, and no more: on a real card the memory that is read
//!   and written counts for more than the arithmetic.
//! - *no card*: the same frame painted on the processor, as the first ones of a window are.
//! - *textures*: held at the end. The buffer for uniforms is a few kilobytes and is left out.

use std::cell::{Cell, RefCell};
use std::io::{self, Write as _};
use std::rc::Rc;
use std::time::Instant;

use rune::compose::{CacheTrim, Compositor, CpuFrame, Frame};
use rune::render::cpu_boot::CpuPainter;
use rune::tooling::{HeadlessStepper, HeadlessStepperConfig};
use rune::{App, AppSpec, Color, Cx, El, wgpu};
use rusty_glass::components::{Fab, IconButton, Menu, MenuItem, Segments, Toolbar};
use rusty_glass::material3::{Scheme, Seed};
use rusty_glass::{Env, Glass, GlassPass, Stage};

const SIZE: (f32, f32) = (800.0, 600.0);
/// Frames of one motion, there and back.
const MOTION: usize = 24;
const REST: usize = 6;
const ROUNDS: usize = 3;

struct State {
    glass: Stage,
    scheme: Scheme,
    scene: Option<&'static Scene>,
    out: bool,
    /// Milliseconds the last run of the view took for the glass.
    view: Cell<f64>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            glass: Stage::new(),
            scheme: seed().scheme(false),
            scene: None,
            out: true,
            view: Cell::new(0.0),
        }
    }
}

struct Scene {
    name: &'static str,
    strength: f32,
    glass: fn(&State) -> El,
}

const SCENES: [Scene; 8] = [
    Scene {
        name: "bar",
        strength: 0.5,
        glass: bar,
    },
    Scene {
        name: "bar, frosted",
        strength: 0.25,
        glass: bar,
    },
    Scene {
        name: "bar, solid",
        strength: 0.0,
        glass: bar,
    },
    Scene {
        name: "menu",
        strength: 0.5,
        glass: menu,
    },
    Scene {
        name: "16 pieces",
        strength: 0.5,
        glass: sixteen,
    },
    Scene {
        name: "4 groups",
        strength: 0.5,
        glass: groups,
    },
    Scene {
        name: "components",
        strength: 0.5,
        glass: components,
    },
    Scene {
        name: "40 groups",
        strength: 0.5,
        glass: crowd,
    },
];

fn seed() -> Seed {
    Seed::new(Color::srgb(0x0067_50a4))
}

fn quiet() -> Glass {
    Glass::regular(Color::WHITE, Color::BLACK)
}

/// A bar that changes its colour.
fn bar(state: &State) -> El {
    let mut group = state.glass.group("bar");
    let loud = Glass::regular(Color::BLACK, Color::WHITE);
    let glass = if state.out { quiet() } else { loud };
    let bar = group.piece("bar", glass).size(360.0, 64.0).pill().el();
    rune::row().absolute(220.0, 500.0).child(group.el(bar))
}

/// A menu that comes out of a button.
fn menu(state: &State) -> El {
    let mut group = state.glass.group("menu");
    let button = group.piece("button", quiet()).size(48.0, 48.0).pill().el();
    let list = group
        .piece("list", quiet())
        .size(220.0, 320.0)
        .radius(16.0)
        .behind("button")
        .opens()
        .shown(state.out)
        .el();
    let column = rune::col().gap(8.0).child(button).child(list);
    rune::row().absolute(80.0, 80.0).child(group.el(column))
}

/// As many as a group holds. All come out from behind the first.
fn sixteen(state: &State) -> El {
    let mut group = state.glass.group("sixteen");
    let mut rows = rune::col().gap(8.0);
    for y in 0..2 {
        let mut row = rune::row().gap(8.0);
        for x in 0..8 {
            let piece = group.piece(&format!("{x} {y}"), quiet()).size(64.0, 64.0);
            let piece = if x + y == 0 {
                piece.radius(20.0)
            } else {
                piece.pill().behind("0 0").shown(state.out)
            };
            row = row.child(piece.el());
        }
        rows = rows.child(row);
    }
    rune::row().absolute(110.0, 200.0).child(group.el(rows))
}

/// What a player has on screen at once, in groups of their own.
fn groups(state: &State) -> El {
    let places = [
        ("top", 40.0, 24.0, 240.0, 48.0),
        ("side", 24.0, 120.0, 72.0, 360.0),
        ("corner", 640.0, 24.0, 64.0, 64.0),
        ("bottom", 200.0, 500.0, 360.0, 72.0),
    ];
    let groups = places.map(|(key, x, y, w, h)| {
        let mut group = state.glass.group(key);
        let first = group.piece("first", quiet()).size(w, h).radius(24.0).el();
        let second = group
            .piece("second", quiet())
            .size(48.0, 48.0)
            .pill()
            .behind("first")
            .shown(state.out)
            .el();
        let row = rune::row().gap(8.0).child(first).child(second);
        rune::row().absolute(x, y).child(group.el(row))
    });
    all(groups)
}

/// The controls of a window, with a menu that opens.
fn components(state: &State) -> El {
    let scheme = &state.scheme;
    let mut group = state.glass.group("foot");
    let choices = Segments::new(scheme, "shown", "What to list", usize::from(state.out))
        .item("All")
        .item("Pinned")
        .item("Archive")
        .on_choose(&mut group, |_: &mut State, _, _| {});
    let new = Fab::new(scheme, "new", &PLUS, "New")
        .on_press(|_: &mut State| {})
        .el(&mut group);
    let foot = group.el(rune::row().gap(8.0).child(choices).child(new));

    let mut group = state.glass.group("tools");
    let mut tools = Toolbar::new(scheme, "tools", "Text");
    for name in ["Bold", "Italic", "Link", "Picture"] {
        let tool = IconButton::new(scheme, name, &PLUS, name).checked(name == "Bold");
        tools = tools.item(tool.on_press(|_: &mut State| {}));
    }
    let tools = {
        let tools = tools.el(&mut group);
        group.el(rune::row().child(tools))
    };

    let mut group = state.glass.group("more");
    let button = IconButton::new(scheme, "more", &PLUS, "More").on_press(|_: &mut State| {});
    let mut menu = Menu::new(scheme, "menu", button, state.out);
    for name in ["Share", "Copy", "Move", "Archive", "Delete"] {
        menu = menu.item(MenuItem::new(name).icon(&PLUS));
    }
    let menu = menu.on_choose(|_: &mut State, _, _| {}).el(&mut group);
    let more = group.el(rune::row().child(menu));
    all([
        rune::row().absolute(40.0, 500.0).child(foot),
        rune::row().absolute(40.0, 24.0).child(tools),
        rune::row().absolute(560.0, 100.0).child(more),
    ])
}

const PLUS: rune::Icon = rune::Icon {
    name: "plus",
    view: 24.0,
    body: r#"<path d="M11 5h2v6h6v2h-6v6h-2v-6H5v-2h6z"/>"#,
};

/// More than a window should have: three buttons in every cell of a grid.
fn crowd(state: &State) -> El {
    all((0..40_u8).map(|index| {
        let mut group = state.glass.group(&format!("group {index}"));
        let row = rune::row().gap(4.0).children(["a", "b", "c"].map(|key| {
            let piece = group.piece(key, quiet()).size(32.0, 32.0).pill();
            let piece = piece.on_press(|_: &mut State| {});
            if key == "a" {
                piece.el()
            } else {
                piece.behind("a").shown(state.out).el()
            }
        }));
        let (x, y) = (f32::from(index % 5), f32::from(index / 5));
        let place = rune::row().absolute(20.0 + x * 156.0, 20.0 + y * 72.0);
        place.child(group.el(row))
    }))
}

fn all(groups: impl IntoIterator<Item = El>) -> El {
    rune::el()
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .children(groups)
}

fn view(state: &State, _: &mut Cx<State>) -> El {
    let stripe = |i: u8| {
        let colour = match i % 4 {
            0 => 0x00ef_476f,
            1 => 0x00ff_d166,
            2 => 0x0006_d6a0,
            _ => 0x0011_8ab2,
        };
        rune::el().size(20.0, SIZE.1).fill(Color::srgb(colour))
    };
    let page = rune::el()
        .w_full()
        .h_full()
        .child(rune::row().children((0..40).map(stripe)));
    let Some(scene) = state.scene else {
        return page;
    };
    state.glass.set_env(Env {
        strength: scene.strength,
        ..Env::default()
    });
    let start = Instant::now();
    let glass = (scene.glass)(state);
    state.view.set(since(start));
    page.child(glass)
}

/// Milliseconds of one frame.
#[derive(Clone, Copy, Debug)]
struct Cost {
    stage: f64,
    encode: f64,
    card: f64,
}

/// The compositor of an app with a clock around each part.
#[derive(Default)]
struct Timed {
    pass: GlassPass,
    stage: f64,
    encode: f64,
}

fn since(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1e3
}

/// Milliseconds of processor time that all threads but this one have used: those of a software
/// renderer. `None` where the system does not tell.
fn others() -> Option<f64> {
    let own = std::fs::read_link("/proc/thread-self").ok()?;
    let mut sum = 0.0;
    for task in std::fs::read_dir("/proc/self/task").ok()? {
        let path = task.ok()?.path();
        if path.file_name() == own.file_name() {
            continue;
        }
        // A thread may end between the two calls.
        let Ok(line) = std::fs::read_to_string(path.join("schedstat")) else {
            continue;
        };
        sum += line.split(' ').next()?.parse::<f64>().ok()?;
    }
    Some(sum / 1e6)
}

struct Shared(Rc<RefCell<Timed>>);

impl Compositor<State> for Shared {
    fn render(&mut self, frame: &mut Frame<'_, State>) {
        let clear = frame.rt.clear_color();
        let (device, queue) = (frame.device, frame.queue);
        frame.prepare_ui();
        let stage = frame.rt.state.glass.clone();
        let mut timed = self.0.borrow_mut();
        let start = Instant::now();
        timed.pass.begin(&stage, frame);
        timed.stage = since(start);
        timed.encode = 0.0;
        frame
            .ui
            .draw_with_backdrop(frame.encoder, frame.target, clear, &mut |phase, site| {
                let start = Instant::now();
                timed.pass.hook(device, queue, phase, site);
                timed.encode += since(start);
            });
    }

    fn animating(&self) -> bool {
        self.0.borrow().pass.animating()
    }

    fn release_gpu(&mut self) {
        self.0.borrow_mut().pass.release_gpu();
    }

    fn trim_caches(&mut self, trim: CacheTrim) -> bool {
        self.0.borrow_mut().pass.trim_caches(trim)
    }
}

struct Bench {
    stepper: HeadlessStepper<State>,
    /// Whether the graphics device is the processor.
    software: bool,
    timed: Rc<RefCell<Timed>>,
}

impl Bench {
    fn new(scene: Option<&'static Scene>, scale: f32) -> Result<Self, String> {
        let timed = Rc::new(RefCell::new(Timed::default()));
        let app = App::new(AppSpec::<State> {
            ..AppSpec::new("bench", SIZE, State::default, view)
        })
        .compositor(Shared(Rc::clone(&timed)));
        let config = HeadlessStepperConfig::default()
            .scale(scale)
            .dark(false)
            .gpu_timestamps(true);
        let mut stepper = app.headless_stepper(config)?;
        stepper.update(|state, _| state.scene = scene);
        let kind = stepper.gpu().adapter.get_info().device_type;
        Ok(Self {
            stepper,
            software: kind == wgpu::DeviceType::Cpu,
            timed,
        })
    }

    fn frame(&mut self) -> Result<Cost, String> {
        let before = others();
        let timings = self.stepper.step_frame()?;
        let device = &self.stepper.gpu().device;
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
        let spent = others().zip(before).map(|(after, before)| after - before);
        let card = if self.software { spent } else { timings.gpu_ms };
        let timed = self.timed.borrow();
        Ok(Cost {
            stage: timed.stage,
            encode: timed.encode,
            card: card.unwrap_or(f64::NAN),
        })
    }

    /// The mean frame of the motion, or of the scene at rest.
    fn run(&mut self, moving: bool) -> Result<Cost, String> {
        for _ in 0..60 {
            self.frame()?;
        }
        let most = Cost {
            stage: f64::MAX,
            encode: f64::MAX,
            card: f64::MAX,
        };
        let mut best = vec![most; if moving { MOTION } else { REST }];
        for _ in 0..ROUNDS {
            for (index, best) in best.iter_mut().enumerate() {
                if moving && index % (MOTION / 2) == 0 {
                    self.stepper.update(|state, _| state.out = !state.out);
                }
                let cost = self.frame()?;
                best.stage = best.stage.min(cost.stage);
                best.encode = best.encode.min(cost.encode);
                best.card = best.card.min(cost.card);
            }
        }
        let count = f64::from(u32::try_from(best.len()).unwrap_or(1));
        let mean = |part: fn(&Cost) -> f64| best.iter().map(part).sum::<f64>() / count;
        Ok(Cost {
            stage: mean(|c| c.stage),
            encode: mean(|c| c.encode),
            card: mean(|c| c.card),
        })
    }

    /// Milliseconds to write the glass of the scene.
    fn view(&mut self) -> Result<f64, String> {
        let mut best = f64::MAX;
        for _ in 0..30 {
            self.stepper.update(|_, _| {});
            self.frame()?;
            best = best.min(self.stepper.state().view.get());
        }
        Ok(best)
    }

    /// Milliseconds of the glass in a frame that is painted without the card.
    fn without_card(&mut self) -> Result<f64, String> {
        let (width, height) = self.stepper.pixel_size();
        let stride = width as usize * 4;
        let mut pixels = vec![0_u8; stride * height as usize];
        let mut painter = CpuPainter::new(1);
        let mut best = f64::MAX;
        for _ in 0..ROUNDS {
            let runtime = self.stepper.runtime_mut();
            let stage = runtime.state.glass.clone();
            let mut frame = CpuFrame::new(
                &mut painter,
                &mut pixels,
                (width, height),
                stride,
                false,
                false,
                0.0,
                0.0,
                runtime,
            );
            let mut timed = self.timed.borrow_mut();
            timed.pass.begin_cpu(&stage, &frame);
            let mut spent = 0.0;
            frame
                .draw_ui_with(&mut |site| {
                    let start = Instant::now();
                    timed.pass.hook_cpu(site);
                    spent += since(start);
                })
                .map_err(|reason| format!("{reason:?}"))?;
            best = best.min(spent);
        }
        Ok(best)
    }

    /// Milliseconds to encode the first frame of the glass on this device, pipelines included.
    fn first(&mut self) -> Result<f64, String> {
        self.timed.borrow_mut().pass.release_gpu();
        Ok(self.frame()?.encode)
    }
}

fn main() -> io::Result<()> {
    let wanted = std::env::args().nth(1);
    let mut out = io::stdout().lock();
    writeln!(
        out,
        "{:<14}{:>6}{:>8}{:>10}{:>10}{:>10}{:>10}{:>10}{:>12}",
        "scene", "scale", "", "view ms", "stage", "encode", "card", "no card", "textures"
    )?;
    let mut first = None;
    for scale in [1.0, 2.0] {
        let mut page = Bench::new(None, scale).map_err(io::Error::other)?;
        let bare = page.run(false).map_err(io::Error::other)?;
        for scene in &SCENES {
            if wanted.as_ref().is_some_and(|name| name != scene.name) {
                continue;
            }
            let mut bench = Bench::new(Some(scene), scale).map_err(io::Error::other)?;
            for (label, moving) in [("rest", false), ("moving", true)] {
                let cost = bench.run(moving).map_err(io::Error::other)?;
                let bytes = bench.timed.borrow().pass.texture_bytes();
                let own = bench.without_card().map_err(io::Error::other)?;
                let view = bench.view().map_err(io::Error::other)?;
                writeln!(
                    out,
                    "{:<14}{scale:>6}{label:>8}{view:>10.3}{:>10.3}{:>10.3}{:>10.2}{own:>10.2}{:>9} KB",
                    scene.name,
                    cost.stage,
                    cost.encode,
                    cost.card - bare.card,
                    bytes / 1024,
                )?;
            }
            first = Some(bench.first().map_err(io::Error::other)?);
        }
    }
    let mut best = f64::MAX;
    for _ in 0..30 {
        let start = Instant::now();
        std::hint::black_box(std::hint::black_box(seed()).scheme(false));
        best = best.min(since(start));
    }
    writeln!(out, "a scheme from its seed: {best:.3} ms")?;
    if let Some(first) = first {
        writeln!(out, "first frame on a device: {first:.1} ms to encode")?;
    }
    Ok(())
}
