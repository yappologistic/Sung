//! Sung, a music player.

// Windows opens a terminal beside every program that does not say this.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::path::Path;
use std::sync::OnceLock;

use sung_app::{App, Bell, Board, Chat, Discord, ID, Launch, OnDesktop, Scripts, TITLE};
use sung_language::{Language, tr};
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
#[cfg(unix)]
fn save_when_told_to_stop() {
    use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
    use signal_hook::iterator::Signals;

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

/// Windows asks a window to close, which saves as closing it by hand does.
#[cfg(windows)]
fn save_when_told_to_stop() {}

fn main() -> std::process::ExitCode {
    #[cfg(windows)]
    sung_native::console::attach();
    let there = address();
    let there = there.as_deref();
    let launch = match Launch::read(std::env::args_os().skip(1)) {
        Ok(Launch::Help) => return say(&Launch::help(NAME)),
        Ok(Launch::Version) => {
            return say(&format!("{TITLE} {}\n", env!("CARGO_PKG_VERSION")));
        }
        Ok(Launch::Status) => return say(&format!("{}\n", sung_app::status(there))),
        Ok(Launch::Follow) => return follow(there),
        Ok(Launch::Quit) => return quit(there),
        Ok(launch) => launch,
        Err(why) => return fail(&why),
    };
    // Whoever only wants the next song is not to wait for a window, or to have one come up.
    let mut first = None;
    if let Launch::Do(order) = launch {
        if sung_app::pass_on(&order, there) {
            return std::process::ExitCode::SUCCESS;
        }
        first = order.first();
        if first.is_none() {
            return fail("Sung is not running.");
        }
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
        return stop(|| tr!("There is no home directory to keep a library in.").to_owned());
    };
    if let Err(error) = begin_with(&paths) {
        // To go on would be to go past the proxy.
        return stop(|| tr!("The proxy cannot be used: {error}.", error));
    }
    // Before anything is opened: the library is for one process. A second start hands the first
    // one its link, or has it show its window.
    if !rune::single_instance(&instance(&paths)) {
        return std::process::ExitCode::SUCCESS;
    }
    // The Dock and Finder see to that themselves, but not a terminal.
    #[cfg(target_os = "macos")]
    if sung_app::show(there) {
        return std::process::ExitCode::SUCCESS;
    }
    // Before the first window and the first song: the system shows both under this name. Without
    // it they have the name of the file.
    #[cfg(windows)]
    let _ = sung_native::identity::take(ID, TITLE);
    // On a thread of its own: it takes a moment even to ask, if the disk is slow.
    #[cfg(target_os = "linux")]
    let _ = std::thread::Builder::new()
        .name("ahead".into())
        .spawn(|| sung_app::read_ahead(Path::new("/proc/self/exe")));
    // A Discord application that Sung shows the song under, if one was given.
    #[expect(
        clippy::disallowed_methods,
        reason = "read here, where the program begins, like the places of its files"
    )]
    let discord = Discord::find(|name| std::env::var_os(name));
    let chat = discord.and_then(|config| match Chat::start(config) {
        Ok(chat) => Some(chat),
        Err(error) => {
            use std::io::Write as _;
            let _ = writeln!(
                std::io::stderr(),
                "{TITLE}: nothing can be shown on Discord: {error}."
            );
            None
        }
    });
    let scripts = Scripts::look_up();
    // The driver works while the library is read. It is waited for at the end of `main`, after the
    // window has closed.
    let _warming = rusty_glass::warm();
    // The engine starts before the window, and wakes it once there is one.
    let (bell, board) = (Bell::default(), Board::default());
    let (ring, told) = (bell.clone(), board.clone());
    let talking = chat.clone();
    let library = paths.data.clone();
    // The settings may say another one, which the engine reads.
    sung_language::follow_system(&rune::system_languages());
    let engine = Engine::start(paths, move |now| {
        told.put(now);
        if let Some(chat) = &talking {
            chat.look(now);
        }
        ring.ring();
    });
    let engine = match engine {
        Ok(engine) => engine,
        Err(error) => return stop(|| reason(&error, &library)),
    };
    let _ = ENGINE.set(engine.clone());
    // Nothing is said there from here on, and closing it is not to end the music.
    #[cfg(windows)]
    sung_native::console::leave();
    if let Some(command) = &first {
        engine.send(command.clone());
    }
    save_when_told_to_stop();
    rune::fast_exit(save);
    let mut app = App::new(
        Box::new(OnDesktop::new(engine, there, board, bell.clone(), chat)),
        bell,
    );
    app.begun(first.as_ref());
    scripts.wait();
    let ran = sung_app::window(app).try_run();
    // Only reached without a screen, or when the connection to it is lost.
    save();
    match ran {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => fail(&error),
    }
}

