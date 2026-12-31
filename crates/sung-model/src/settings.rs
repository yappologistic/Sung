//! What a person can choose, and the change that chooses it.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sung_language::Language;

use crate::{Colour, Columns, Desk, DeskChoice, Find, Finds, Shape, Shaping, Staged, Staging};

/// Light or dark.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    /// Whatever the desktop uses.
    #[default]
    System,
    /// Always light.
    Light,
    /// Always dark.
    Dark,
}

/// How much sound data to fetch from the online catalogue.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    /// The best there is.
    #[default]
    Best,
    /// Around 64 kbit/s, for a slow or a metered connection.
    Saver,
}

/// What to ask the person's own server for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ServerQuality {
    /// The file as it is.
    #[default]
    Original,
    /// MP3 with 320 kbit/s.
    High,
    /// MP3 with 192 kbit/s.
    Medium,
    /// MP3 with 128 kbit/s.
    Low,
}

/// What Sung shows when it starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StartPage {
    /// Home.
    #[default]
    Home,
    /// The person's own files.
    Files,
    /// The music server.
    Server,
    /// The liked songs.
    Liked,
}

/// What the songs of a list are sorted by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SortBy {
    /// The order the list has by itself.
    #[default]
    Own,
    /// The title.
    Title,
    /// The artist, and then the album.
    Artist,
    /// The album, and then its order in the list.
    Album,
    /// How long it is.
    Length,
    /// When it came out.
    Year,
    /// What kind of music it is.
    Genre,
    /// When it came into the library.
    Added,
    /// How often it was played.
    Plays,
    /// When it was heard last.
    Heard,
    /// How many stars it was given.
    Stars,
    /// Where it comes from.
    Source,
}

impl SortBy {
    /// Whether it is about something the songs do not say. See [`Table`](crate::Table).
    pub fn needs_table(self) -> bool {
        matches!(
            self,
            Self::Year | Self::Genre | Self::Added | Self::Plays | Self::Heard | Self::Stars
        )
    }

    /// Whether the most or the latest comes first, because that is what is looked for.
    pub fn falls(self) -> bool {
        matches!(self, Self::Added | Self::Plays | Self::Heard | Self::Stars)
    }
}

/// The order a list is shown in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sort {
    /// Sorted by what.
    pub by: SortBy,
    /// The other way round.
    pub down: bool,
}

impl Sort {
    /// Whether it is the order the list has by itself.
    #[expect(clippy::trivially_copy_pass_by_ref, reason = "serde asks so")]
    fn is_own(&self) -> bool {
        *self == Self::default()
    }
}

/// How one list or page is laid out. What is as it is by itself is left out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    /// Covers beside each other in place of rows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grid: Option<bool>,
    /// The order of its songs.
    #[serde(skip_serializing_if = "Sort::is_own")]
    pub sort: Sort,
    /// The columns of its songs in a wide window.
    #[serde(skip_serializing_if = "Columns::is_usual")]
    pub columns: Columns,
}

