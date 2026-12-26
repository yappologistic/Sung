//! Type a search, hear it.
//!
//! ```text
//! cargo run --release -p sung-state --example play -- cello suite 1
//! ```
//!
//! Plays the first song found and the ones after it. Enter pauses and goes on, `n` is next, `b`
//! is back, a number is a place in seconds, `q` quits. Keeps its files in a directory of its own
//! under the system's temporary one, not in the real library.

#![expect(
    clippy::print_stdout,
    reason = "a terminal program for trying the engine, not part of Sung"
)]

use std::error::Error;
use std::io::BufRead as _;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use sung_model::{
    Command, Loadable, Origin, PageBody, PageRequest, SearchFilter, Snapshot, Status,
};
use sung_state::{Engine, Paths};

/// What the program waits for.
enum Input {
    /// The engine has something new to show.
    Changed,
    /// Something was typed.
    Line(String),
}

fn main() -> Result<(), Box<dyn Error>> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    if words.is_empty() {
        return Err("say what to search for".into());
    }
    let (sender, inbox) = channel();
    let changed = sender.clone();
    let paths = Paths::under(&std::env::temp_dir().join("sung-play"));
    let engine = Engine::start(paths, move |_| {
        // Fails when the program is ending and nobody looks any more.
        let _ = changed.send(Input::Changed);
    })?;
    let request = PageRequest::Search {
        query: words.join(" ").into(),
        filter: SearchFilter::Songs,
    };
    engine.send(Command::Open(request.clone()));
    let tracks = loop {
        match engine.snapshot().page(&request) {
            Some(Loadable::Ready(PageBody::Search(found))) => break found.tracks.to_vec(),
            Some(Loadable::Failed(problem)) => return Err(format!("{problem:?}").into()),
            _ => {
                inbox.recv()?;
            }
        }
    };
    if tracks.is_empty() {
        return Err("nothing found".into());
    }
    engine.send(Command::Play {
        tracks,
        start: 0,
        origin: Origin::Collection,
    });
    // Reading the keyboard cannot be interrupted, so this thread ends with the program.
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if sender.send(Input::Line(line)).is_err() {
                return;
            }
        }
        let _ = sender.send(Input::Line("q".to_owned()));
    });
    let mut last = String::new();
    for input in inbox {
        match input {
            Input::Changed => {
                let line = describe(&engine.snapshot());
                if line != last {
                    println!("{line}");
                    last = line;
                }
            }
            Input::Line(line) => match line.trim() {
                "" => engine.send(Command::Toggle),
                "n" => engine.send(Command::Next),
                "b" => engine.send(Command::Previous),
                "q" => break,
                other => match other.parse() {
                    Ok(seconds) => engine.send(Command::Seek(Duration::from_secs(seconds))),
                    Err(_) => println!("Enter, n, b, q or a number of seconds"),
                },
            },
        }
    }
    Ok(())
}

fn describe(now: &Snapshot) -> String {
    let Some(track) = &now.player.track else {
        return "nothing".to_owned();
    };
    let state = match &now.player.status {
        Status::Idle => "idle".to_owned(),
        Status::Loading => "loading".to_owned(),
        Status::Playing => "playing".to_owned(),
        Status::Paused => "paused".to_owned(),
        Status::Failed(problem) => format!("failed, {problem:?}"),
    };
    let at = now.player.clock.position(Instant::now(), track.duration);
    let (title, artists) = (&track.title, track.artist_line());
    format!("{title}, {artists}: {state} at {} s", at.as_secs())
}
