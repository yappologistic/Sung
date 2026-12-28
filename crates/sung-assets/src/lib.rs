//! Everything embedded in the binary: icons and the interface font.
//!
//! Icons are Lucide 1.87.0 (ISC, text beside the files), with lines of 1.5 instead of 2. Each comes
//! at three optical sizes, because the lines of one drawing are too thin small and too heavy large.
//! What is on, and what moves the song, is filled. `icons/README.md` says how each was made. The
//! font is Google Sans Flex (SIL Open Font License 1.1, text beside the file).

use rune::Icon;

/// One symbol at its three optical sizes.
#[derive(Debug)]
pub struct Glyph {
    /// Drawn for 20 points and below.
    pub small: Icon,
    /// Drawn for 24 points.
    pub regular: Icon,
    /// Drawn for 32 points and above.
    pub large: Icon,
}

impl Glyph {
    /// The drawing to use at `size` points.
    pub fn at(&'static self, size: f32) -> &'static Icon {
        if size <= 20.0 {
            &self.small
        } else if size < 32.0 {
            &self.regular
        } else {
            &self.large
        }
    }
}

/// Google Sans Flex, variable, with every glyph and the axes that something here is set along:
/// optical size, weight, width, slant and roundness. Its grade, which nothing asks for, is left
/// out, and with it 1.8 of 4.2 MB. It was cut at its default of 0 with fontTools, which leaves the
/// outlines at every other place as they are to the last bit.
pub const FONT: &[u8] = &FONT_FILE;
/// Its bytes. A `static` is in the binary once. A constant may be there once for each place that
/// names it.
static FONT_FILE: [u8; include_bytes!("../fonts/GoogleSansFlex.ttf").len()] =
    *include_bytes!("../fonts/GoogleSansFlex.ttf");
/// The family name [`FONT`] registers.
pub const FONT_FAMILY: &str = "Google Sans Flex";

/// The sign of Sung for the tray of Windows and the menu bar of macOS, in every size those want.
/// Only how dense it is counts, for they paint it. It is `packaging/*-symbolic.svg`, drawn by
/// resvg.
#[cfg(not(target_os = "linux"))]
pub static SIGN: [&[u8]; 7] = [
    include_bytes!("../tray/16.png"),
    include_bytes!("../tray/20.png"),
    include_bytes!("../tray/24.png"),
    include_bytes!("../tray/28.png"),
    include_bytes!("../tray/32.png"),
    include_bytes!("../tray/40.png"),
    include_bytes!("../tray/48.png"),
];

macro_rules! glyphs {
    ($($(#[$doc:meta])* $name:ident = $file:literal),+ $(,)?) => {
        $($(#[$doc])* pub static $name: Glyph = Glyph {
            small: Icon::svg(concat!($file, "-20"), include_str!(concat!("../icons/", $file, "_20.svg"))),
            regular: Icon::svg($file, include_str!(concat!("../icons/", $file, ".svg"))),
            large: Icon::svg(concat!($file, "-40"), include_str!(concat!("../icons/", $file, "_40.svg"))),
        };)+

        /// Every glyph, for the test that draws them all.
        pub static ALL: &[(&str, &Glyph)] = &[$((stringify!($name), &$name)),+];
    };
}

glyphs! {
    /// Go back.
    BACK = "back",
    /// Chosen, or done.
    CHECK = "check",
    /// Leads somewhere.
    CHEVRON = "chevron",
    /// Opens downwards.
    CHEVRON_DOWN = "chevron_down",
    /// Close.
    CLOSE = "close",
    /// A record without a cover.
    DISC = "disc",
    /// Give another name.
    EDIT = "edit",
    /// Open the full player.
    EXPAND = "expand",
    /// Have the window fill the screen.
    FILL = "fill",
    /// Local files.
    FOLDER = "folder",
    /// Take hold of a row.
    GRIP = "grip",
    /// Liked.
    HEART = "heart",
    /// Like.
    HEART_OUTLINE = "heart_outline",
    /// Not seen by anybody: an eye crossed out.
    HIDDEN = "hidden",
    /// Recently played.
    HISTORY = "history",
    /// Home, selected.
    HOME = "home",
    /// Home.
    HOME_OUTLINE = "home_outline",
    /// Library, selected.
    LIBRARY = "library",
    /// Library.
    LIBRARY_OUTLINE = "library_outline",
    /// Look into something without going there.
    LOOK = "look",
    /// Lyrics.
    LYRICS = "lyrics",
    /// Open the navigation.
    MENU = "menu",
    /// Close the navigation.
    MENU_OPEN = "menu_open",
    /// Mini player.
    MINI = "mini",
    /// More actions.
    MORE = "more",
    /// Muted.
    MUTE = "mute",
    /// Next song.
    NEXT = "next",
    /// Pause.
    PAUSE = "pause",
    /// An artist.
    PERSON = "person",
    /// Pinned.
    PIN = "pin",
    /// Pin.
    PIN_OUTLINE = "pin_outline",
    /// Play.
    PLAY = "play",
    /// Play after this one.
    PLAY_NEXT = "play_next",
    /// Add.
    PLUS = "plus",
    /// Take away, or make smaller.
    MINUS = "minus",
    /// Previous song.
    PREVIOUS = "previous",
    /// Queue.
    QUEUE = "queue",
    /// Radio.
    RADIO = "radio",
    /// Try again.
    REFRESH = "refresh",
    /// Remove.
    REMOVE = "remove",
    /// Repeat all.
    REPEAT = "repeat",
    /// Repeat one.
    REPEAT_ONE = "repeat_one",
    /// Search.
    SEARCH = "search",
    /// Settings.
    SETTINGS = "settings",
    /// Shuffle.
    SHUFFLE = "shuffle",
    /// Sort.
    SORT = "sort",
    /// Audio output.
    SPEAKER = "speaker",
    /// Playback speed.
    SPEED = "speed",
    /// Delete.
    TRASH = "trash",
    /// Finer settings.
    TUNE = "tune",
    /// Sound, seen.
    BARS = "bars",
    /// Clean up.
    BRUSH = "brush",
    /// Statistics.
    CHART = "chart",
    /// Add a file.
    FILE = "file",
    /// A cover that moves.
    FILM = "film",
    /// Shown as covers.
    GRID = "grid",
    /// What there is to know.
    INFO = "info",
    /// An address.
    LINK = "link",
    /// Sleep.
    MOON = "moon",
    /// Without its picture.
    NO_PICTURE = "no_picture",
    /// A cover.
    PICTURE = "picture",
    /// The time of the year.
    CALENDAR = "calendar",
    /// Shown as a list.
    ROWS = "rows",
    /// How the now playing page is set up.
    STAGE = "stage",
    /// Give the screen back.
    UNFILL = "unfill",
    /// Stars.
    STAR = "star",
    /// Timing.
    TIMER = "timer",
    /// As it was before.
    UNDO = "undo",
    /// What is kept.
    HARD_DRIVE = "hard_drive",
    /// How it looks.
    PALETTE = "palette",
    /// Where music comes from.
    SOURCES = "sources",
    /// Discover, selected.
    DISCOVER = "discover",
    /// Discover.
    DISCOVER_OUTLINE = "discover_outline",
    /// Up in a chart.
    RISING = "rising",
    /// Down in a chart.
    FALLING = "falling",
    /// Copies something.
    COPY = "copy",
    /// A podcast.
    PODCAST = "podcast",
    /// Volume.
    VOLUME = "volume",
    /// The place Sung has in the desktop.
    DESKTOP = "desktop",
    /// A folder that shows what is in it.
    FOLDER_OPEN = "folder_open",
    /// A new folder.
    FOLDER_PLUS = "folder_plus",
    /// What a table shows.
    COLUMNS = "columns",
    /// Not to be played by itself.
    NOT_FOR_ME = "not_for_me",
    /// A star that is given.
    STAR_FULL = "star_full",
}