/// Everything a person can choose.
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent switches, each one row in Settings"
)]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// About Discover, podcasts, followed artists and words.
    pub finds: Finds,
    /// What the interface speaks. A language this version does not know is that of the system.
    pub language: Language,
    /// The font of the interface, by the name of its family. `None` is Sung's own. One that is not
    /// installed is kept, and Sung's own takes its place meanwhile.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<Arc<str>>,
    /// Light or dark.
    pub appearance: Appearance,
    /// How much of a glass there is to the glass, in percent: 0 is a solid surface, 100 the
    /// clearest there is. What stands on it can be read at every value.
    pub glass: u8,
    /// How much of what is behind the window shows through it, in percent, up to
    /// [`Settings::CLEAREST`]. 0 is a solid window.
    pub transparency: u8,
    /// Replace movement with fades, on top of what the desktop asks for.
    pub reduce_motion: bool,
    /// Stronger separation between colours.
    pub high_contrast: bool,
    /// How large the interface is drawn, in percent: one of [`Settings::SIZES`]. `None` follows
    /// the size of text the desktop asks for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interface_size: Option<u8>,
    /// Where the colour of buttons and bars comes from.
    pub colour: Colour,
    /// Less space between rows.
    pub compact: bool,
    /// How single lists and pages are laid out, by a name the interface gives them. At most
    /// [`Settings::LAYOUTS`].
    pub layouts: Arc<BTreeMap<Arc<str>, Layout>>,
    /// How wide the pane of the queue and the words is, in points: 320 to 640, or 0 for as wide as
    /// it is by itself. A window without room for that shows it narrower.
    pub side_width: u16,
    /// What to show at the start.
    pub start: StartPage,
    /// The titles of Home's shelves in the order the person put them. See
    /// [`Settings::arranged`]. At most [`Settings::SHELVES`].
    pub home_order: Arc<[Arc<str>]>,
    /// The titles of the shelves of Home that are hidden. At most as many.
    pub home_hidden: Arc<[Arc<str>]>,
    /// Let covers move that can.
    pub moving_covers: bool,
    /// Show the cover of the album in place of a picture out of a music video.
    pub album_covers: bool,
    /// Show the sound around the cover on the page of what plays, and the cover cut to a shape.
    pub visualiser: bool,
    /// Say what plays in a notification of the desktop when the song changes.
    pub notifications: bool,
    /// Keep playing similar songs when the queue ends.
    pub autoplay: bool,
    /// How much sound data to fetch.
    pub quality: Quality,
    /// Play every song about equally loud.
    pub even_loudness: bool,
    /// How fast songs play, in percent: 50 to 200, in steps of 5.
    pub speed: u16,
    /// Keep the pitch when the speed is not 100. Off, faster is also higher, like a record.
    pub keep_pitch: bool,
    /// For how many seconds one song fades into the next: 0 to 12. Songs of one album, and songs
    /// that were added by themselves, follow without a gap instead.
    pub crossfade: u8,
    /// How it all sounds.
    pub sound: Shaping,
    /// Fade out before the sleep timer ends the music.
    pub sleep_fade: bool,
    /// Go on where a recording of 20 minutes or more was left.
    pub resume_long: bool,
    /// Pause when the output in use goes away, headphones pulled out included.
    pub pause_on_disconnect: bool,
    /// How far one press of a key or one notch of the wheel moves the volume, in percent: 1 to 10.
    pub volume_step: u8,
    /// How much disk songs that were played may take, in megabytes: 0 to keep none, or 512, 1024,
    /// 4096 or 16384. Those not heard for the longest time go first.
    pub kept_songs: u32,
    /// Ask lrclib.net for words the other sources do not have.
    pub online_lyrics: bool,
    /// How large the words are, 20 to 32.
    pub lyrics_size: u8,
    /// Leave out lines that were sung.
    pub lyrics_hide_sung: bool,
    /// Set the line that is sung like a poster.
    pub lyrics_poster: bool,
    /// What to ask the person's own server for.
    pub server_quality: ServerQuality,
    /// Tell the server what is played, for its own counts and its "now playing".
    pub server_reports: bool,
    /// Look at the music folders again by itself when something in them changes.
    pub watch_folders: bool,
    /// The output to play through. `None` follows the system.
    pub output: Option<Arc<str>>,
    /// Whether the first steps were gone through or passed over. Only `false` where Sung was never
    /// used before.
    pub welcomed: bool,
    /// About the desktop, the library and the keyboard.
    pub desk: Desk,
    /// How the page of what plays is set up, and what else there is to look at.
    pub stage: Staging,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            finds: Finds::default(),
            language: Language::System,
            font: None,
            appearance: Appearance::System,
            glass: 50,
            transparency: 0,
            reduce_motion: false,
            high_contrast: false,
            interface_size: None,
            colour: Colour::Plain,
            compact: false,
            layouts: Arc::default(),
            side_width: 0,
            start: StartPage::Home,
            home_order: Arc::default(),
            home_hidden: Arc::default(),
            moving_covers: true,
            album_covers: true,
            visualiser: false,
            notifications: false,
            autoplay: true,
            quality: Quality::Best,
            even_loudness: true,
            speed: 100,
            keep_pitch: true,
            crossfade: 0,
            sound: Shaping::default(),
            sleep_fade: true,
            resume_long: true,
            pause_on_disconnect: false,
            volume_step: 5,
            kept_songs: 1024,
            online_lyrics: true,
            lyrics_size: 25,
            lyrics_hide_sung: false,
            lyrics_poster: false,
            server_quality: ServerQuality::Original,
            server_reports: true,
            watch_folders: true,
            output: None,
            welcomed: true,
            desk: Desk::default(),
            stage: Staging::default(),
        }
    }
}