/// Begins this process once more with what the graphics driver is to know and the proxy that was
/// chosen, if it has not begun with them. Returns if there is nothing to do or it does not work:
/// then shaders are kept where the driver keeps everybody's. Without the proxy it does not go on.
fn begin_with(paths: &Paths) -> std::io::Result<()> {
    #[expect(
        clippy::disallowed_methods,
        reason = "read here, where the program begins, like the places of its files"
    )]
    let var = |name: &str| std::env::var_os(name);
    #[cfg(target_os = "linux")]
    let mut added = sung_app::for_the_driver(var, &sung_app::Drawing::here(), &paths.cache);
    #[cfg(not(target_os = "linux"))]
    let mut added = Vec::new();
    let proxy = sung_state::proxy(&paths.config);
    let way = sung_app::proxied(var, &proxy);
    let is_needed = !way.is_empty();
    added.extend(way);
    if !added.is_empty() {
        let begun = sung_state::begin_again(added);
        if is_needed {
            return begun;
        }
    }
    Ok(())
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

/// Where the player that runs is found: on the bus of the session.
#[cfg(target_os = "linux")]
fn address() -> Option<String> {
    None
}

/// Where the player that runs is found: by the name under which it runs. A trial run has its own.
#[cfg(not(target_os = "linux"))]
fn address() -> Option<String> {
    #[expect(
        clippy::disallowed_methods,
        reason = "read here, where the program begins, like the places of its files"
    )]
    let paths = Paths::find(|name| std::env::var_os(name));
    paths.as_ref().map(instance)
}

/// Answers on the terminal.
fn say(what: &str) -> std::process::ExitCode {
    use std::io::Write as _;
    match std::io::stdout().write_all(what.as_bytes()) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(_) => std::process::ExitCode::FAILURE,
    }
}

/// Answers on the terminal again and again.
fn follow(there: Option<&str>) -> std::process::ExitCode {
    // It ends when nobody reads it any more, which is how a bar stops it.
    match sung_app::follow(there, &mut std::io::stdout()) {
        Err(error) if error.kind() != std::io::ErrorKind::BrokenPipe => fail(&error.to_string()),
        _ => std::process::ExitCode::SUCCESS,
    }
}

/// Ends the player that runs, for whoever is about to replace the program or its files.
fn quit(there: Option<&str>) -> std::process::ExitCode {
    match sung_app::quit(there) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => fail(&format!("Sung did not end: {error}.")),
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
    tr!(
        "{error}. The library is in {place}.",
        error = said,
        place = library.display()
    )
}

/// Says why the program cannot start: on the terminal, where everything is English, and on the
/// desktop in the language of that.
fn stop(why: impl Fn() -> String) -> std::process::ExitCode {
    sung_language::choose(Language::English);
    let code = fail(&why());
    sung_language::follow_system(&rune::system_languages());
    sung_language::choose(Language::System);
    sung_app::did_not_start(&why());
    code
}

/// Says why the program ends, where someone who starts it by hand will see it.
fn fail(why: &str) -> std::process::ExitCode {
    use std::io::Write as _;
    // Nothing is left to do if even this cannot be written.
    let _ = writeln!(std::io::stderr(), "{NAME}: {why}");
    std::process::ExitCode::FAILURE
}
