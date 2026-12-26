//! Every screen and state by name, and how a person gets to it.

use rune::{Key, KeyEvent, Mods, Runtime};
use sung_app::{App, Bell};
use sung_model::{Colour, Layout, Setting, Settings, Snapshot};
use sung_testkit::{State, snapshot};

use crate::fake::Fake;

/// One thing a person does.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Step {
    /// Clicks the first of these controls there is. Which one that is depends on the width.
    Click(&'static [&'static str]),
    /// Clicks it with the other button.
    Menu(&'static str),
    /// Puts the pointer over it.
    Over(&'static str),
    /// Presses Ctrl with a letter.
    Ctrl(char),
    /// Presses a key.
    Press(Press),
    /// Types.
    Type(&'static str),
    /// Turns the wheel over the open menu or the main pane by so many points.
    Wheel(f32),
    /// Turns the wheel over the menu or the pane this is in until it stands in the middle of that.
    Reach(&'static str),
    /// The desktop asks for more contrast, less movement and nothing to see through.
    Desktop,
    /// Chooses this file in the dialog of the desktop.
    File(&'static str),
    /// Waits, in seconds.
    Wait(f64),
}

/// The keys the scenes use that carry data, spelled so that a scene can be a constant.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Press {
    Tab,
    Full,
    Actions,
}

pub(crate) struct Scene {
    pub(crate) name: &'static str,
    pub(crate) state: State,
    pub(crate) set: fn(&mut Settings),
    pub(crate) steps: &'static [Step],
}

use Step::{Click, Ctrl, File, Menu, Over, Type, Wait, Wheel};

/// The interface as large as the window has room for.
const fn large(name: &'static str, steps: &'static [Step]) -> Scene {
    Scene {
        name,
        state: State::Playing,
        set: |settings| settings.interface_size = Some(200),
        steps,
    }
}

const fn scene(name: &'static str, state: State, steps: &'static [Step]) -> Scene {
    Scene {
        name,
        state,
        set: |_| {},
        steps,
    }
}

/// What turns the covers of a page into rows.
fn rows(page: &str) -> Setting {
    let layout = Layout {
        grid: Some(false),
        ..Layout::default()
    };
    Setting::Layout(page.into(), layout)
}

const FULL: Step = Step::Press(Press::Full);
/// Opens the menu of the song on the now playing page.
const SONG: Step = Click(&["playing more"]);
/// Where the bar has no room for it, it is on the now playing page.
const VOLUME: Step = Click(&["bar volume", "player song"]);
const TAB: Step = Step::Press(Press::Tab);

const SETTINGS: Step = Ctrl(',');
const REACH: Step = Step::Reach("settings Server");
const SERVER: Step = Click(&["settings Server"]);
const CIDER: Step = Click(&["settings Cider"]);
const LISTENS: Step = Click(&["settings Listens"]);
const FOLDERS: Step = Click(&["settings folders"]);
const LIBRARY: Step = Ctrl('3');
/// The menu of the library, in whichever pane that is.
const MORE: Step = Click(&["library more", "list more"]);
/// A song whose file is gone.
const GONE: &str = "song local_youtube:song2";

pub(crate) const SCENES: &[Scene] = &[
    scene("home", State::Playing, &[]),
    scene("home-paused", State::Paused, &[]),
    scene("home-idle", State::Idle, &[]),
    scene("home-loading", State::Loading, &[]),
    scene("home-empty", State::Empty, &[]),
    scene("home-offline", State::Offline, &[]),
    scene("home-buffering", State::Buffering, &[]),
    scene("home-failed", State::Failed, &[]),
    scene("home-unknown", State::UnknownLength, &[]),
    scene("home-end", State::Playing, &[Wheel(4000.0)]),
    scene("home-focus", State::Playing, &[TAB, TAB, TAB, TAB, TAB]),
    scene("cover-hover", State::Playing, &[Over("tile")]),
    scene("search", State::Playing, &[Ctrl('k')]),
    scene(
        "results",
        State::Playing,
        &[Ctrl('k'), Type("glass"), Wait(1.0)],
    ),
    scene(
        "results-best",
        State::Filling,
        &[Ctrl('k'), Type("glass"), Wait(1.0)],
    ),
    scene(
        "results-none",
        State::Empty,
        &[Ctrl('k'), Type("glass"), Wait(1.0)],
    ),
    scene("library", State::Playing, &[Ctrl('3')]),
    Scene {
        name: "albums-rows",
        state: State::Playing,
        set: |settings| settings.apply(rows("albums")),
        steps: &[Ctrl('3'), Click(&["library tabs/2"])],
    },
    Scene {
        name: "albums-rows-menu",
        state: State::Playing,
        set: |settings| settings.apply(rows("albums")),
        steps: &[Ctrl('3'), Click(&["library tabs/2"]), MORE],
    },
    Scene {
        name: "albums-menu",
        state: State::Playing,
        set: |_| {},
        steps: &[Ctrl('3'), Click(&["library tabs/2"]), MORE],
    },
    Scene {
        name: "library-close",
        state: State::Playing,
        set: |settings| settings.compact = true,
        steps: &[Ctrl('3')],
    },
    Scene {
        name: "songs-close",
        state: State::Playing,
        set: |settings| settings.compact = true,
        steps: &[Ctrl('3'), Click(&["library tabs/1"])],
    },
    Scene {
        name: "queue-close",
        state: State::Playing,
        set: |settings| settings.compact = true,
        steps: &[Ctrl('l')],
    },
    Scene {
        name: "playlist-close",
        state: State::Playing,
        set: |settings| settings.compact = true,
        steps: &[Ctrl('3'), Click(&["list Playlist"])],
    },
    scene("actions", State::Playing, &[Step::Press(Press::Actions)]),
    scene(
        "actions-found",
        State::Playing,
        &[Step::Press(Press::Actions), Type("li"), Wait(0.3)],
    ),
    scene(
        "actions-none",
        State::Playing,
        &[Step::Press(Press::Actions), Type("glockenspiel"), Wait(0.3)],
    ),
    scene("library-empty", State::Empty, &[Ctrl('3')]),
    scene(
        "songs",
        State::Playing,
        &[Ctrl('3'), Click(&["library tabs/1"])],
    ),
    scene(
        "chosen",
        State::Playing,
        &[Ctrl('3'), Click(&["library tabs/1"]), Ctrl('a')],
    ),
    scene(
        "sort-menu",
        State::Playing,
        &[Ctrl('3'), Click(&["library tabs/1"]), Click(&["sort list"])],
    ),
    scene(
        "finding",
        State::Playing,
        &[
            Ctrl('3'),
            Click(&["library tabs/1"]),
            Click(&["find in list"]),
            Type("rill"),
        ],
    ),
    scene(
        "songs-none",
        State::Empty,
        &[Ctrl('3'), Click(&["library tabs/1"])],
    ),
    scene(
        "songs-many",
        State::Large,
        &[Ctrl('3'), Click(&["library tabs/1"]), Wheel(90_000.0)],
    ),
    scene(
        "songs-other",
        State::Unavailable,
        &[Ctrl('3'), Click(&["library tabs/1"])],
    ),
    scene(
        "albums",
        State::Playing,
        &[Ctrl('3'), Click(&["library tabs/2"])],
    ),
    scene(
        "artists",
        State::Playing,
        &[Ctrl('3'), Click(&["library tabs/3"])],
    ),
    scene(
        "album",
        State::Playing,
        &[
            Ctrl('3'),
            Click(&["library tabs/2"]),
            Click(&["albums Album"]),
        ],
    ),
    scene(
        "artist",
        State::Playing,
        &[
            Ctrl('3'),
            Click(&["library tabs/3"]),
            Click(&["artists Artist"]),
        ],
    ),
    scene(
        "playlist",
        State::Playing,
        &[Ctrl('3'), Click(&["list Playlist"])],
    ),
    scene(
        "song-menu",
        State::Playing,
        &[Ctrl('3'), Click(&["library tabs/1"]), Menu("song")],
    ),
    scene("song-menu-playing", State::Tuned, &[Menu("player")]),
    scene(
        "sleep",
        State::Playing,
        &[
            Menu("player"),
            Step::Reach("menu sleep"),
            Click(&["menu sleep"]),
        ],
    ),
    scene(
        "sleep-runs",
        State::Tuned,
        &[
            Menu("player"),
            Step::Reach("menu sleep"),
            Click(&["menu sleep"]),
        ],
    ),
    scene(
        "speed",
        State::Tuned,
        &[
            Menu("player"),
            Step::Reach("menu sound"),
            Click(&["menu sound"]),
            Step::Reach("menu speed"),
            Click(&["menu speed"]),
        ],
    ),
    scene(
        "trim",
        State::Tuned,
        &[
            Menu("player"),
            Step::Reach("menu sound"),
            Click(&["menu sound"]),
            Step::Reach("menu trim"),
            Click(&["menu trim"]),
        ],
    ),
    scene(
        "trim-none",
        State::Playing,
        &[
            Menu("player"),
            Step::Reach("menu sound"),
            Click(&["menu sound"]),
            Step::Reach("menu trim"),
            Click(&["menu trim"]),
        ],
    ),
    scene(
        "song-menu-end",
        State::Tuned,
        &[Menu("player"), Wheel(600.0)],
    ),
    Scene {
        name: "song-menu-contrast",
        state: State::Tuned,
        set: |settings| settings.high_contrast = true,
        steps: &[Menu("player")],
    },
    scene(
        "page-menu",
        State::Playing,
        &[Ctrl('3'), Click(&["list Playlist"]), Click(&["page more"])],
    ),
    scene(
        "tidy",
        State::Playing,
        &[
            Ctrl('3'),
            Click(&["list Playlist"]),
            Click(&["page more"]),
            Step::Reach("menu tidy"),
            Click(&["menu tidy"]),
        ],
    ),
    scene(
        "versions",
        State::Playing,
        &[
            Ctrl('3'),
            Click(&["list Playlist"]),
            Click(&["page more"]),
            Step::Reach("menu versions"),
            Click(&["menu versions"]),
        ],
    ),
    scene(
        "cropping",
        State::Playing,
        &[
            Ctrl('3'),
            Click(&["list Playlist"]),
            Click(&["page more"]),
            Step::Reach("menu picture"),
            Click(&["menu picture"]),
            File("/pictures/cover:3"),
        ],
    ),
    scene(
        "rules-new",
        State::Playing,
        &[
            Ctrl('3'),
            Click(&["library more", "list more"]),
            Click(&["menu smart"]),
        ],
    ),
    scene(
        "rules",
        State::Playing,
        &[
            Ctrl('3'),
            Step::Reach("list Playlist smart:1"),
            Menu("list Playlist smart:1"),
            Click(&["menu rules"]),
        ],
    ),
    scene(
        "playing-menu",
        State::Playing,
        &[FULL, Click(&["playing more"])],
    ),
    scene(
        "details",
        State::Playing,
        &[
            Menu("player"),
            Step::Reach("menu details"),
            Click(&["menu details"]),
        ],
    ),
    scene(
        "cover",
        State::Playing,
        &[
            Menu("player"),
            Step::Reach("menu view"),
            Click(&["menu view"]),
            Step::Reach("menu cover"),
            Click(&["menu cover"]),
            Wait(0.6),
        ],
    ),
    scene(
        "cover-near",
        State::Playing,
        &[
            FULL,
            Click(&["playing more"]),
            Step::Reach("menu view"),
            Click(&["menu view"]),
            Step::Reach("menu cover"),
            Click(&["menu cover"]),
            Click(&["view in"]),
            Click(&["view in"]),
        ],
    ),
    scene(
        "library-menu",
        State::Playing,
        &[Ctrl('3'), Click(&["library more", "list more"])],
    ),
    scene(
        "statistics",
        State::Playing,
        &[
            Ctrl('3'),
            Click(&["library more", "list more"]),
            Click(&["menu statistics"]),
        ],
    ),
    scene(
        "statistics-none",
        State::Empty,
        &[
            Ctrl('3'),
            Click(&["library more", "list more"]),
            Click(&["menu statistics"]),
        ],
    ),
    scene(
        "statistics-loading",
        State::Loading,
        &[
            Ctrl('3'),
            Click(&["library more", "list more"]),
            Click(&["menu statistics"]),
        ],
    ),
    scene(
        "sessions",
        State::Playing,
        &[
            Ctrl('3'),
            Click(&["library more", "list more"]),
            Click(&["menu saved queues"]),
        ],
    ),
    scene(
        "sessions-none",
        State::Empty,
        &[
            Ctrl('3'),
            Click(&["library more", "list more"]),
            Click(&["menu saved queues"]),
        ],
    ),
    scene(
        "session-ask",
        State::Playing,
        &[
            Ctrl('3'),
            Click(&["library more", "list more"]),
            Click(&["menu saved queues"]),
            Click(&["session 2"]),
        ],
    ),
    scene(
        "queue-menu",
        State::Playing,
        &[Ctrl('l'), Click(&["queue more", "page queue more"])],
    ),
    scene("song-menu-cider", State::Cider, &[Menu("player")]),
    scene("settings-sources", State::Files, &[SETTINGS, REACH]),
    scene("server-form", State::Playing, &[SETTINGS, REACH, SERVER]),
    scene(
        "server-refused",
        State::ServerRefused,
        &[SETTINGS, REACH, SERVER],
    ),
    scene(
        "server-connecting",
        State::ServerConnecting,
        &[SETTINGS, REACH, SERVER],
    ),
    scene("server-dialog", State::Server, &[SETTINGS, REACH, SERVER]),
    scene("cider-form", State::CiderAbsent, &[SETTINGS, REACH, CIDER]),
    scene(
        "listens-refused",
        State::ListensRefused,
        &[SETTINGS, REACH, LISTENS],
    ),
    scene(
        "listens-dialog",
        State::Listens,
        &[SETTINGS, REACH, LISTENS],
    ),
    scene("folders", State::Files, &[SETTINGS, REACH, FOLDERS]),
    scene("folders-none", State::Playing, &[SETTINGS, REACH, FOLDERS]),
    scene(
        "files",
        State::Files,
        &[LIBRARY, MORE, Click(&["menu Local"])],
    ),
    scene(
        "files-reading",
        State::FilesReading,
        &[LIBRARY, MORE, Click(&["menu Local"])],
    ),
    scene(
        "files-folders",
        State::Files,
        &[
            LIBRARY,
            MORE,
            Click(&["menu Local"]),
            Click(&["source kinds 5/4"]),
        ],
    ),
    scene(
        "files-genres",
        State::Files,
        &[
            LIBRARY,
            MORE,
            Click(&["menu Local"]),
            Click(&["source kinds 5/3"]),
        ],
    ),
    scene(
        "files-menu",
        State::Files,
        &[
            LIBRARY,
            MORE,
            Click(&["menu Local"]),
            Click(&["source more"]),
        ],
    ),
    scene(
        "files-search",
        State::Files,
        &[
            LIBRARY,
            MORE,
            Click(&["menu Local"]),
            Click(&["find here"]),
            Type("glass"),
            Wait(1.0),
        ],
    ),
    scene("sources", State::Server, &[LIBRARY]),
    scene(
        "song-menu-gone",
        State::Files,
        &[LIBRARY, MORE, Click(&["menu Local"]), Menu(GONE)],
    ),
    scene(
        "server",
        State::Server,
        &[LIBRARY, MORE, Click(&["menu Subsonic"])],
    ),
    scene(
        "server-albums",
        State::Server,
        &[
            LIBRARY,
            MORE,
            Click(&["menu Subsonic"]),
            Click(&["source kinds 4/1"]),
        ],
    ),
    scene(
        "server-album",
        State::Server,
        &[
            LIBRARY,
            MORE,
            Click(&["menu Subsonic"]),
            Click(&["source kinds 4/1"]),
            Click(&["Subsonic albums Album"]),
        ],
    ),
    scene(
        "server-liked",
        State::Server,
        &[
            LIBRARY,
            MORE,
            Click(&["menu Subsonic"]),
            Click(&["Subsonic Liked songs"]),
        ],
    ),
    scene(
        "server-menu",
        State::Server,
        &[
            LIBRARY,
            MORE,
            Click(&["menu Subsonic"]),
            Click(&["source more"]),
        ],
    ),
    scene(
        "server-loading",
        State::ServerLoading,
        &[LIBRARY, MORE, Click(&["menu Subsonic"])],
    ),
    scene(
        "server-absent",
        State::ServerAbsent,
        &[LIBRARY, MORE, Click(&["menu Subsonic"])],
    ),
    scene(
        "cider",
        State::Cider,
        &[LIBRARY, MORE, Click(&["menu AppleMusic"])],
    ),
    scene(
        "cider-absent",
        State::CiderAbsent,
        &[LIBRARY, MORE, Click(&["menu AppleMusic"])],
    ),
    Scene {
        name: "ring",
        state: State::Playing,
        set: |settings| settings.visualiser = true,
        steps: &[Click(&["player song"]), Wait(1.0)],
    },
    scene("film", State::Moving, &[FULL, Wait(0.5)]),
    Scene {
        name: "film-ring",
        state: State::Moving,
        set: |settings| settings.visualiser = true,
        steps: &[FULL, Wait(1.0)],
    },
    scene(
        "film-menu",
        State::Moving,
        &[
            FULL,
            Click(&["playing more"]),
            Step::Reach("menu view"),
            Click(&["menu view"]),
            Step::Reach("menu film"),
            Click(&["menu film"]),
        ],
    ),
    scene("welcome", State::New, &[]),
    scene("welcome-bare", State::Bare, &[]),
    scene(
        "welcome-looks",
        State::New,
        &[Click(&["welcome on"]), Wait(0.5)],
    ),
    Scene {
        name: "welcome-start",
        state: State::Server,
        set: |settings| settings.welcomed = false,
        steps: &[
            Click(&["welcome on"]),
            Wait(0.5),
            Click(&["welcome on"]),
            Wait(0.5),
        ],
    },
    scene("accent", State::DesktopColour, &[]),
    scene("accent-settings", State::Dressed, &[Ctrl(',')]),
    scene(
        "rating",
        State::Server,
        &[Menu("player"), Click(&["menu rate"])],
    ),
    scene(
        "pick-server",
        State::Server,
        &[Menu("player"), Click(&["menu add"])],
    ),
    scene(
        "outputs",
        State::Playing,
        &[VOLUME, Click(&["page outputs", "bar outputs"])],
    ),
    scene("queue", State::Playing, &[Ctrl('l')]),
    Scene {
        name: "queue-wide",
        state: State::Playing,
        set: |settings| settings.side_width = 560,
        steps: &[Ctrl('l')],
    },
    scene("lyrics", State::Playing, &[Ctrl('y')]),
    scene("lyrics-plain", State::PlainLyrics, &[Ctrl('y')]),
    scene("lyrics-none", State::NoLyrics, &[Ctrl('y')]),
    // Its place is one where nothing is sung.
    scene(
        "lyrics-pause",
        State::Playing,
        &[Ctrl('y'), Click(&["lyric 4", "page lyric 4"])],
    ),
    scene(
        "lyrics-menu",
        State::OwnLyrics,
        &[
            FULL,
            SONG,
            Step::Reach("menu lyrics"),
            Click(&["menu lyrics"]),
        ],
    ),
    scene(
        "lyrics-find",
        State::OwnLyrics,
        &[
            FULL,
            SONG,
            Step::Reach("menu lyrics"),
            Click(&["menu lyrics"]),
            Click(&["words find"]),
            Type("radio"),
        ],
    ),
    scene(
        "lyrics-timing",
        State::OwnLyrics,
        &[
            FULL,
            SONG,
            Step::Reach("menu lyrics"),
            Click(&["menu lyrics"]),
            Click(&["words timing"]),
        ],
    ),
    Scene {
        name: "lyrics-large",
        state: State::Playing,
        set: |settings| {
            settings.lyrics_size = 32;
            settings.lyrics_hide_sung = true;
        },
        steps: &[Ctrl('y')],
    },
    Scene {
        name: "lyrics-poster",
        state: State::Playing,
        set: |settings| settings.lyrics_poster = true,
        steps: &[FULL, Ctrl('y')],
    },
    scene("volume", State::Playing, &[VOLUME]),
    scene("playing", State::Playing, &[FULL]),
    scene("playing-paused", State::Paused, &[FULL]),
    scene("playing-tucked", State::Paused, &[FULL, Wait(4.0)]),
    scene(
        "playing-queue",
        State::Playing,
        &[FULL, Click(&["faces/2", "faces/1"])],
    ),
    scene("playing-lyrics", State::Playing, &[FULL, Ctrl('y')]),
    Scene {
        name: "playing-cover-colour",
        state: State::Playing,
        set: |settings| settings.colour = Colour::Cover,
        steps: &[FULL],
    },
    Scene {
        name: "home-cover-colour",
        state: State::Playing,
        set: |settings| settings.colour = Colour::Cover,
        steps: &[],
    },
    Scene {
        name: "home-contrast",
        state: State::Playing,
        set: |settings| settings.high_contrast = true,
        steps: &[],
    },
    Scene {
        name: "home-solid",
        state: State::Playing,
        set: |settings| settings.glass = 0,
        steps: &[],
    },
    scene("settings", State::Playing, &[Ctrl(',')]),
    scene(
        "arrange",
        State::Playing,
        &[
            Ctrl(','),
            Step::Reach("arrange home"),
            Click(&["arrange home"]),
        ],
    ),
    scene("settings-tuned", State::Tuned, &[Ctrl(','), Wheel(500.0)]),
    scene("settings-end", State::Private, &[Ctrl(','), Wheel(900.0)]),
    scene(
        "settings-storage",
        State::Playing,
        &[Ctrl(','), Wheel(4000.0)],
    ),
    scene(
        "settings-found",
        State::Playing,
        &[Ctrl(','), Ctrl('f'), Type("lyrics")],
    ),
    scene(
        "settings-nothing",
        State::Playing,
        &[Ctrl(','), Ctrl('f'), Type("zither")],
    ),
    scene(
        "settings-decided",
        State::Playing,
        &[Step::Desktop, Ctrl(',')],
    ),
    scene(
        "volume-typed",
        State::Playing,
        &[VOLUME, Click(&["bar volume number", "page volume level"])],
    ),
    large("home-large", &[]),
    large("playing-large", &[FULL]),
    large("settings-large", &[Ctrl(',')]),
    large("song-menu-large", &[Menu("player")]),
    large("keys-large", &[Type("?")]),
    scene("home-private", State::Private, &[]),
    scene("playing-private", State::Private, &[FULL]),
    scene("keys", State::Playing, &[Type("?")]),
    scene("undo", State::Undo, &[]),
    scene("notice", State::Notice, &[]),
    scene("offer", State::Offer, &[]),
    scene("folded", State::Playing, &[Wheel(600.0)]),
];

/// The window of a scene, before anybody touched it.
pub(crate) fn open(scene: &Scene) -> (App, Fake) {
    let mut now: Snapshot = snapshot(scene.state);
    let mut settings = (*now.settings).clone();
    (scene.set)(&mut settings);
    now.settings = settings.into();
    let fake = Fake::new(now);
    (App::new(Box::new(fake.clone()), Bell::default()), fake)
}

fn key(key: Key, ctrl: bool) -> KeyEvent {
    KeyEvent {
        key,
        mods: Mods {
            ctrl,
            ..Mods::default()
        },
    }
}

/// The first element on screen whose key is one of `names`, or else begins with one and a space.
pub(crate) fn named(runtime: &Runtime<App>, names: &[&str]) -> Option<(f32, f32)> {
    let all = runtime.elements();
    let there = |wanted: &dyn Fn(&str) -> bool| {
        all.iter().find(|element| {
            !element.exiting && element.rect[2] > 0.0 && element.key.as_deref().is_some_and(wanted)
        })
    };
    let exactly = names.iter().find_map(|name| there(&|key| key == *name));
    let found = exactly.or_else(|| {
        names.iter().find_map(|name| {
            there(&|key| {
                let rest = key.strip_prefix(name);
                rest.is_some_and(|rest| rest.starts_with(' '))
            })
        })
    });
    let [x, y, w, h] = found?.rect;
    Some((x + w / 2.0, y + h / 2.0))
}

/// Does one step. `frame` draws one, that many seconds after the last.
pub(crate) fn act(runtime: &mut Runtime<App>, step: Step) -> Result<f64, String> {
    let place = |runtime: &Runtime<App>, names: &[&str]| {
        named(runtime, names).ok_or_else(|| {
            let keys = runtime.elements().into_iter().filter_map(|e| e.key);
            format!("no {names:?} among {:?}", keys.collect::<Vec<_>>())
        })
    };
    match step {
        Click(names) => {
            let (x, y) = place(runtime, names)?;
            runtime.pointer_move(x, y);
            runtime.pointer_down(x, y);
            runtime.pointer_up(x, y);
            runtime.pointer_leave();
        }
        Menu(name) => {
            let (x, y) = place(runtime, &[name])?;
            runtime.pointer_move(x, y);
            runtime.secondary_down(x, y);
            runtime.secondary_up(x, y);
            runtime.pointer_leave();
        }
        Over(name) => {
            let (x, y) = place(runtime, &[name])?;
            runtime.pointer_move(x, y);
        }
        Ctrl(letter) => runtime.key(key(Key::Command(letter), true)),
        Step::Press(Press::Tab) => runtime.key(key(Key::Tab, false)),
        Step::Press(Press::Full) => runtime.key(key(Key::Function(11), false)),
        Step::Press(Press::Actions) => {
            let mut key = key(Key::Command('p'), true);
            key.mods.shift = true;
            runtime.key(key);
        }
        Type(text) => {
            for letter in text.chars() {
                runtime.key(key(Key::Text(letter.to_string()), false));
            }
        }
        Wheel(by) => {
            let (x, y) = place(runtime, &["menu", "main"])?;
            runtime.pointer_move(x, y);
            runtime.wheel(x, y, -by);
            runtime.pointer_leave();
        }
        Step::Reach(name) => {
            let (x, y) = place(runtime, &[name])?;
            let menu = name.starts_with("menu");
            let around = if menu { "menu glass" } else { "main" };
            let (_, middle) = place(runtime, &[around])?;
            runtime.pointer_move(x, middle);
            runtime.wheel(x, middle, middle - y);
            runtime.pointer_leave();
        }
        File(name) => {
            let chosen = Some(std::path::PathBuf::from(name));
            runtime
                .resolve_file_dialog(chosen)
                .map_err(|error| format!("{error:?}"))?;
        }
        Step::Desktop => {
            runtime.set_system_increased_contrast(true);
            runtime.set_system_reduced_motion(true);
            runtime.set_system_reduced_transparency(true);
        }
        Wait(seconds) => return Ok(seconds),
    }
    Ok(0.6)
}