/// One choice being made. Sending the one that changed, not all of them, means two changes made
/// at once cannot undo each other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Setting {
    /// See [`Settings::finds`].
    Finds(Find),
    /// See [`Settings::language`].
    Language(Language),
    /// See [`Settings::font`].
    Font(Option<Arc<str>>),
    /// See [`Settings::appearance`].
    Appearance(Appearance),
    /// See [`Settings::glass`]. More than 100 is 100.
    Glass(u8),
    /// See [`Settings::transparency`].
    Transparency(u8),
    /// See [`Settings::reduce_motion`].
    ReduceMotion(bool),
    /// See [`Settings::high_contrast`].
    HighContrast(bool),
    /// See [`Settings::interface_size`]. Rounded to one of its values.
    InterfaceSize(Option<u8>),
    /// See [`Settings::colour`].
    Colour(Colour),
    /// See [`Settings::compact`].
    Compact(bool),
    /// Lays out one list or page. See [`Settings::layouts`].
    Layout(Arc<str>, Layout),
    /// See [`Settings::side_width`]. Kept within its limits.
    SideWidth(u16),
    /// See [`Settings::start`].
    Start(StartPage),
    /// Puts the shelves of Home in this order: the titles of all that are there, those that are
    /// hidden too. Shelves that are not there today keep their place in what is remembered, after
    /// these.
    HomeOrder(Vec<Arc<str>>),
    /// Hides the shelf of Home with this title, or shows it again.
    HomeHidden(Arc<str>, bool),
    /// Gives Home the order it has by itself, with every shelf.
    HomeReset,
    /// See [`Settings::moving_covers`].
    MovingCovers(bool),
    /// See [`Settings::album_covers`].
    AlbumCovers(bool),
    /// See [`Settings::visualiser`].
    Visualiser(bool),
    /// See [`Settings::notifications`].
    Notifications(bool),
    /// See [`Settings::autoplay`].
    Autoplay(bool),
    /// See [`Settings::quality`].
    Quality(Quality),
    /// See [`Settings::even_loudness`].
    EvenLoudness(bool),
    /// See [`Settings::speed`]. Rounded to a step and kept within its limits.
    Speed(u16),
    /// See [`Settings::keep_pitch`].
    KeepPitch(bool),
    /// See [`Settings::crossfade`]. More than 12 is 12.
    Crossfade(u8),
    /// See [`Settings::sound`].
    Sound(Shape),
    /// See [`Settings::sleep_fade`].
    SleepFade(bool),
    /// See [`Settings::resume_long`].
    ResumeLong(bool),
    /// See [`Settings::pause_on_disconnect`].
    PauseOnDisconnect(bool),
    /// See [`Settings::volume_step`]. Kept within its limits.
    VolumeStep(u8),
    /// See [`Settings::kept_songs`]. Rounded to one of its values.
    KeptSongs(u32),
    /// See [`Settings::online_lyrics`].
    OnlineLyrics(bool),
    /// See [`Settings::lyrics_size`]. Kept within its limits.
    LyricsSize(u8),
    /// See [`Settings::lyrics_hide_sung`].
    LyricsHideSung(bool),
    /// See [`Settings::lyrics_poster`].
    LyricsPoster(bool),
    /// See [`Settings::server_quality`].
    ServerQuality(ServerQuality),
    /// See [`Settings::server_reports`].
    ServerReports(bool),
    /// See [`Settings::watch_folders`].
    WatchFolders(bool),
    /// See [`Settings::output`].
    Output(Option<Arc<str>>),
    /// See [`Settings::welcomed`].
    Welcomed(bool),
    /// See [`Settings::desk`].
    Desk(DeskChoice),
    /// See [`Settings::stage`].
    Stage(Staged),
}

impl Settings {
    /// The most of [`Settings::transparency`]. Titles can be read up to here on a white desktop in
    /// a dark window and on a black one in a light window.
    pub const CLEAREST: u8 = 50;

