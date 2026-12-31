//! Draws every screen and state into pictures, without a window.
//!
//! `cargo run -p sung-app --example scenes -- <directory> [scenes or all] [width or all] [scale] [cover]`
//!
//! Several scenes stand side by side with commas between them. With `cover` at the end the colour of
//! buttons comes from the cover, whatever the scene says.
//!
//! The width is one of those below, or any size of a window, as in `2560x1440`.
//!
//! The pictures are portable pixmaps named `<scene>-<width>-<light or dark>.ppm`.

#[path = "../tests/it/fake.rs"]
#[expect(dead_code, reason = "the tests read what was asked, pictures do not")]
mod fake;
#[path = "../tests/it/scenes.rs"]
mod scenes;

use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::sync::Arc;
use std::thread::park_timeout;
use std::time::Duration;

use rune::tooling::{HeadlessStepper, HeadlessStepperConfig, RgbaFrame};
use scenes::{SCENES, Scene, act, open};
use sung_app::App;
use sung_model::Colour;
use sung_testkit::State;

/// The window sizes, one in each class of width but the fourth, which differs from the third
/// only in its spacing.
const SIZES: [(f32, f32); 6] = [
    (360.0, 640.0),
    (420.0, 760.0),
    (720.0, 800.0),
    (840.0, 480.0),
    (1200.0, 800.0),
    (1800.0, 1000.0),
];

const FRAME: f64 = 1.0 / 20.0;

fn main() -> io::Result<()> {
    let mut arguments = std::env::args().skip(1);
    let Some(folder) = arguments.next() else {
        return Err(io::Error::other("name a directory for the pictures"));
    };
    let all = |choice: Option<String>| choice.filter(|choice| choice != "all");
    let (only, width) = (all(arguments.next()), all(arguments.next()));
    let own = width.as_deref().and_then(|size| {
        let (wide, high) = size.split_once('x')?;
        Some((wide.parse().ok()?, high.parse().ok()?))
    });
    let sizes: Vec<(f32, f32)> = match own {
        Some(size) => vec![size],
        None => SIZES
            .into_iter()
            .filter(|(wide, _)| width.as_ref().is_none_or(|w| *w == wide.to_string()))
            .collect(),
    };
    let scale = arguments.next().and_then(|v| v.parse().ok()).unwrap_or(1.0);
    let of_cover = arguments.next().is_some_and(|word| word == "cover");
    fs::create_dir_all(&folder)?;
    let mut gpu = None;
    for scene in SCENES {
        if only
            .as_ref()
            .is_some_and(|only| only.split(',').all(|name| name != scene.name))
        {
            continue;
        }
        for &size in &sizes {
            for dark in [false, true] {
                let theme = if dark { "dark" } else { "light" };
                let name = format!("{}-{}-{theme}", scene.name, size.0);
                match draw(scene, size, (scale, of_cover), dark, &mut gpu) {
                    Ok(picture) => save(&Path::new(&folder).join(name + ".ppm"), &picture)?,
                    Err(problem) => writeln!(io::stderr(), "{name}: {problem}")?,
                }
            }
        }
    }
    // The mini player has one size.
    if only.is_none_or(|only| only == "mini") {
        for dark in [false, true] {
            let theme = if dark { "dark" } else { "light" };
            let picture = draw(&MINI, MINI_SIZE, (scale, of_cover), dark, &mut gpu);
            let picture = picture.map_err(io::Error::other)?;
            save(
                &Path::new(&folder).join(format!("mini-{theme}.ppm")),
                &picture,
            )?;
        }
    }
    Ok(())
}

/// The mini player, and the size of its window.
const MINI: Scene = Scene {
    name: "mini",
    state: State::Playing,
    set: |_| {},
    steps: &[],
};
const MINI_SIZE: (f32, f32) = (440.0, 220.0);

fn draw(
    scene: &Scene,
    size: (f32, f32),
    (scale, of_cover): (f32, bool),
    dark: bool,
    gpu: &mut Option<Arc<rune::Gpu>>,
) -> Result<RgbaFrame, String> {
    let (app, engine) = open(scene);
    if of_cover {
        engine.change(|now| Arc::make_mut(&mut now.settings).colour = Colour::Cover);
    }
    let config = HeadlessStepperConfig::default()
        .size(size.0, size.1)
        .scale(scale)
        .dark(dark)
        .gpu_timestamps(false);
    let window = if scene.name == MINI.name {
        sung_app::mini_window(app)
    } else {
        sung_app::window(app)
    };
    let mut stepper = match gpu.clone() {
        Some(gpu) => window.headless_stepper_with_gpu(gpu, config)?,
        None => window.headless_stepper(config)?,
    };
    gpu.get_or_insert_with(|| stepper.gpu().clone());
    run(&mut stepper, 0.6)?;
    for step in scene.steps {
        let seconds = act(stepper.runtime_mut(), *step)?;
        run(&mut stepper, seconds)?;
    }
    // Covers are drawn and decoded on other threads, in time that is not the window's.
    let mut quiet = 0;
    while quiet < 4 {
        park_timeout(Duration::from_millis(30));
        run(&mut stepper, 0.2)?;
        let is_quiet = engine.drawing() == 0 && !is_coming(&stepper);
        quiet = if is_quiet { quiet + 1 } else { 0 };
    }
    stepper.read_rgba_buffer()
}

/// Whether something says by its key that it is made on a thread of its own and not there yet.
fn is_coming(stepper: &HeadlessStepper<App>) -> bool {
    let all = stepper.runtime().elements();
    let mut keys = all.iter().filter_map(|element| element.key.as_deref());
    keys.any(|key| key.ends_with(" coming"))
}

fn run(stepper: &mut HeadlessStepper<App>, seconds: f64) -> Result<(), String> {
    let mut left = seconds;
    while left > 0.0 {
        stepper.step_by(FRAME)?;
        left -= FRAME;
    }
    Ok(())
}

fn save(path: &Path, picture: &RgbaFrame) -> io::Result<()> {
    let mut file = io::BufWriter::new(fs::File::create(path)?);
    write!(file, "P6\n{} {}\n255\n", picture.width, picture.height)?;
    for pixel in picture.bytes.as_chunks::<4>().0 {
        file.write_all(&pixel[..3])?;
    }
    file.flush()
}
