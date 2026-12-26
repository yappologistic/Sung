//! Measures what a person's steps cost the processor, without a window.
//!
//! `cargo run --release -p sung-app --example cost -- [width] [frames a second] [rounds]`
//!
//! For each step it writes how often the view was built, how much memory was asked for, the
//! milliseconds of the first frame that answers, of the longest one and of all, and then what the
//! card is given: the passes of the busiest frame. The times are the least of all rounds, because
//! everything that disturbs them adds to them.

#[path = "../tests/it/fake.rs"]
#[expect(dead_code, reason = "the tests read what was asked, this does not")]
mod fake;
#[path = "../tests/it/scenes.rs"]
#[expect(dead_code, reason = "these steps are a few of those there are")]
mod scenes;

use std::io::{self, Write};
use std::thread::park_timeout;
use std::time::{Duration, Instant};

use allocation_counter::measure;
use rune::tooling::{HeadlessStepper, HeadlessStepperConfig};
use scenes::{Press, Scene, Step, act, open};
use sung_app::App;
use sung_testkit::State;

/// What is done and seen, one after the other in one window. Each is measured until it has come to
/// rest, which this many seconds are enough for.
const STEPS: [(&str, Step, f64); 17] = [
    ("library", Step::Ctrl('3'), 0.8),
    ("albums", Step::Click(&["library tabs/2"]), 0.8),
    ("album", Step::Click(&["albums Album"]), 0.8),
    ("songs", Step::Click(&["library tabs/1"]), 0.8),
    ("scroll", Step::Wheel(2000.0), 0.8),
    ("settings", Step::Ctrl(','), 0.8),
    ("home", Step::Ctrl('1'), 0.8),
    ("settings again", Step::Ctrl(','), 0.8),
    ("home again", Step::Ctrl('1'), 0.8),
    ("scroll home", Step::Wheel(300.0), 0.8),
    ("queue", Step::Ctrl('l'), 0.8),
    ("hover", Step::Over("bar play"), 0.4),
    ("rest", Step::Wait(1.0), 1.0),
    ("now playing", Step::Press(Press::Full), 0.8),
    ("rest there", Step::Wait(1.0), 1.0),
    ("back", Step::Press(Press::Full), 0.8),
    ("menu", Step::Menu("player"), 0.8),
];

/// What a step cost.
#[derive(Clone, Copy, Debug)]
struct Cost {
    views: u64,
    memory: u64,
    first: f64,
    most: f64,
    all: f64,
    encoding: f64,
    passes: u32,
    drawn: u32,
}

fn main() -> io::Result<()> {
    let mut arguments = std::env::args().skip(1);
    let mut number = |or: f32| arguments.next().and_then(|v| v.parse().ok()).unwrap_or(or);
    let (width, rate, rounds) = (number(1200.0), number(60.0), number(5.0));
    let mut out = io::stdout().lock();
    let mut least: Vec<(&str, Cost)> = Vec::new();
    let mut round = 0.0;
    while round < rounds {
        round += 1.0;
        let costs = walk(width, 1.0 / f64::from(rate)).map_err(io::Error::other)?;
        if least.is_empty() {
            least = costs;
            continue;
        }
        for ((_, old), (_, new)) in least.iter_mut().zip(costs) {
            *old = Cost {
                memory: old.memory.min(new.memory),
                first: old.first.min(new.first),
                most: old.most.min(new.most),
                all: old.all.min(new.all),
                encoding: old.encoding.min(new.encoding),
                ..new
            };
        }
    }
    writeln!(
        out,
        "{:15} {:>5} {:>8} {:>7} {:>7} {:>8} {:>8} {:>6} {:>6}",
        "", "views", "memory", "first", "most", "all", "encoding", "passes", "drawn"
    )?;
    for (name, cost) in least {
        writeln!(
            out,
            "{name:15} {:5} {:8} {:7.2} {:7.2} {:8.1} {:8.1} {:6} {:6}",
            cost.views,
            cost.memory,
            cost.first,
            cost.most,
            cost.all,
            cost.encoding,
            cost.passes,
            cost.drawn
        )?;
    }
    Ok(())
}

/// Goes through all steps in a new window.
fn walk(width: f32, frame: f64) -> Result<Vec<(&'static str, Cost)>, String> {
    let scene = Scene {
        name: "",
        state: State::Large,
        set: |_| {},
        steps: &[],
    };
    let begin = Instant::now();
    let (app, engine) = open(&scene);
    engine.change(fake::grow);
    let config = HeadlessStepperConfig::default()
        .size(width, 800.0)
        .scale(1.0)
        .gpu_timestamps(false);
    let mut stepper = sung_app::window(app).headless_stepper(config)?;
    let mut costs = Vec::new();
    let mut opening = Cost {
        first: begin.elapsed().as_secs_f64() * 1e3,
        // Long enough to get the fonts of every script ready.
        ..run(&mut stepper, 4.0, frame)?
    };
    opening.most = opening.most.max(opening.first);
    costs.push(("open", opening));
    for (name, step, seconds) in STEPS {
        // Covers are decoded on other threads, in time that is not the window's.
        while engine.drawing() > 0 {
            park_timeout(Duration::from_millis(1));
        }
        act(stepper.runtime_mut(), step).map_err(|problem| format!("{name}: {problem}"))?;
        costs.push((name, run(&mut stepper, seconds, frame)?));
    }
    Ok(costs)
}

/// Lets time pass and counts what that costs.
fn run(stepper: &mut HeadlessStepper<App>, seconds: f64, frame: f64) -> Result<Cost, String> {
    let before = stepper.runtime().present_view_commits();
    let mut cost = Cost {
        views: 0,
        memory: 0,
        first: 0.0,
        most: 0.0,
        all: 0.0,
        encoding: 0.0,
        passes: 0,
        drawn: 0,
    };
    let mut left = seconds;
    while left > 0.0 {
        let mut took = Err(String::new());
        cost.memory += measure(|| took = stepper.step_by(frame)).count_total;
        let took = took?;
        // A card made of software draws while the frame is handed to it, so that is kept apart.
        let all = took.update_ms;
        if cost.all <= 0.0 {
            cost.first = all;
        }
        cost.most = cost.most.max(all);
        cost.all += all;
        cost.encoding += took.encode_ms;
        cost.passes = cost.passes.max(took.extra_passes);
        cost.drawn = cost.drawn.max(took.instance_count);
        left -= frame;
    }
    cost.views = stepper.runtime().present_view_commits() - before;
    Ok(cost)
}