    /// Every option as it is where nobody has chosen anything, the keys included. What a person
    /// made or put in here, and what something would be lost with, stays: the way out of their
    /// network, and room for the songs that are kept. The first steps do not come again.
    #[must_use]
    pub fn usual(&self) -> Self {
        let usual = Self::default();
        Self {
            // With less room, songs would be deleted.
            kept_songs: self.kept_songs.max(usual.kept_songs),
            desk: Desk {
                proxy: self.desk.proxy.clone(),
                ..Desk::default()
            },
            // The curves with a name were made by hand.
            sound: Shaping {
                own: Arc::clone(&self.sound.own),
                ..Shaping::default()
            },
            ..usual
        }
    }

    /// The sizes the interface can be drawn at, in percent. The steps are those of a browser's
    /// zoom. The largest is as far as text has to grow (WCAG 2.2, 1.4.4).
    pub const SIZES: [u8; 7] = [90, 100, 110, 125, 150, 175, 200];
    /// The most lists and pages whose layout is remembered. The first by name goes when there is
    /// another.
    pub const LAYOUTS: usize = 64;
    /// The most shelves of Home that are remembered.
    pub const SHELVES: usize = 64;
    /// The least and the most of [`Settings::side_width`]. A row of the queue keeps half of its
    /// title at the one, and a line of words is no longer than it can be at the other.
    pub const SIDE: [u16; 2] = [320, 640];

    /// How a list or page is laid out.
    pub fn layout(&self, name: &str) -> Layout {
        self.layouts.get(name).copied().unwrap_or_default()
    }

    /// The order to show the shelves of Home in, given their titles: the place of each in what
    /// was given, and whether it is shown. Those the person never moved come last, as they were.
    pub fn arranged<'a>(&self, titles: impl IntoIterator<Item = &'a str>) -> Vec<(usize, bool)> {
        let known = |title: &str| {
            let place = self.home_order.iter().position(|other| **other == *title);
            place.unwrap_or(usize::MAX)
        };
        let is_hidden = |title: &str| self.home_hidden.iter().any(|other| **other == *title);
        let mut shelves: Vec<(usize, usize, bool)> = titles
            .into_iter()
            .enumerate()
            .map(|(at, title)| (known(title), at, !is_hidden(title)))
            .collect();
        shelves.sort_unstable();
        shelves
            .into_iter()
            .map(|(_, at, shown)| (at, shown))
            .collect()
    }

    /// Brings every number within its limits. `settings.toml` can be edited by hand.
    #[must_use]
    pub fn bounded(mut self) -> Self {
        self.finds = self.finds.bounded();
        self.font = self.font.as_deref().and_then(font_name);
        self.glass = self.glass.min(100);
        self.transparency = self.transparency.min(Self::CLEAREST);
        self.interface_size = self.interface_size.map(nearest_interface);
        self.side_width = side_width(self.side_width);
        self.speed = nearest_speed(self.speed);
        self.crossfade = self.crossfade.min(12);
        self.sound = self.sound.bounded();
        self.volume_step = self.volume_step.clamp(1, 10);
        self.kept_songs = nearest_size(self.kept_songs);
        self.lyrics_size = self.lyrics_size.clamp(20, 32);
        self.home_order = titles(&self.home_order);
        self.home_hidden = titles(&self.home_hidden);
        self.desk = self.desk.bounded();
        self.stage = self.stage.bounded();
        if self.layouts.len() > Self::LAYOUTS {
            let first = self.layouts.iter().take(Self::LAYOUTS);
            self.layouts = Arc::new(
                first
                    .map(|(name, layout)| (Arc::clone(name), *layout))
                    .collect(),
            );
        }
        self
    }

    /// Makes one choice.
    pub fn apply(&mut self, setting: Setting) {
        match setting {
            Setting::Finds(choice) => self.finds.apply(choice),
            Setting::Language(value) => self.language = value,
            Setting::Font(value) => self.font = value.as_deref().and_then(font_name),
            Setting::Appearance(value) => self.appearance = value,
            Setting::Glass(value) => self.glass = value.min(100),
            Setting::Transparency(value) => self.transparency = value.min(Self::CLEAREST),
            Setting::ReduceMotion(value) => self.reduce_motion = value,
            Setting::HighContrast(value) => self.high_contrast = value,
            Setting::InterfaceSize(value) => {
                self.interface_size = value.map(nearest_interface);
            }
            Setting::Colour(value) => self.colour = value,
            Setting::Compact(value) => self.compact = value,
            Setting::Layout(name, value) => self.lay_out(name, value),
            Setting::SideWidth(value) => self.side_width = side_width(value),
            Setting::Start(value) => self.start = value,
            Setting::HomeOrder(mut order) => {
                let others = self.home_order.iter().cloned();
                order.extend(others);
                self.home_order = titles(&order);
            }
            Setting::HomeHidden(title, value) => {
                let others = self.home_hidden.iter().filter(|other| **other != title);
                let hidden = value.then(|| Arc::clone(&title));
                let all: Vec<Arc<str>> = hidden.into_iter().chain(others.cloned()).collect();
                self.home_hidden = titles(&all);
            }
            Setting::HomeReset => {
                self.home_order = Arc::default();
                self.home_hidden = Arc::default();
            }
            Setting::MovingCovers(value) => self.moving_covers = value,
            Setting::AlbumCovers(value) => self.album_covers = value,
            Setting::Visualiser(value) => self.visualiser = value,
            Setting::Notifications(value) => self.notifications = value,
            Setting::Autoplay(value) => self.autoplay = value,
            Setting::Quality(value) => self.quality = value,
            Setting::EvenLoudness(value) => self.even_loudness = value,
            Setting::Speed(value) => self.speed = nearest_speed(value),
            Setting::KeepPitch(value) => self.keep_pitch = value,
            Setting::Crossfade(value) => self.crossfade = value.min(12),
            Setting::Sound(shape) => self.shape(shape),
            Setting::SleepFade(value) => self.sleep_fade = value,
            Setting::ResumeLong(value) => self.resume_long = value,
            Setting::PauseOnDisconnect(value) => self.pause_on_disconnect = value,
            Setting::VolumeStep(value) => self.volume_step = value.clamp(1, 10),
            Setting::KeptSongs(value) => self.kept_songs = nearest_size(value),
            Setting::OnlineLyrics(value) => self.online_lyrics = value,
            Setting::LyricsSize(value) => self.lyrics_size = value.clamp(20, 32),
            Setting::LyricsHideSung(value) => self.lyrics_hide_sung = value,
            Setting::LyricsPoster(value) => self.lyrics_poster = value,
            Setting::ServerQuality(value) => self.server_quality = value,
            Setting::ServerReports(value) => self.server_reports = value,
            Setting::WatchFolders(value) => self.watch_folders = value,
            Setting::Output(value) => self.output = value,
            Setting::Welcomed(value) => self.welcomed = value,
            Setting::Desk(choice) => self.desk.apply(choice),
            Setting::Stage(choice) => self.stage.apply(choice),
        }
    }

    fn lay_out(&mut self, name: Arc<str>, layout: Layout) {
        let layouts = Arc::make_mut(&mut self.layouts);
        if layout == Layout::default() {
            layouts.remove(&name);
            return;
        }
        if layouts.len() >= Self::LAYOUTS && !layouts.contains_key(&name) {
            layouts.pop_first();
        }
        layouts.insert(name, layout);
    }
}

