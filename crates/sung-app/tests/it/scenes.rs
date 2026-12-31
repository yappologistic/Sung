//! Every screen and state by name, and how a person gets to it.

use rune::{Key, KeyEvent, Mods, Runtime};
use sung_app::{App, Bell};
use sung_model::{
    Backdrop, Colour, Column, Columns, Crossfeed, Layout, LightUp, LineSpace, Loudness, Room,
    Scene as Scenery, Season, Setting, Settings, Shape, Snapshot, SongEdit, Staged, Tone,
};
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
    /// The page asks to fill the screen, and the desktop lets it.
    Fill,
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

use Step::{Click, Ctrl, File, Fill, Menu, Over, Type, Wait, Wheel};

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

/// The now playing page set up in another way.
const fn staged(name: &'static str, set: fn(&mut Settings), steps: &'static [Step]) -> Scene {
    Scene {
        name,
        state: State::Playing,
        set,
        steps,
    }
}

/// A picture of the person's own behind the page, as soft as that.
pub(crate) fn picture(settings: &mut Settings, softness: u8) {
    settings
        .stage
        .apply(Staged::Picture(Some("/pictures/cover:7".into())));
    settings.stage.apply(Staged::Softness(softness));
}

/// The same with the video of the song.
const fn screened(name: &'static str, steps: &'static [Step]) -> Scene {
    Scene {
        name,
        state: State::Video,
        set: |now| now.stage.scene = Scenery::Film,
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

/// A tone for the output that is in use in every state.
fn tone(tone: Tone) -> Setting {
    Setting::Sound(Shape::Tone("Speakers".into(), tone))
}

/// Everything about the sound changed.
fn shaped(settings: &mut Settings) {
    let own = [
        ("Kitchen", [2, 5, 9, 4, 0, -3, -6, 0, 5, 9]),
        (
            "The old headphones with the long cable",
            [0, 0, 4, 8, 4, 0, -8, -12, -4, 0],
        ),
    ];
    for (name, tone) in own {
        settings.apply(Setting::Sound(Shape::Keep(name.into(), tone)));
    }
    settings.apply(tone(own[1].1));
    for shape in [
        Shape::Crossfeed("Speakers".into(), Crossfeed::Light),
        Shape::Edit(SongEdit::SlowedWide),
        Shape::Room(Room::Hall),
        Shape::Singer(true),
        Shape::Loudness(Loudness::Loud),
        Shape::Highest(80),
        Shape::Facts(true),
    ] {
        settings.apply(Setting::Sound(shape));
    }
    settings.even_loudness = true;
}

const REACH_SOUND: Step = Step::Reach("set Sound");
const OPEN_SOUND: Step = Click(&["set Sound"]);
const SOUND: &[Step] = &[SETTINGS, REACH_SOUND, OPEN_SOUND];

/// Gives a list these columns beside those it has by itself.
fn columns(list: &str, more: &[Column]) -> Setting {
    let usual = Columns::default();
    let more = more.iter().filter(|one| !usual.has(**one));
    let layout = Layout {
        columns: more.fold(usual, |columns, one| columns.turned(*one)),
        ..Layout::default()
    };
    Setting::Layout(list.into(), layout)
}

const FULL: Step = Step::Press(Press::Full);
/// Opens the menu of the song on the now playing page.
const SONG: Step = Click(&["playing more"]);
/// Where the bar has no room for it, it is on the now playing page.
const VOLUME: Step = Click(&["bar volume", "player song"]);
const TAB: Step = Step::Press(Press::Tab);

const SETTINGS: Step = Ctrl(',');
const FONTS: Step = Click(&["set Font"]);
const REACH: Step = Step::Reach("settings Server");
const SERVER: Step = Click(&["settings Server"]);
const CIDER: Step = Click(&["settings Cider"]);
const LISTENS: Step = Click(&["settings Listens"]);
const FOLDERS: Step = Click(&["settings folders"]);
const LIBRARY: Step = Ctrl('3');
/// In the library the albums are the third of its lists.
const ALBUMS: Step = Click(&["library tabs/2"]);
const INSIDE: Step = Click(&["menu inside"]);
/// Opens the rail, or a folder where there is none.
const RAIL: Step = Click(&["rail menu", "folder 1"]);
/// The menu of the library, in whichever pane that is.
const MORE: Step = Click(&["library more", "list more"]);
/// A podcast that is followed, on Home.
const PODCAST: &str = "home New episodes OnlinePlaylist MPSPPLshow0";
/// A song whose file is gone.
const GONE: &str = "song local_youtube:song2";

/// Words that move in every way they can.
const ALIVE: fn(&mut Settings) = |settings| {
    let looks = &mut settings.finds.looks;
    (looks.follow, looks.light, looks.rise) = (true, true, true);
    looks.voices = true;
};

/// The light goes through each letter, as it does for who chose nothing.
const BY_LETTER: fn(&mut Settings) = |settings| settings.finds.looks.light_up = LightUp::Letters;

pub(crate) const SCENES: &[Scene] = &[
    staged("flow", |now| now.stage.scene = Scenery::Flow, &[FULL]),
    staged(
        "flow-lyrics",
        |now| now.stage.scene = Scenery::Flow,
        &[FULL, Ctrl('y')],
    ),
    staged("records", |now| now.stage.scene = Scenery::Records, &[FULL]),
    staged(
        "records-browsed",
        |now| now.stage.scene = Scenery::Records,
        &[FULL, TAB, Wait(1.0)],
    ),
    staged(
        "records-queue",
        |now| now.stage.scene = Scenery::Records,
        &[FULL, Click(&["faces/2"])],
    ),
    staged("words", |now| now.stage.scene = Scenery::Words, &[FULL]),
    Scene {
        name: "words-by-word",
        state: State::WordByWord,
        set: |settings| {
            settings.stage.scene = Scenery::Words;
            settings.finds.looks.light_up = LightUp::Words;
        },
        steps: &[FULL],
    },
    staged("horizon", |now| now.stage.scene = Scenery::Horizon, &[FULL]),
    staged(
        "horizon-lyrics",
        |now| now.stage.scene = Scenery::Horizon,
        &[FULL, Click(&["faces/1"])],
    ),
    staged("wide", |now| now.stage.scene = Scenery::Wide, &[FULL]),
    staged(
        "wide-lyrics",
        |now| now.stage.scene = Scenery::Wide,
        &[FULL, Click(&["faces/1"])],
    ),
    screened("video", &[FULL]),
    screened("video-lyrics", &[FULL, Click(&["faces/1"])]),
    screened("video-filled", &[FULL, Fill]),
    screened("video-resting", &[FULL, Fill, Wait(4.0)]),
    screened(
        "video-stages",
        &[FULL, Click(&["page stages", "playing more"])],
    ),
    screened(
        "video-actions",
        &[Step::Press(Press::Actions), Type("watch")],
    ),
    staged("filled", |_| {}, &[FULL, Fill]),
    staged(
        "resting",
        |now| now.stage.scene = Scenery::Records,
        &[FULL, Fill, Wait(4.0)],
    ),
    staged("drift", |now| now.stage.backdrop = Backdrop::Drift, &[FULL]),
    staged(
        "behind",
        |now| (now.stage.backdrop, now.stage.everywhere) = (Backdrop::Drift, true),
        &[],
    ),
    staged(
        "behind-album",
        |now| {
            (now.stage.backdrop, now.stage.everywhere) = (Backdrop::Cover, true);
            now.stage.strength = 100;
        },
        &[
            Ctrl('3'),
            Click(&["library tabs/2"]),
            Click(&["albums Album"]),
            Ctrl('y'),
        ],
    ),
    staged(
        "vivid",
        |now| (now.stage.backdrop, now.stage.strength) = (Backdrop::Cover, 100),
        &[FULL],
    ),
    staged("picture", |now| picture(now, 0), &[FULL]),
    staged("picture-soft", |now| picture(now, 60), &[FULL, Wait(1.0)]),
    staged(
        "settings-picture",
        |now| picture(now, 60),
        &[Ctrl(','), Ctrl('f'), Type("backdrop")],
    ),
    staged("soft", |now| now.stage.backdrop = Backdrop::Cover, &[FULL]),
    staged(
        "black",
        |now| (now.stage.scene, now.stage.backdrop) = (Scenery::Records, Backdrop::Black),
        &[FULL],
    ),
    staged("snow", |now| now.stage.season = Season::Snow, &[]),
    staged("petals", |now| now.stage.season = Season::Petals, &[FULL]),
    staged(
        "leaves",
        |now| (now.stage.season, now.stage.scene) = (Season::Leaves, Scenery::Records),
        &[FULL],
    ),
    staged(
        "fireflies",
        |now| (now.stage.season, now.stage.scene) = (Season::Fireflies, Scenery::Words),
        &[FULL],
    ),
    staged(
        "stages",
        |_| {},
        &[FULL, Click(&["page stages", "playing more"])],
    ),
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
    scene("discover", State::Playing, &[Ctrl('4')]),
    scene(
        "discover-charts",
        State::Playing,
        &[Ctrl('4'), Step::Reach("charts country")],
    ),
    scene(
        "discover-country",
        State::Playing,
        &[
            Ctrl('4'),
            Step::Reach("charts country"),
            Click(&["charts country"]),
        ],
    ),
    scene("discover-end", State::Playing, &[Ctrl('4'), Wheel(4000.0)]),
    scene("discover-loading", State::Loading, &[Ctrl('4')]),
    scene("discover-offline", State::Offline, &[Ctrl('4')]),
    scene(
        "discover-mood",
        State::Playing,
        &[Ctrl('4'), Click(&["mood mood0"])],
    ),
    scene(
        "discover-albums",
        State::Playing,
        &[Ctrl('4'), Click(&["New albums and singles all"])],
    ),
    scene(
        "discover-videos",
        State::Playing,
        &[
            Ctrl('4'),
            Step::Reach("New videos all"),
            Click(&["New videos all"]),
        ],
    ),
    scene(
        "podcasts",
        State::Playing,
        &[
            Ctrl('k'),
            Type("glass"),
            Click(&["search kinds/6", "search kinds/5"]),
            Wait(1.0),
        ],
    ),
    scene(
        "podcast",
        State::Following,
        &[Step::Reach(PODCAST), Click(&[PODCAST])],
    ),
    scene(
        "podcast-episode",
        State::Following,
        &[
            Step::Reach(PODCAST),
            Click(&[PODCAST]),
            Step::Reach("episode 0 episode0/about"),
            Click(&["episode 0 episode0/about"]),
        ],
    ),
    scene("home-follows", State::Following, &[]),
    scene(
        "following",
        State::Following,
        &[Ctrl('3'), MORE, Click(&["following"])],
    ),
    scene(
        "following-nobody",
        State::Playing,
        &[Ctrl('3'), MORE, Click(&["following"])],
    ),
    Scene {
        name: "home-lifted",
        state: State::Playing,
        set: |settings| settings.finds.lift = true,
        steps: &[Over("home Pinned Playlist"), Wait(0.6)],
    },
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
    scene(
        "inside",
        State::Playing,
        &[
            LIBRARY,
            ALBUMS,
            Step::Reach("albums Album album3"),
            Menu("albums Album album3"),
            INSIDE,
        ],
    ),
    scene(
        "inside-edge",
        State::Playing,
        &[
            LIBRARY,
            ALBUMS,
            Step::Reach("albums Album album1"),
            Menu("albums Album album1"),
            INSIDE,
        ],
    ),
    scene(
        "inside-long",
        State::Playing,
        &[
            Step::Reach("home Mixes OnlinePlaylist mix3"),
            Menu("home Mixes OnlinePlaylist mix3"),
            INSIDE,
        ],
    ),
    scene(
        "inside-waiting",
        State::Playing,
        &[
            LIBRARY,
            ALBUMS,
            Wheel(9000.0),
            Step::Reach("albums Album album22"),
            Menu("albums Album album22"),
            INSIDE,
        ],
    ),
    scene(
        "inside-failed",
        State::Offline,
        &[
            LIBRARY,
            ALBUMS,
            Step::Reach("albums Album album2"),
            Menu("albums Album album2"),
            INSIDE,
        ],
    ),
    scene(
        "inside-offered",
        State::Playing,
        &[
            LIBRARY,
            ALBUMS,
            Step::Reach("albums Album album2"),
            Over("albums Album album2"),
            Wait(0.6),
        ],
    ),
    scene("filed", State::Filed, &[Ctrl('3'), RAIL]),
    scene("folder-menu", State::Filed, &[Ctrl('3'), Menu("folder 1")]),
    scene(
        "folder-group-menu",
        State::Filed,
        &[
            Ctrl('3'),
            Step::Reach("list Playlist playlist4"),
            Menu("list Playlist playlist4"),
        ],
    ),
    scene(
        "folder-pick",
        State::Filed,
        &[
            Ctrl('3'),
            Step::Reach("list Playlist playlist4"),
            Menu("list Playlist playlist4"),
            Step::Reach("menu folder"),
            Click(&["menu folder"]),
        ],
    ),
    scene(
        "folder-name",
        State::Filed,
        &[Ctrl('3'), Menu("folder 1"), Click(&["menu rename folder"])],
    ),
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
        "columns-menu",
        State::Playing,
        &[
            Ctrl('3'),
            Click(&["library tabs/1"]),
            Click(&["columns", "sort list"]),
        ],
    ),
    Scene {
        name: "columns",
        state: State::Playing,
        set: |settings| {
            let some = [Column::Year, Column::Genre, Column::Plays, Column::Heard];
            settings.apply(columns("Liked", &some));
        },
        steps: &[
            Ctrl('3'),
            Click(&["library tabs/1"]),
            Click(&["column 5", "find in list"]),
        ],
    },
    Scene {
        name: "columns-all",
        state: State::Playing,
        set: |settings| settings.apply(columns("Liked", &Column::ALL)),
        steps: &[Ctrl('3'), Click(&["library tabs/1"])],
    },
    scene(
        "genres",
        State::Files,
        &[Ctrl('3'), Click(&["library tabs/4"])],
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
        "sound-menu",
        State::Tuned,
        &[
            Menu("player"),
            Step::Reach("menu sound"),
            Click(&["menu sound"]),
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
        "rules-end",
        State::Playing,
        &[
            Ctrl('3'),
            Click(&["library more", "list more"]),
            Click(&["menu smart"]),
            Step::Reach("rule PlaysLeast"),
        ],
    ),
    Scene {
        name: "playing-stars",
        state: State::Playing,
        set: |settings| settings.desk.stars = true,
        steps: &[FULL, Click(&["page stars"])],
    },
    Scene {
        name: "explicit",
        state: State::Playing,
        set: |settings| settings.desk.mark_explicit = true,
        steps: &[Ctrl('3'), Click(&["library tabs/1"]), Ctrl('l')],
    },
    scene(
        "unwanted",
        State::Playing,
        &[
            SETTINGS,
            Step::Reach("show unwanted"),
            Click(&["show unwanted"]),
        ],
    ),
    scene(
        "earlier",
        State::Playing,
        &[
            SETTINGS,
            Step::Reach("show earlier"),
            Click(&["show earlier"]),
        ],
    ),
    Scene {
        name: "usual",
        state: State::Playing,
        set: |settings| settings.compact = true,
        steps: &[
            SETTINGS,
            Step::Reach("usual settings"),
            Click(&["usual settings"]),
        ],
    },
    scene(
        "proxy",
        State::Playing,
        &[
            SETTINGS,
            Step::Reach("change proxy"),
            Click(&["change proxy"]),
            Type("socks5://10.0.0.2"),
        ],
    ),
    scene(
        "sleep-other",
        State::Playing,
        &[
            FULL,
            Click(&["playing more"]),
            Step::Reach("menu sleep"),
            Click(&["menu sleep"]),
            Click(&["sleep other"]),
            Type("23:30"),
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
        &[
            LIBRARY,
            MORE,
            Step::Reach("menu Local"),
            Click(&["menu Local"]),
        ],
    ),
    scene(
        "files-reading",
        State::FilesReading,
        &[
            LIBRARY,
            MORE,
            Step::Reach("menu Local"),
            Click(&["menu Local"]),
        ],
    ),
    scene(
        "files-folders",
        State::Files,
        &[
            LIBRARY,
            MORE,
            Step::Reach("menu Local"),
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
            Step::Reach("menu Local"),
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
            Step::Reach("menu Local"),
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
            Step::Reach("menu Local"),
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
        &[
            LIBRARY,
            MORE,
            Step::Reach("menu Local"),
            Click(&["menu Local"]),
            Step::Reach(GONE),
            Menu(GONE),
        ],
    ),
    scene(
        "server",
        State::Server,
        &[
            LIBRARY,
            MORE,
            Step::Reach("menu Subsonic"),
            Click(&["menu Subsonic"]),
        ],
    ),
    scene(
        "server-albums",
        State::Server,
        &[
            LIBRARY,
            MORE,
            Step::Reach("menu Subsonic"),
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
            Step::Reach("menu Subsonic"),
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
            Step::Reach("menu Subsonic"),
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
            Step::Reach("menu Subsonic"),
            Click(&["menu Subsonic"]),
            Click(&["source more"]),
        ],
    ),
    scene(
        "server-loading",
        State::ServerLoading,
        &[
            LIBRARY,
            MORE,
            Step::Reach("menu Subsonic"),
            Click(&["menu Subsonic"]),
        ],
    ),
    scene(
        "server-absent",
        State::ServerAbsent,
        &[
            LIBRARY,
            MORE,
            Step::Reach("menu Subsonic"),
            Click(&["menu Subsonic"]),
        ],
    ),
    scene(
        "cider",
        State::Cider,
        &[
            LIBRARY,
            MORE,
            Step::Reach("menu AppleMusic"),
            Click(&["menu AppleMusic"]),
        ],
    ),
    scene(
        "cider-absent",
        State::CiderAbsent,
        &[
            LIBRARY,
            MORE,
            Step::Reach("menu AppleMusic"),
            Click(&["menu AppleMusic"]),
        ],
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
    scene("own-colours", State::OwnColours, &[]),
    scene("own-colours-page", State::OwnColours, &[FULL]),
    Scene {
        name: "any-colour",
        state: State::Playing,
        set: |settings| {
            settings.colour = Colour::Own(0x3a_7bd5);
            for colour in [0x7a_2f3b, 0xe0_a458, 0x2f_6b4f, 0x63_3fdb, 0x3a_7bd5] {
                settings.stage.apply(Staged::Recent(colour));
            }
        },
        steps: &[Ctrl(','), Click(&["colour any"])],
    },
    staged(
        "glow",
        |now| (now.stage.glow, now.stage.lively_wave) = (true, true),
        &[FULL],
    ),
    staged("bold", |now| now.stage.bold_text = true, &[]),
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
    Scene {
        name: "artist-videos",
        state: State::Playing,
        set: |settings| settings.finds.plays = true,
        steps: &[
            Ctrl('3'),
            Click(&["library tabs/3"]),
            Click(&["artists Artist"]),
            Step::Reach("Videos strip"),
        ],
    },
    scene(
        "artist-about",
        State::Playing,
        &[
            Ctrl('3'),
            Click(&["library tabs/3"]),
            Click(&["artists Artist"]),
            Step::Reach("about"),
        ],
    ),
    scene(
        "artist-about-all",
        State::Playing,
        &[
            Ctrl('3'),
            Click(&["library tabs/3"]),
            Click(&["artists Artist"]),
            Step::Reach("about"),
            Click(&["about"]),
        ],
    ),
    Scene {
        name: "album-plays",
        state: State::Playing,
        set: |settings| settings.finds.plays = true,
        steps: &[
            Ctrl('3'),
            Click(&["library tabs/2"]),
            Click(&["albums Album"]),
        ],
    },
    scene(
        "album-about",
        State::Playing,
        &[
            Ctrl('3'),
            Click(&["library tabs/2"]),
            Click(&["albums Album"]),
            Step::Reach("about"),
        ],
    ),
    Scene {
        name: "lyrics-by-letter",
        state: State::WordByWord,
        set: BY_LETTER,
        steps: &[Ctrl('y')],
    },
    Scene {
        name: "lyrics-by-letter-full",
        state: State::WordByWord,
        set: BY_LETTER,
        steps: &[FULL, Ctrl('y')],
    },
    Scene {
        name: "lyrics-by-letter-poster",
        state: State::WordByWord,
        set: |settings| {
            BY_LETTER(settings);
            settings.lyrics_poster = true;
            settings.finds.looks.centred = true;
        },
        steps: &[FULL, Ctrl('y')],
    },
    Scene {
        name: "lyrics-by-letter-voices",
        state: State::TwoVoices,
        set: |settings| {
            BY_LETTER(settings);
            settings.finds.looks.voices = true;
        },
        steps: &[Ctrl('y')],
    },
    Scene {
        name: "words-by-letter",
        state: State::WordByWord,
        set: |settings| {
            BY_LETTER(settings);
            settings.stage.scene = Scenery::Words;
        },
        steps: &[FULL],
    },
    scene("lyrics-by-word", State::WordByWord, &[Ctrl('y')]),
    scene("lyrics-by-word-full", State::WordByWord, &[FULL, Ctrl('y')]),
    Scene {
        name: "lyrics-alive",
        state: State::WordByWord,
        set: ALIVE,
        steps: &[Ctrl('y')],
    },
    Scene {
        name: "lyrics-alive-full",
        state: State::TwoVoices,
        set: ALIVE,
        steps: &[FULL, Ctrl('y')],
    },
    scene("lyrics-silenced", State::Silenced, &[Ctrl('y')]),
    Scene {
        name: "lyrics-letters",
        state: State::OtherLetters,
        set: |settings| settings.finds.looks.latin = true,
        steps: &[Ctrl('y')],
    },
    Scene {
        name: "lyrics-looks",
        state: State::WordByWord,
        set: |settings| {
            let looks = &mut settings.finds.looks;
            (looks.centred, looks.fade, looks.times) = (true, true, true);
            looks.space = LineSpace::Wide;
        },
        steps: &[Ctrl('y'), Over("lyric 7")],
    },
    Scene {
        name: "lyrics-voices",
        state: State::TwoVoices,
        set: |settings| settings.finds.looks.voices = true,
        steps: &[Ctrl('y')],
    },
    Scene {
        name: "lyrics-voices-looks",
        state: State::TwoVoices,
        set: |settings| {
            settings.lyrics_poster = true;
            let looks = &mut settings.finds.looks;
            (looks.voices, looks.centred, looks.fade) = (true, true, true);
        },
        steps: &[Ctrl('y')],
    },
    Scene {
        name: "lyrics-poster-by-word",
        state: State::WordByWord,
        set: |settings| {
            settings.lyrics_poster = true;
            settings.finds.looks.centred = true;
        },
        steps: &[FULL, Ctrl('y')],
    },
    scene("lyrics-line", State::Playing, &[Ctrl('y'), Menu("lyric 8")]),
    scene(
        "lyrics-marked",
        State::Playing,
        &[
            Ctrl('y'),
            Menu("lyric 7"),
            Click(&["line mark"]),
            Menu("lyric 8"),
            Click(&["line mark"]),
        ],
    ),
    scene(
        "lyrics-others",
        State::Playing,
        &[
            FULL,
            SONG,
            Step::Reach("menu lyrics"),
            Click(&["menu lyrics"]),
            Click(&["words others"]),
        ],
    ),
    scene(
        "lyrics-others-last",
        State::Playing,
        &[
            FULL,
            SONG,
            Step::Reach("menu lyrics"),
            Click(&["menu lyrics"]),
            Click(&["words others"]),
            Click(&["other 1"]),
        ],
    ),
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
    scene("sound", State::Playing, SOUND),
    Scene {
        name: "sound-shaped",
        state: State::Playing,
        set: shaped,
        steps: &[SETTINGS, REACH_SOUND, OPEN_SOUND, Over("tone 6")],
    },
    Scene {
        name: "sound-end",
        state: State::Mono,
        set: shaped,
        steps: &[SETTINGS, REACH_SOUND, OPEN_SOUND, Wheel(4000.0)],
    },
    scene("sound-afar", State::Cider, SOUND),
    Scene {
        name: "sound-told",
        state: State::Playing,
        set: shaped,
        steps: &[FULL],
    },
    Scene {
        name: "sound-save",
        state: State::Playing,
        set: |settings| settings.apply(tone([2, 5, 9, 4, 0, -3, -6, 0, 5, 9])),
        steps: &[
            SETTINGS,
            REACH_SOUND,
            OPEN_SOUND,
            Step::Reach("tone save"),
            Click(&["tone save"]),
            Type("Kitchen"),
        ],
    },
    large("sound-large", SOUND),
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
    scene(
        "settings-desktop",
        State::Playing,
        &[Ctrl(','), Step::Reach("settings keys")],
    ),
    scene("fonts", State::Playing, &[Ctrl(','), FONTS]),
    scene(
        "fonts-none",
        State::Playing,
        &[Ctrl(','), FONTS, Type("zz")],
    ),
    Scene {
        name: "closing",
        state: State::Playing,
        set: |settings| settings.desk.ask_closing = true,
        steps: &[Ctrl('q')],
    },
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
    scene(
        "keys-listening",
        State::Playing,
        &[Type("?"), Click(&["key next"])],
    ),
    scene(
        "keys-taken",
        State::Playing,
        &[Type("?"), Click(&["key next"]), Ctrl('l')],
    ),
    scene("undo", State::Undo, &[]),
    scene("notice", State::Notice, &[]),
    scene("offer", State::Offer, &[]),
    scene("folded", State::Playing, &[Wheel(600.0)]),
];

/// The key that shortcuts go with, as Rune tells it: Cmd on a Mac, which is the logo there.
pub(crate) const CTRL: Mods = Mods {
    cmd: true,
    ctrl: !cfg!(target_os = "macos"),
    logo: cfg!(target_os = "macos"),
    ..Mods::NONE
};
/// The window of a scene, before anybody touched it.
pub(crate) fn open(scene: &Scene) -> (App, Fake) {
    let mut now: Snapshot = snapshot(scene.state);
    let mut settings = (*now.settings).clone();
    (scene.set)(&mut settings);
    now.settings = settings.into();
    let fake = Fake::new(now);
    (App::new(Box::new(fake.clone()), Bell::default()), fake)
}

fn key(key: Key, mods: Mods) -> KeyEvent {
    KeyEvent { key, mods }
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

/// The name of a row of a pane where there is only room for the pane as a page.
fn in_a_page(name: &str) -> String {
    format!("page {name}")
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
            let (x, y) = place(runtime, &[name, &in_a_page(name)])?;
            runtime.pointer_move(x, y);
            runtime.secondary_down(x, y);
            runtime.secondary_up(x, y);
            runtime.pointer_leave();
        }
        Over(name) => {
            let (x, y) = place(runtime, &[name, &in_a_page(name)])?;
            runtime.pointer_move(x, y);
        }
        Ctrl(letter) => runtime.key(key(Key::Command(letter), CTRL)),
        Step::Press(Press::Tab) => runtime.key(key(Key::Tab, Mods::NONE)),
        Step::Press(Press::Full) => runtime.key(key(Key::Function(11), Mods::NONE)),
        Step::Press(Press::Actions) => {
            let mut key = key(Key::Command('p'), CTRL);
            key.mods.shift = true;
            runtime.key(key);
        }
        Fill => {
            runtime.key(key(Key::Text("f".into()), Mods::NONE));
            runtime.set_full_screen(true);
        }
        Type(text) => {
            for letter in text.chars() {
                runtime.key(key(Key::Text(letter.to_string()), Mods::NONE));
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
    // The panes have arrived after 0.6, and in the frame after that nothing glides.
    Ok(0.7)
}
