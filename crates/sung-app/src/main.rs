//! Sung, a music player for Linux.

use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::path::Path;
use std::sync::OnceLock;

use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use signal_hook::iterator::Signals;
use sung_app::{App, Bell, Board, ID, Launch, OnDesktop, Scripts, TITLE};
use sung_state::{Engine, Paths, StartError};

/// What the program is called on the command line, where it is installed.
const NAME: &str = "sung-next";

/// Where [`save`] finds the engine.
static ENGINE: OnceLock<Engine> = OnceLock::new();

/// Stops the music and brings everything to the disk. Rune ends the process at once when the
/// window has closed, without dropping what is still in use and without returning to `main`. It
/// does so for a reason: the driver may still be building a pipeline on a thread of its own, and
/// crashes when the process ends in order under it. So this is the last step before that.
fn save() {
    if let Some(engine) = ENGINE.get() {
        engine.end();
    }
}

/// Saves, too, when the session ends or somebody stops the program from outside.
fn save_when_told_to_stop() {
    // Without this the signals do what they always do.
    let Ok(mut signals) = Signals::new([SIGTERM, SIGINT, SIGHUP]) else {
        return;
    };
    let _ = std::thread::Builder::new()
        .name("signals".into())
        .spawn(move || {
            if let Some(signal) = signals.forever().next() {
                save();
                let _ = signal_hook::low_level::emulate_default_handler(signal);
            }
        });
}

fn main() -> std::process::ExitCode {
    let launch = match Launch::read(std::env::args_os().skip(1)) {
        Ok(Launch::Help) => return say(&Launch::help(NAME)),
        Ok(Launch::Version) => {
            return say(&format!("{TITLE} {}\n", env!("CARGO_PKG_VERSION")));
        }
        Ok(launch) => launch,
        Err(why) => return fail(&why),
    };
    // Whoever only wants the next song is not to wait for a window, or to have one come up.
    if let Launch::Do(command) = &launch
        && sung_app::pass_on(command, None)
    {
        return std::process::ExitCode::SUCCESS;
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "read here, where the program begins, like the places of its files"
    )]
    if std::env::var_os("SUNG_STAGES").is_some() {
        sung_state::show_stages();
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "the one place that reads the environment"
    )]
    let paths = Paths::find(|name| std::env::var_os(name));
    let Some(paths) = paths else {
        return stop("There is no home directory to keep a library in.");
    };
    begin_with_shaders(&paths);
    // Before anything is opened: the library is for one process. A second start hands the first
    // one its link, or has it show its window.
    if !rune::single_instance(&instance(&paths)) {
        return std::process::ExitCode::SUCCESS;
    }
    let scripts = Scripts::look_up();
    // The driver works while the library is read. It is waited for at the end of `main`, after the
    // window has closed.
    let _warming = rusty_glass::warm();
    // The engine starts before the window, and wakes it once there is one.
    let (bell, board) = (Bell::default(), Board::default());
    let (ring, told) = (bell.clone(), board.clone());
    let library = paths.data.clone();
    let engine = Engine::start(paths, move |now| {
        told.put(now);
        ring.ring();
    });
    let engine = match engine {
        Ok(engine) => engine,
        Err(error) => return stop(&reason(&error, &library)),
    };
    let _ = ENGINE.set(engine.clone());
    if let Launch::Do(command) = launch {
        engine.send(command);
    }
    save_when_told_to_stop();
    rune::fast_exit(save);
    let app = App::new(Box::new(OnDesktop::new(engine, None, board)), bell);
    scripts.wait();
    let ran = sung_app::window(app).try_run();
    // Only reached without a screen, or when the connection to it is lost.
    save();
    match ran {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => fail(&error),
    }
}

/// Begins this process once more with a place for its shaders, if it has none yet. Returns if there
/// is nothing to do or it does not work: then they are kept where the driver keeps everybody's.
fn begin_with_shaders(paths: &Paths) {
    #[expect(
        clippy::disallowed_methods,
        reason = "read here, where the program begins, like the places of its files"
    )]
    let var = |name: &str| std::env::var_os(name);
    let driver = Path::new("/proc/driver/nvidia/version");
    if let Some(added) = sung_app::shader_place(var, driver, &paths.cache) {
        // Comes back only when it failed, and nothing is lost then.
        let _ = sung_state::begin_again(added);
    }
}

/// The name under which only one process runs. One with files of its own, as in a trial run, is
/// another program.
fn instance(paths: &Paths) -> String {
    #[expect(
        clippy::disallowed_methods,
        reason = "read here, where the program begins, like the places of its files"
    )]
    if std::env::var_os("SUNG_NEXT_HOME").is_none_or(|home| home.is_empty()) {
        return ID.to_owned();
    }
    let mut hasher = DefaultHasher::new();
    paths.data.hash(&mut hasher);
    format!("{ID}.at{:x}", hasher.finish())
}

/// Answers on the terminal.
fn say(what: &str) -> std::process::ExitCode {
    use std::io::Write as _;
    match std::io::stdout().write_all(what.as_bytes()) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(_) => std::process::ExitCode::FAILURE,
    }
}

/// Why there is no engine, and where the files are that it is about.
fn reason(error: &StartError, library: &Path) -> String {
    let said = error.to_string();
    // The number of an error of the system says nothing to a person.
    let said = said.split(" (os error ").next().unwrap_or_default();
    let mut letters = said.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    let said: String = first.chain(letters).collect();
    format!("{said}. The library is in {}.", library.display())
}

/// Says why the program cannot start, on the desktop too.
fn stop(why: &str) -> std::process::ExitCode {
    let code = fail(why);
    sung_app::did_not_start(why);
    code
}

/// Says why the program ends, where someone who starts it by hand will see it.
fn fail(why: &str) -> std::process::ExitCode {
    use std::io::Write as _;
    // Nothing is left to do if even this cannot be written.
    let _ = writeln!(std::io::stderr(), "{NAME}: {why}");
    std::process::ExitCode::FAILURE
}