/// The longest name of a font. Those there are have half of that at most.
const FONT_NAME: usize = 128;

/// The name of a family of fonts as it can be told to who draws the words, in quotes. Nothing for
/// what is no name.
fn font_name(name: &str) -> Option<Arc<str>> {
    let name = name.trim();
    let odd = |letter: char| letter.is_control() || matches!(letter, '"' | '\\');
    let is_name = !name.is_empty() && name.len() <= FONT_NAME && !name.contains(odd);
    is_name.then(|| name.into())
}

/// Each once, and no more than are remembered.
fn titles(all: &[Arc<str>]) -> Arc<[Arc<str>]> {
    let mut kept: Vec<Arc<str>> = Vec::new();
    for title in all {
        if kept.len() < Settings::SHELVES && !kept.contains(title) {
            kept.push(Arc::clone(title));
        }
    }
    kept.into()
}

/// The size of the interface that can be chosen next to this one.
fn nearest_interface(percent: u8) -> u8 {
    Settings::SIZES
        .into_iter()
        .min_by_key(|other| percent.abs_diff(*other))
        .unwrap_or(percent)
}

/// A width for the side pane within its limits, or 0.
fn side_width(width: u16) -> u16 {
    let [least, most] = Settings::SIDE;
    if width == 0 {
        0
    } else {
        width.clamp(least, most)
    }
}

