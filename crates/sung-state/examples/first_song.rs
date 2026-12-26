//! How long the first song takes after a cold start, with the real catalogue and no window.
//!
//! ```text
//! cargo run --release -p sung-state --example first_song -- HOME
//! ```
//!
//! `HOME` is a directory in which Sung ran before, so that there is a queue. It opens Home as the
//! window does, waits a moment, plays, goes to the next song twice and prints each step. No sound
//! device is opened: the samples go into memory, as fast as a device would take them.

#![expect(
    clippy::print_stdout,
    reason = "a terminal program for measuring the engine, not part of Sung"
)]

use std::error::Error;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use sung_model::{Command, PageRequest, Status};
use sung_state::{Engine, Parts, Paths, Tape, show_stages};

/// How long the window is looked at before somebody presses play.
const LOOK: Duration = Duration::from_secs(1);
/// How much a device asks for at once, and how often.
const FRAMES: usize = 2048;
const PIECE: Duration = Duration::from_millis(43);
/// After this long something is broken.
const LONGEST: Duration = Duration::from_mins(1);

fn main() -> Result<(), Box<dyn Error>> {
    let home = std::env::args().nth(1).ok_or("say where its files are")?;
    show_stages();
    let (sender, inbox) = std::sync::mpsc::channel();
    let tape = Tape::default();
    let listener = tape.clone();
    // Ends with the program.
    std::thread::spawn(move || {
        loop {
            std::thread::park_timeout(PIECE);
            listener.pull(FRAMES);
        }
    });
    let parts = Parts::installed().with_output(tape);
    let engine = Engine::start_with(Paths::under(&PathBuf::from(home)), parts, move |_| {
        // Fails when the program is ending and nobody looks any more.
        let _ = sender.send(());
    })?;
    engine.send(Command::Open(PageRequest::Home));
    std::thread::park_timeout(LOOK);
    for command in [Command::Toggle, Command::Next, Command::Next] {
        let asked = Instant::now();
        let what = format!("{command:?}");
        let before = engine.snapshot().queue.current;
        let is_other = !matches!(command, Command::Toggle);
        engine.send(command);
        loop {
            let now = engine.snapshot();
            let is_its_turn = !is_other || now.queue.current != before;
            if is_its_turn && now.player.status == Status::Playing && now.player.clock.rate > 0.0 {
                break;
            }
            if asked.elapsed() > LONGEST {
                return Err(format!("{what}: {:?}", now.player.status).into());
            }
            // Only wakes up to look again.
            let _ = inbox.recv_timeout(Duration::from_millis(100));
        }
        println!("{what}: heard after {} ms", asked.elapsed().as_millis());
        std::thread::park_timeout(LOOK);
    }
    Ok(())
}