/// The size that can be chosen next to this one, in megabytes.
fn nearest_size(size: u32) -> u32 {
    let sizes = [0, 512, 1024, 4096, 16_384];
    sizes
        .into_iter()
        .min_by_key(|other| size.abs_diff(*other))
        .unwrap_or_default()
}

/// The speed that can be chosen next to this one.
fn nearest_speed(percent: u16) -> u16 {
    (percent.clamp(50, 200) + 2) / 5 * 5
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(settings: &Settings, titles: &[&str]) -> String {
        let shown = settings.arranged(titles.iter().copied()).into_iter();
        shown
            .map(|(at, shown)| {
                if shown {
                    titles[at].to_owned()
                } else {
                    format!("({})", titles[at])
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The name stands in quotes in a list for the toolkit.
    #[test]
    fn a_font_is_a_name_and_nothing_else() {
        let mut settings = Settings::default();
        let mut choose = |name: &str| {
            settings.apply(Setting::Font(Some(name.into())));
            settings.font.as_deref().map(str::to_owned)
        };
        assert_eq!(choose(" DejaVu Sans ").as_deref(), Some("DejaVu Sans"));
        assert_eq!(choose("A, B's").as_deref(), Some("A, B's"));
        for odd in ["", "  ", "a\"b", "a\\b", "a\nb", &"a".repeat(200)] {
            assert_eq!(choose(odd), None, "{odd:?}");
        }
        let by_hand = Settings {
            font: Some("a\", serif".into()),
            ..Settings::default()
        };
        assert_eq!(by_hand.bounded().font, None);
    }

    #[test]
    fn home_keeps_the_order_and_what_is_hidden() {
        let mut settings = Settings::default();
        assert_eq!(order(&settings, &["a", "b", "c"]), "a b c");
        settings.apply(Setting::HomeOrder(["c", "a", "b"].map(Arc::from).to_vec()));
        settings.apply(Setting::HomeHidden("a".into(), true));
        // A shelf that is new comes last, and one that is missing today keeps its place.
        assert_eq!(order(&settings, &["new", "a", "b", "c"]), "c (a) b new");
        settings.apply(Setting::HomeOrder(["b", "a"].map(Arc::from).to_vec()));
        assert_eq!(order(&settings, &["a", "b", "c"]), "b (a) c");
        settings.apply(Setting::HomeHidden("a".into(), false));
        assert_eq!(order(&settings, &["a", "b", "c"]), "b a c");
        settings.apply(Setting::HomeReset);
        assert_eq!(order(&settings, &["a", "b", "c"]), "a b c");
    }

    /// Whatever stands in the file, the interface has one of its sizes, and the nearest.
    #[test]
    fn the_interface_has_one_of_its_sizes() {
        for percent in 0..=u8::MAX {
            let mut chosen = Settings::default();
            chosen.apply(Setting::InterfaceSize(Some(percent)));
            let read = Settings {
                interface_size: Some(percent),
                ..Settings::default()
            };
            assert_eq!(read.bounded().interface_size, chosen.interface_size);
            let size = chosen.interface_size.unwrap();
            let far = percent.abs_diff(size);
            assert!(Settings::SIZES.contains(&size));
            assert!(Settings::SIZES.iter().all(|s| s.abs_diff(percent) >= far));
            chosen.apply(Setting::InterfaceSize(None));
            assert_eq!(chosen.interface_size, None);
        }
    }

    #[test]
    fn what_is_remembered_of_pages_does_not_grow() {
        let mut settings = Settings::default();
        let grid = Layout {
            grid: Some(true),
            ..Layout::default()
        };
        for n in 0..200 {
            settings.apply(Setting::Layout(format!("{n:03}").into(), grid));
            settings.apply(Setting::HomeHidden(n.to_string().into(), true));
            settings.apply(Setting::HomeOrder(vec![n.to_string().into()]));
        }
        assert_eq!(settings.layouts.len(), Settings::LAYOUTS);
        assert_eq!(settings.layout("199"), grid);
        assert_eq!(settings.home_hidden.len(), Settings::SHELVES);
        assert_eq!(settings.home_order.len(), Settings::SHELVES);
        settings.apply(Setting::Layout("199".into(), Layout::default()));
        assert_eq!(settings.layouts.len(), Settings::LAYOUTS - 1);
    }
}
