//! What the interface remembers, and how it follows the engine.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::fmt;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rune::{TextEdit, Tx, WakeKey};
use rusty_glass::Stage;
use sung_model::{
    Appearance, Art, CollectionId, Command, Loadable, Notice, PageRequest, Problem, Question,
    QueueItem, Shelf, Snapshot, Source, Status, Track,
};
use sung_theme::{Theme, motion};
use sung_ui::Covers;

use crate::actions::Acting;
use crate::animated::Animated;
use crate::arranging::{Finding, Kept, Orders};
use crate::asking::Asking;
use crate::background::Background;
use crate::carrying::{Carried, Put};
use crate::choosing::{self, Chosen};
use crate::columns::Shaping;
use crate::connect::Form;
use crate::covering::Cropping;
use crate::dial::Dial;
use crate::engine::Engine;
use crate::first::First;
use crate::handing::Over;
use crate::inside::{Inside, Shelves};
use crate::jumping::Jump;
use crate::keeping::Hidden;
use crate::layout::{Layout, Open};
use crate::level;
use crate::menus::Menus;
use crate::mini::Mini;
use crate::moving::{Guard, Panes, Room};
use crate::nav::{Destination, Nav, Page};
use crate::needs;
use crate::notice;
use crate::overlays::Part;
use crate::parts::Fold;
use crate::picking::Picking;
use crate::rebinding::Rebinding;
use crate::ring::Ring;
use crate::rules::Ruling;
use crate::search::Search;
use crate::shelving::Shelving;
use crate::sizing::Sizing;
use crate::sliders::Sliders;
use crate::songs::{List, NameCache};
use crate::statistics::Listening;
use crate::tending::Tidying;
use crate::transport::Transport;
use crate::tuning::{Tune, Tuning};
use crate::viewer::{Viewed, Viewing};
use crate::widening::Widening;
use crate::window::Bell;
use crate::wishes::Wishes;

/// The tabs of the library.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Tab {
    /// Playlists and the liked songs.
    #[default]
    Playlists,
    /// Songs.
    Songs,
    /// Albums with a song in the library.
    Albums,
    /// Artists with a song in the library.
    Artists,
    /// Kinds of music, while there are files that say theirs.
    Genres,
}

/// What stands beside the main pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Side {
    /// The words of the song.
    Lyrics,
    /// What plays next.
    Queue,
}

/// What the now playing page shows. Where two columns fit the cover is always there, and only
/// the other two are a choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Face {
    /// The cover and the controls.
    Cover,
    /// The words.
    Lyrics,
    /// The queue.
    Queue,
}

/// A tile whose cover comes back.
#[derive(Clone, Debug)]
pub(crate) struct Home {
    /// The key of the tile.
    pub key: String,
    /// The name the cover flies under.
    pub name: String,
    /// The size the page showed it in. It leaves with that picture.
    pub size: f32,
}

/// A cover flying between a tile and the page it opens.
#[derive(Clone, Debug, Default)]
pub(crate) struct Flight {
    /// The tile it goes back to.
    pub home: Option<Home>,
    /// When it has landed.
    pub until: Option<f64>,
}

/// Where a menu opens.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum At {
    /// Where the pointer is.
    Point([f32; 2]),
    /// Beside the control with this key.
    Control(String),
}

/// What a name is asked for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Naming {
    /// A new playlist with these songs.
    New(Vec<Arc<Track>>),
    /// The same on the person's server.
    NewThere(Vec<Arc<Track>>),
    /// The new name of a playlist.
    Rename(CollectionId),
    /// The queue, to put it away.
    Session,
    /// The new name of a queue that was put away.
    RenameSession(u64),
    /// A curve of the tone, to keep it.
    Tone(sung_model::Tone),
    /// The new name of one that was kept.
    RenameTone(Arc<str>),
    /// A new folder, with this playlist in it.
    Folder(Option<Arc<str>>),
    /// The new name of a folder.
    RenameFolder(u64),
}

/// The one thing that stands over everything else.
#[derive(Debug)]
pub(crate) enum Overlay {
    /// What can be done with a song.
    Song {
        /// Which.
        track: Arc<Track>,
        /// The list it was picked from and its place there, to remove it from a playlist.
        from: Option<(List, usize)>,
        /// Its row in the queue, if it was picked there.
        row: Option<u64>,
        /// Where.
        at: At,
    },
    /// What a list is sorted by.
    Sort(List, At),
    /// Which columns a list has.
    Columns(List, At),
    /// What can be done with an album, a playlist or an artist.
    Group {
        /// Which.
        id: CollectionId,
        /// Where.
        at: At,
        /// The key of its tile, card or row, if the menu is one of those.
        key: Option<String>,
    },
    /// What can be done with a folder of playlists.
    Folder {
        /// Which.
        id: u64,
        /// Where.
        at: At,
    },
    /// Which folder a playlist goes to.
    File(CollectionId),
    /// Which playlist some songs go to.
    Pick(Vec<Arc<Track>>),
    /// A field for a name.
    Name {
        /// What for.
        what: Naming,
        /// The field.
        edit: Box<TextEdit>,
    },
    /// How large the interface is.
    Size(At),
    /// Which output the sound goes to.
    Outputs(At),
    /// How fast the music plays, or how loud one song.
    Tune(Tune),
    /// When the music stops by itself.
    Sleep(At),
    /// What is chosen on the pages of Discover.
    Finds(crate::finds::Asks),
    /// Some of what can be done with the song that is on, by itself.
    Part {
        part: Part,
        track: Arc<Track>,
        at: At,
    },
    /// What moves the cover of the song that is on.
    Film { track: Arc<Track>, at: At },
    /// What can be done with the words of the song that is on.
    Verses { track: Arc<Track>, at: At },
    /// A field that finds a line of them.
    FindLine(Box<TextEdit>),
    /// The order of Home's shelves, and which of them are shown.
    Shelving(Shelving),
    /// What can be done with the queue.
    Queue(At),
    /// What there is in the library beside its lists.
    Library(At),
    /// What is one too many in a playlist.
    Tidy(Tidying),
    /// What a playlist was before.
    Versions(CollectionId),
    /// The part of a picture that becomes a playlist's cover.
    Crop(Box<Cropping>),
    /// The rules of a playlist that fills itself.
    Rules(Box<Ruling>),
    /// What can be done with a queue that was put away.
    Session {
        /// Which.
        id: u64,
        /// Where.
        at: At,
    },
    /// A cover by itself.
    Cover {
        /// Which.
        art: Art,
        /// Whose it is.
        title: String,
    },
    /// What can be done with a source as a whole.
    Source {
        /// Which.
        source: Source,
        /// Where.
        at: At,
    },
    /// How many stars a song has on its server.
    Rate {
        /// Which song.
        track: Arc<Track>,
        /// Where.
        at: At,
    },
    /// What a server, Cider or `ListenBrainz` needs to be connected.
    Connect(Box<Form>),
    /// Any colour for the window.
    Colour(Box<Picking>),
    /// The folders that are looked through for music.
    Folders,
    /// Everything known about a song.
    Details(Arc<Track>),
    /// A question before something is done.
    Asking(Asking),
    /// What is left out of what plays by itself.
    Unwanted,
    /// When the music is to stop, as it was typed.
    Resting(Box<TextEdit>),
    /// The settings of earlier.
    Earlier,
    /// What every request goes through, as it was typed.
    Proxy(Box<TextEdit>),
    /// The fonts there are, and what one is looked for with.
    Fonts(Box<TextEdit>),
    /// Whether to stop the music and close.
    Closing,
    /// Something the person has to know, with a title.
    Told(&'static str, &'static str),
    /// The destinations, for a window too low for the navigation bar.
    Places,
    /// Everything there is to do.
    Actions(Box<Acting>),
    /// The keys, and the place to choose others.
    Keys(Rebinding),
}

/// A row of the queue being dragged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Dragged {
    /// The row's key.
    pub key: u64,
    /// Its place when it was picked up.
    pub from: usize,
    /// Where it would land.
    pub to: usize,
    /// How far down it is held from its place.
    pub by: f32,
    /// How far the pointer went.
    pub moved: f32,
    /// Whether it is the queue on the now playing page.
    pub full: bool,
    /// How far that was scrolled before and is now.
    pub scroll: [f32; 2],
    /// Whether the queue has changed since the row was moved last.
    pub changed: bool,
}

/// The queue as it is shown after a row was moved, until the engine has moved it.
#[derive(Clone, Debug)]
pub(crate) struct Requeued {
    /// The queue that this stands for.
    pub before: Arc<[QueueItem]>,
    /// What is shown.
    pub after: Arc<[QueueItem]>,
    /// How many moves the engine has yet to answer.
    pub moves: usize,
}

/// A row of the queue pushed sideways, or just let go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Swept {
    /// The row's key.
    pub key: u64,
    /// How far to the right it is.
    pub by: f32,
    /// Whether it was pushed to the right, which it no longer shows when it is back.
    pub right: bool,
    /// When it lies still, once it was let go.
    pub until: Option<f64>,
}

const CLOCK: WakeKey = WakeKey::new(1);
const TYPING: WakeKey = WakeKey::new(2);
const NOTICE: WakeKey = WakeKey::new(3);
const REST: WakeKey = WakeKey::new(4);
const TRAVEL: WakeKey = WakeKey::new(5);
const LANDING: WakeKey = WakeKey::new(6);
const FLIGHT: WakeKey = WakeKey::new(7);
const MENU: WakeKey = WakeKey::new(10);
const SWEPT: WakeKey = WakeKey::new(12);
const INSIDE: WakeKey = WakeKey::new(30);
const RING: WakeKey = WakeKey::new(13);
const FILM: WakeKey = WakeKey::new(14);
const BOARDING: WakeKey = WakeKey::new(15);
const READ: WakeKey = WakeKey::new(16);
const VIEWED: WakeKey = WakeKey::new(17);
const COVERS: WakeKey = WakeKey::new(18);
const STAGE: WakeKey = WakeKey::new(20);
const WEATHER: WakeKey = WakeKey::new(21);
const SWELL: WakeKey = WakeKey::new(22);
const FLYING: WakeKey = WakeKey::new(23);
pub(crate) const SHEET: WakeKey = WakeKey::new(29);
const SHINE: WakeKey = WakeKey::new(27);
const RISE: WakeKey = WakeKey::new(28);
const SWEEP: WakeKey = WakeKey::new(32);
const FILLING: WakeKey = WakeKey::new(24);
const TONE: WakeKey = WakeKey::new(25);
/// The next picture of the video is due.
const SCREENING: WakeKey = WakeKey::new(26);

/// A word that comes sooner than this takes the handle of the song along.
const SOON: Duration = Duration::from_millis(500);

/// How long after a pause the buttons beside play stay out on the now playing page, in seconds.
const TUCK: f64 = 3.0;
/// Those buttons.
pub(crate) const SIDES: [&str; 2] = ["page previous", "page next"];

/// Pages kept loaded: the ones on the way back, nearest first. One page is a list of names, and
/// this many of them are a few megabytes with ten thousand songs in one.
const PAGES: usize = 12;

/// The state of the window.
///
/// Belongs to the interface thread. It holds no song data of its own: that is all in the last
/// [`Snapshot`], which is replaced as a whole.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is one thing that is open or shut by itself"
)]
pub struct App {
    pub(crate) engine: Box<dyn Engine>,
    bell: Bell,
    pub(crate) now: Snapshot,
    /// The link the program was started with, if it came with a word that says what to do with it.
    pub(crate) begun_with: Option<Arc<str>>,
    pub(crate) covers: Covers,
    /// The mini player.
    pub(crate) mini: Mini,
    /// How closely a cover is looked at.
    pub(crate) viewing: Viewing,
    /// What lay over the window in the last frame.
    pub(crate) over: Option<std::mem::Discriminant<Overlay>>,
    /// The cover that is looked at, and after that until it is back where it came from.
    pub(crate) viewed: Option<Viewed>,
    pub(crate) glass: Stage,
    pub(crate) nav: Nav,
    pub(crate) tab: Tab,
    /// Whether the songs tab shows what was played instead of what is liked.
    pub(crate) played: bool,
    pub(crate) search: Search,
    pub(crate) rail: Option<bool>,
    pub(crate) side: Option<Side>,
    pub(crate) full: Option<Face>,
    /// The list on that page that was put in place, see [`Self::follow_pane`].
    pub(crate) paned: Option<Side>,
    /// Which of the first steps is on.
    pub(crate) welcome: usize,
    /// What the last answer said is not installed.
    pub(crate) missing: Vec<sung_model::Need>,
    /// The sound around the cover.
    pub(crate) ring: Ring,
    /// The cover when it moves.
    pub(crate) animated: Animated,
    /// The video of the song, where the page shows it.
    pub(crate) screening: crate::stage::Screening,
    /// How the now playing page is set up, and what lies behind it.
    pub(crate) scenery: crate::stage::Scenery,
    pub(crate) filling: crate::stage::Filling,
    pub(crate) swelling: crate::swell::Swelling,
    /// The light behind the line that is sung.
    pub(crate) shine: crate::shine::Shine,
    /// The word that is sung, a little over the others.
    pub(crate) rising: crate::rising::Rising,
    /// The light that runs through the letters of the line that is sung.
    pub(crate) sweep: RefCell<crate::sweep::Sweep>,
    /// The lines of words on their way to their next place.
    pub(crate) sheet: crate::sheet::Lines,
    pub(crate) flying: crate::flying::Flying,
    /// What falls behind it all.
    pub(crate) weather: crate::season::Weather,
    pub(crate) overlay: Option<Overlay>,
    /// The album or playlist that is open where it stands.
    pub(crate) inside: Option<Inside>,
    /// The covers of the page that can be opened like that.
    pub(crate) shelves: Shelves,
    pub(crate) transport: Transport,
    /// The slider for the glass in Settings.
    pub(crate) level: Dial,
    pub(crate) lettering: crate::lettering::Lettering,
    /// The one for how long songs overlap.
    pub(crate) sliders: Sliders,
    /// The row of a list the keyboard was in last. See [`near`](crate::jumping::near).
    pub(crate) near: Option<String>,
    /// What had the keyboard when the now playing page opened.
    pub(crate) beneath: Option<String>,
    /// The menu that is open, and the one that goes back.
    pub(crate) menus: Menus,
    /// How the music plays, in the dialogs for it.
    pub(crate) tuning: Tuning,
    /// The curve of the tone, and the sliders beside it.
    pub(crate) toning: crate::tone::Toning,
    pub(crate) sounding: crate::sounds::Sounding,
    /// The navigation of a compact window is folded because its page was scrolled down.
    pub(crate) folded: bool,
    /// Something of the page being shown has scrolled beneath the controls at its top.
    pub(crate) scrolled: bool,
    /// Its name has.
    pub(crate) titled: bool,
    /// The words of a list are beneath them.
    pub(crate) words_beneath: bool,
    /// Words among covers that are beneath the glass at the end of the page.
    pub(crate) sinking: crate::sinking::Sinking,
    /// Something in the list pane has scrolled beneath the controls there.
    pub(crate) list_scrolled: bool,
    /// What the controls showed last.
    pub(crate) tops: RefCell<crate::tops::Last>,
    pub(crate) volume_open: bool,
    pub(crate) play_held: bool,
    /// The buttons beside play are tucked into it on the now playing page.
    pub(crate) tucked: bool,
    rest_from: Option<f64>,
    /// How things [stood](Self::stands) when last looked at, and until when the cover is on its
    /// way from there.
    travel: (([bool; 3], sung_model::Scene), Option<f64>),
    /// Until when the now playing page keeps its transport back: until the cover it lies on is
    /// nearly there. Before, it would fly up below the cover, grey on the bare page.
    unboarded: Option<f64>,
    /// The panes, while they are making room for one another.
    pub(crate) room: Option<Room>,
    /// How the window was laid out when the last frame was drawn. One frame may be built twice.
    pub(crate) drawn: Layout,
    /// What they do in the frame that is being built.
    pub(crate) panes: Cell<Panes>,
    /// The place of a press that opened something.
    pub(crate) guard: Option<Guard>,
    /// Whether the window was hidden and is yet to be drawn again.
    pub(crate) hidden: Hidden,
    /// How far the fonts are made ready.
    pub(crate) fonts: crate::ready::Fonts,
    /// The cover that is on its way.
    pub(crate) flight: Option<Flight>,
    /// How many covers did not fly home. It is part of the name of all that have yet to leave, so
    /// that a tile does not draw one to it that is not to come.
    pub(crate) stayed: u32,
    /// The colours of everything have changed since the last frame.
    repainted: bool,
    /// Whether the window is one that the desktop shows through.
    pub(crate) clear: bool,
    pub(crate) line: Option<usize>,
    /// How many words of that line were sung, where they have times of their own.
    pub(crate) beat: usize,
    /// The lines that are marked.
    pub(crate) marked: Option<crate::marking::Marked>,
    pub(crate) in_words: crate::sheet::Reader,
    /// The line somebody has played from with the keyboard, which is still on it.
    pub(crate) played_from: Option<usize>,
    /// The same in the queue.
    pub(crate) in_queue: crate::sheet::Reader,
    /// Whether that was only a moment ago.
    pub(crate) reading: bool,
    /// The seconds until the next words, while nothing is sung for a while and that is seen.
    pub(crate) silence: Option<u64>,
    pub(crate) dragged: Option<Dragged>,
    /// The width of the side pane while it is changed by hand.
    pub(crate) widening: Option<Widening>,
    /// The columns of a list while they are changed by hand.
    pub(crate) shaping: Option<Shaping>,
    /// The queue before a row was moved and after it, until the engine has done it.
    pub(crate) requeued: Option<Requeued>,
    /// How far the queue is scrolled beside the page and on the now playing page.
    pub(crate) queue_offsets: [f32; 2],
    pub(crate) swept: Option<Swept>,
    /// The song of a playlist that is held.
    pub(crate) carried: Option<Carried>,
    /// Where the now playing page is held.
    pub(crate) pull: crate::pulling::Pull,
    /// The list it was put down in, until the engine has done it.
    pub(crate) put: Option<Put>,
    /// When a dropped row lies still.
    pub(crate) landing: Option<f64>,
    /// The cover under the pointer, whose play button is out, and the one before it, whose
    /// button is leaving.
    pub(crate) hovered: [Option<String>; 2],
    /// Import was declined on the first screen. It stays in Settings.
    pub(crate) import_later: bool,
    notice: Option<(u64, f64)>,
    /// The songs that are chosen.
    pub(crate) chosen: Option<Chosen>,
    /// The beginning of a title that is being typed.
    pub(crate) jumping: Option<Jump>,
    /// What their bar showed last.
    pub(crate) chose: RefCell<choosing::Shown>,
    /// The message shown last, for the glass that takes it away.
    pub(crate) told: RefCell<Option<Notice>>,
    /// The shelves of Home that keep still. See [`hold_home`](Self::hold_home).
    pub(crate) standing: Vec<Shelf>,
    pub(crate) first: First,
    /// See [`settle`](Self::settle).
    pub(crate) place: crate::placing::Owed,
    opened: HashSet<PageRequest>,
    /// What was asked beside pages.
    pub(crate) questioned: HashSet<Question>,
    /// The page of statistics.
    pub(crate) listening: Listening,
    pub(crate) theme: Cell<Theme>,
    /// The colours of what stands on the cover of the now playing page.
    pub(crate) on_cover: Cell<Theme>,
    pub(crate) layout: Cell<Layout>,
    /// Pixels to a point.
    pub(crate) scale: Cell<f32>,
    /// How large everything is drawn.
    pub(crate) sizing: Sizing,
    /// What the desktop asked for when the window was last drawn.
    pub(crate) wishes: Cell<Wishes>,
    /// The colour chosen in the settings of the system, see [`App::desktop_colour`].
    pub(crate) accent: Cell<Option<u32>>,
    /// What is typed as a volume, while that field is open.
    pub(crate) volume_words: Option<TextEdit>,
    /// What is typed to find a setting, while that field is open.
    pub(crate) seeking: Option<TextEdit>,
    /// What something is being dragged over that would take it.
    pub(crate) drop_at: Option<Over>,
    pub(crate) background: RefCell<Background>,
    /// The colours behind the heads of pages.
    pub(crate) grounds: crate::grounds::Grounds,
    /// What the pages of Discover remember.
    pub(crate) discover: crate::discover::Discover,
    /// Where one is in Settings.
    pub(crate) sections: crate::sections::Sections,
    /// The cover last seen in the player bar and on the now playing page.
    pub(crate) held: RefCell<[Option<Art>; 2]>,
    pub(crate) names: RefCell<NameCache>,
    pub(crate) orders: Orders,
    pub(crate) kept: RefCell<Kept>,
    pub(crate) finding: Option<Finding>,
    /// Where letters go that were typed into a field that has just gone.
    pub(crate) nowhere: TextEdit,
    pub(crate) fold: Fold,
}

impl fmt::Debug for App {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("App")
            .field("nav", &self.nav)
            .field("side", &self.side)
            .field("full", &self.full)
            .field("overlay", &self.overlay)
            .finish_non_exhaustive()
    }
}

impl App {
    /// The first state of a window over `engine`. `bell` asks for a frame when a cover arrives.
    pub fn new(engine: Box<dyn Engine>, bell: Bell) -> Self {
        let covers = covers(&*engine, &bell);
        let now = engine.snapshot();
        crate::speaking::speak(now.settings.language);
        let mut app = Self {
            now,
            begun_with: None,
            engine,
            bell,
            covers,
            mini: Mini::default(),
            viewing: Viewing::default(),
            over: None,
            viewed: None,
            glass: Stage::new(),
            nav: Nav::default(),
            tab: Tab::default(),
            played: false,
            search: Search::default(),
            rail: None,
            side: None,
            full: None,
            paned: None,
            welcome: 0,
            missing: Vec::new(),
            ring: Ring::default(),
            animated: Animated::default(),
            screening: crate::stage::Screening::default(),
            scenery: crate::stage::Scenery::default(),
            filling: crate::stage::Filling::default(),
            swelling: crate::swell::Swelling::default(),
            shine: crate::shine::Shine::default(),
            rising: crate::rising::Rising::default(),
            sweep: RefCell::default(),
            sheet: crate::sheet::Lines::default(),
            flying: crate::flying::Flying::default(),
            weather: crate::season::Weather::default(),
            overlay: None,
            inside: None,
            shelves: Shelves::default(),
            transport: Transport::default(),
            level: level::dial(),
            lettering: crate::lettering::Lettering::default(),
            sliders: Sliders::default(),
            near: None,
            beneath: None,
            menus: Menus::default(),
            tuning: Tuning::default(),
            toning: crate::tone::Toning::default(),
            sounding: crate::sounds::Sounding::default(),
            folded: false,
            scrolled: false,
            titled: false,
            words_beneath: false,
            sinking: RefCell::default(),
            list_scrolled: false,
            tops: RefCell::default(),
            volume_open: false,
            play_held: false,
            tucked: false,
            rest_from: None,
            travel: (([false; 3], sung_model::Scene::Cover), None),
            unboarded: None,
            room: None,
            drawn: Layout::new(0.0, 0.0, Open::default()),
            panes: Cell::default(),
            guard: None,
            hidden: Hidden::default(),
            fonts: crate::ready::Fonts::default(),
            flight: None,
            stayed: 0,
            repainted: false,
            clear: false,
            line: None,
            beat: 0,
            marked: None,
            in_words: crate::sheet::Reader::default(),
            played_from: None,
            in_queue: crate::sheet::Reader::default(),
            reading: false,
            silence: None,
            dragged: None,
            widening: None,
            shaping: None,
            requeued: None,
            queue_offsets: [0.0; 2],
            swept: None,
            carried: None,
            pull: crate::pulling::Pull::default(),
            put: None,
            landing: None,
            hovered: [None, None],
            discover: crate::discover::Discover::default(),
            import_later: false,
            notice: None,
            chosen: None,
            jumping: None,
            chose: RefCell::default(),
            told: RefCell::default(),
            standing: Vec::new(),
            first: First::default(),
            place: None,
            opened: HashSet::new(),
            questioned: HashSet::new(),
            listening: Listening::default(),
            theme: Cell::new(Theme::neutral(false, false)),
            on_cover: Cell::new(Theme::neutral(false, false)),
            layout: Cell::new(Layout::new(0.0, 0.0, Open::default())),
            scale: Cell::new(1.0),
            sizing: Sizing::default(),
            wishes: Cell::default(),
            accent: Cell::default(),
            volume_words: None,
            seeking: None,
            drop_at: None,
            held: RefCell::default(),
            background: RefCell::default(),
            grounds: RefCell::default(),
            sections: crate::sections::Sections::default(),
            names: RefCell::default(),
            orders: Orders::default(),
            kept: RefCell::default(),
            finding: None,
            nowhere: TextEdit::default(),
            fold: Fold::default(),
        };
        app.begin();
        app.load_pages();
        app.transport.show_volume(app.now.player.volume);
        app.level.settle(f32::from(app.now.settings.glass));
        app.sliders.settle(&app.now.settings, None);
        app.settle_tuning(false);
        app.settle_sounds();
        app.foresee();
        app
    }

    /// Lets go of what was only there to be seen, for as long as there is no window. All of it
    /// comes back by itself.
    pub fn rest(&mut self) {
        self.overlay = None;
        self.covers = covers(&*self.engine, &self.bell);
        self.inside = None;
        self.animated = Animated::default();
        self.background = RefCell::default();
        self.grounds = RefCell::default();
        self.held = RefCell::default();
        self.names = RefCell::default();
        self.kept = RefCell::default();
    }

    /// What wakes this window.
    pub(crate) fn bell(&self) -> &Bell {
        &self.bell
    }

    /// Where its glass lives. Whoever shows this window without drawing it moves the glass on.
    pub fn glass(&self) -> &Stage {
        &self.glass
    }

    /// Asks the engine for something.
    pub(crate) fn send(&self, command: Command) {
        self.see_off(&command);
        self.engine.send(command);
    }

    /// The colours to draw with.
    pub fn theme(&self) -> Theme {
        self.theme.get()
    }

    /// Follows the engine and the clock. Called before every frame and after every handler.
    /// Returns whether the view has to be built again; the clock alone never asks for that.
    pub fn poll(&mut self, clock: f64, tx: &mut Tx) -> bool {
        let now = Instant::now();
        let mut changed = self.follow(tx) | self.covers.arrived(now);
        if let Some(due) = self.covers.due(now) {
            tx.wake_after_key(COVERS, due);
        }
        let at = self.transport.show(&self.now.player, now);
        changed |= self.sing(at, now, tx);
        if let Some(due) = self.search.typed(clock) {
            if self.search.is_due(clock) {
                changed |= self.search.ask();
            } else {
                tx.wake_at_key(TYPING, due);
            }
        }
        self.search.settle(&self.now);
        self.sinking.get_mut().settle(clock);
        changed |= self.let_home_go(tx);
        changed |= self.follow_finding();
        changed |= self.follow_seeking();
        changed |= self.follow_picking();
        changed |= self.follow_volume();
        changed |= self.settle_chosen();
        self.forget_offsets();
        changed |= self.sound(clock, RING, tx);
        changed |= self.follow_tone(clock, TONE, tx);
        // The mini player looks at the film itself, see `poll_mini`.
        changed |= !self.mini.open && self.animate(clock, FILM, tx);
        changed |= self.screen(at, clock, SCREENING, tx);
        changed |= self.tuck(clock, tx);
        changed |= self.travel(clock, tx);
        changed |= self.rest_controls(clock, FILLING, tx);
        self.follow_pane(tx);
        self.follow_clear(tx);
        changed |= self.follow_font(tx);
        changed |= self.stage(clock, STAGE, tx);
        changed |= self.blow(clock, WEATHER, tx);
        self.wave(clock, SWELL, tx);
        self.unroll(clock, SHEET, tx);
        self.rise(clock, at, RISE, tx);
        if !self.mini.open {
            self.sweep_on(clock, at, SWEEP, tx);
        }
        self.glow(clock, at, SHINE, tx);
        // Meanwhile the mini player looks at the clock, see `poll_mini`.
        changed |= !self.mini.open && self.run_clock(at, self.words_move(at), tx);
        changed |= self.fly(clock, FLYING, tx);
        changed |= self.arrive(clock, tx);
        changed |= self.make_room(clock, tx);
        changed |= self.unguard(clock);
        changed |= self.land(clock, tx);
        let over = self.overlay.as_ref().map(std::mem::discriminant);
        if std::mem::replace(&mut self.over, over) != over {
            // After a list was scrolled Rune takes the next change for one that nobody asked for,
            // and what opens would be there at once.
            tx.animated();
        }
        changed |= self.follow_menus(clock, MENU, tx);
        changed |= self.follow_viewed(clock, VIEWED, tx);
        changed |= self.follow_inside(clock, INSIDE, tx);
        changed |= self.ready_fonts(clock, tx);
        changed |= self.provide(clock, tx);
        self.settle(tx);
        self.time_notice(clock, tx);
        self.load_pages();
        self.ask_questions();
        needs::keep(self);
        changed
    }

    /// Has this window look at the clock again when there is something to move. Each window that
    /// shows the time asks for itself: one nobody sees is still polled when it asks for it, so it
    /// does not. It is polled once more when it is seen again, and goes on from there.
    ///
    /// Every poll moves the handle of the song if a step of it is due. Where words move it goes
    /// `along` with them and has no pictures of its own in between.
    fn run_clock(&self, at: Duration, along: bool, tx: &mut Tx) -> bool {
        let clock_runs = self.transport.rest(&self.now.player, at, along);
        let Some(rest) = clock_runs.filter(|_| tx.window_visible()) else {
            return false;
        };
        tx.wake_after_key(
            CLOCK,
            self.until_line(at).map_or(rest, |line| rest.min(line)),
        );
        // A screen reader reads the slider from the view.
        tx.assistive_technology()
    }

    /// The same for the mini player: the sliders and the time go to where the song is. Nothing
    /// else, because the large window does the rest unseen, whenever the engine has news.
    pub(crate) fn poll_mini(&mut self, clock: f64, tx: &mut Tx) -> bool {
        let at = self.transport.show(&self.now.player, Instant::now());
        self.wave(clock, SWELL, tx);
        self.sweep_on(clock, at, SWEEP, tx);
        self.animate(clock, FILM, tx) | self.run_clock(at, false, tx)
    }

    /// Takes the engine's newest snapshot. Returns whether it differs from the last one.
    fn follow(&mut self, tx: &mut Tx) -> bool {
        let new = self.engine.snapshot();
        let old = &self.now;
        if new.is_same(old) {
            return false;
        }
        if new.player.volume.to_bits() != old.player.volume.to_bits() {
            self.transport.show_volume(new.player.volume);
        }
        let other = new.player.track.as_ref().map(|track| &track.id)
            != old.player.track.as_ref().map(|track| &track.id);
        if other {
            self.in_words.leave();
        }
        if new.settings.glass != old.settings.glass {
            self.level.settle(f32::from(new.settings.glass));
        }
        self.sliders.settle(&new.settings, Some(&old.settings));
        let queue = !Arc::ptr_eq(&new.queue, &old.queue);
        let look = |now: &Snapshot| {
            let settings = &now.settings;
            (
                settings.appearance,
                settings.high_contrast,
                settings.transparency,
                settings.colour,
                now.desktop_colour,
                now.own_colours,
            )
        };
        self.repainted |= look(&new) != look(old);
        let spoken = new.settings.language != old.settings.language;
        if spoken {
            crate::speaking::speak(new.settings.language);
        }
        if new.settings.side_width != old.settings.side_width {
            self.settle_width();
        }
        self.hold_home(&new);
        let old = std::mem::replace(&mut self.now, new);
        #[cfg(target_os = "macos")]
        if spoken || !Arc::ptr_eq(&self.now.settings.desk.keys, &old.settings.desk.keys) {
            self.mini.desk.name_keys(&self.now.settings.desk.keys);
        }
        self.settle_carried(&old);
        self.settle_columns();
        if self.tab == Tab::Genres && !self.now.sources.files.genres {
            self.tab = Tab::default();
        }
        self.settle_tuning(other);
        self.settle_tone();
        self.settle_sounds();
        // The same words may have got finer times.
        if other || !crate::verses::are_same(&self.now.lyrics, &old.lyrics) {
            // They were lines of other words.
            self.marked = None;
            self.sheet.borrow_mut().settle();
        }
        if queue {
            self.requeue(&old.queue, tx);
        }
        if self.now.player.track.is_none() {
            self.side = None;
            self.full = None;
            self.volume_open = false;
        }
        true
    }

    /// Moves to the line being sung and counts down to the next words. Returns whether the words
    /// look different now.
    fn sing(&mut self, at: Duration, now: Instant, tx: &mut Tx) -> bool {
        let shown = self.lyrics_shown();
        let words = crate::verses::words(self);
        let line = words.and_then(|words| words.line_at(at));
        let sung = line.and_then(|line| words?.lines.get(line));
        let beat = sung.filter(|_| shown && self.lights_words());
        let beat = beat.map_or(0, |line| line.beats_at(at));
        let left = words.filter(|_| shown).and_then(|words| words.gap_at(at));
        let silence = left.map(|left| left.as_secs() + u64::from(left.subsec_nanos() > 0));
        let by_keys = self.words_have_keys(tx);
        if by_keys {
            self.in_words.touch(now);
        }
        let left = self.in_words.left(now);
        let reading = left.is_some();
        // Lines that were sung, or are far away, are there while somebody reads, and go again after
        // that.
        let settings = &self.now.settings;
        let hides = (settings.lyrics_hide_sung || settings.finds.looks.fade) && shown;
        if let Some(left) = left.filter(|_| hides && !by_keys && tx.window_visible()) {
            tx.wake_after_key(READ, left);
        }
        let was = self.line;
        let moved = line != was;
        let changed = moved
            || beat != self.beat
            || silence != self.silence
            || (hides && reading != self.reading);
        (self.line, self.silence, self.reading) = (line, silence, reading);
        self.beat = beat;
        if let Some(line) = line.filter(|_| moved && shown && !reading) {
            self.bring(line, was, now, tx);
        }
        changed && shown
    }

    /// Whether somebody goes through the words with the keyboard. The line they are on would go out
    /// of sight if the list went along with the music (WCAG 2.2, 2.4.11). Who has played from that
    /// line is with the music again.
    fn words_have_keys(&mut self, tx: &Tx) -> bool {
        let full = self.full.is_some();
        let on = |line: &usize| tx.focused() == Some(&*crate::lyrics::key(*line, full));
        self.played_from = self.played_from.filter(on);
        self.played_from.is_none()
            && tx.focus_visible()
            && tx.focus_within(crate::lyrics::scroll_key(full))
    }

    /// Whether the words are on screen.
    pub(crate) fn lyrics_shown(&self) -> bool {
        match self.full {
            Some(Face::Lyrics) => true,
            _ if self.is_worded() => true,
            Some(Face::Cover) => !self.is_staged() && self.layout.get().class.panes() > 1,
            Some(Face::Queue) => false,
            None => self.side_shown() == Some(Side::Lyrics),
        }
    }

    /// Whether something in the lyrics moves often enough for the handle of the song to go along.
    fn words_move(&self, at: Duration) -> bool {
        let by_word = self.lights_words() || self.rises();
        let soon = |left: Duration| left < SOON;
        let swept = self.sweep.borrow().moves();
        swept || self.shine.wakes() || (by_word && self.until_line(at).is_some_and(soon))
    }

    /// How long until the next line begins, or the count of the seconds before it goes on.
    fn until_line(&self, at: Duration) -> Option<Duration> {
        if !self.lyrics_shown() {
            return None;
        }
        let Loadable::Ready(Some(lyrics)) = &*self.now.lyrics else {
            return None;
        };
        let next = lyrics.lines.iter().filter_map(|line| line.start);
        let (by_word, rises) = (self.lights_words(), self.rises());
        let sung = lyrics.line_at(at).and_then(|line| lyrics.lines.get(line));
        let each = sung.filter(|_| by_word || rises).into_iter();
        let beats = each.flat_map(|line| line.beats.iter());
        let next = next.chain(beats.map(|beat| beat.start));
        // The light behind the line only listens to long ones.
        let held = sung.filter(|_| self.swells()).into_iter();
        let next = next.chain(
            held.flat_map(crate::shine::long_words)
                .map(|word| word.start),
        );
        // The last word comes down when it is over.
        let end = sung.filter(|line| rises && !line.beats.is_empty());
        let next = next.chain(end.and_then(|line| line.end));
        let next = next.filter(|start| *start > at).min();
        let count = lyrics.gap_at(at).map(|left| {
            // To the next whole second, which may be a whole one away.
            let part = left.saturating_sub(Duration::from_secs(left.as_secs()));
            if part.is_zero() {
                Duration::from_secs(1)
            } else {
                part
            }
        });
        let left = next.map(|start| start.saturating_sub(at));
        // That is time in the song, which may run faster than the clock on the wall.
        let rate = self.now.player.clock.rate.max(f32::MIN_POSITIVE);
        left.into_iter()
            .chain(count)
            .min()
            .and_then(|left| Duration::try_from_secs_f32(left.as_secs_f32() / rate).ok())
    }

    /// Notices that a cover has landed.
    fn arrive(&mut self, clock: f64, tx: &mut Tx) -> bool {
        let Some(flight) = &mut self.flight else {
            return false;
        };
        let at = *flight.until.get_or_insert(clock + motion::PAGE_SECONDS);
        if clock >= at {
            self.flight = None;
            return true;
        }
        tx.wake_at_key(FLIGHT, at);
        false
    }

    /// Whether the now playing page is open, whether the cover is on it and not in the bar, whether
    /// the sound is around it, and how the page is set up: the cover flies when any of them changes.
    fn stands(&self) -> ([bool; 3], sung_model::Scene) {
        let on_page = !crate::playing::wants_bar(self) || self.has_cover_on_stage();
        let open = self.full.is_some();
        ([open, on_page, self.is_ringed()], self.scene())
    }

    /// Notices the cover setting out, and when it has arrived.
    fn travel(&mut self, clock: f64, tx: &mut Tx) -> bool {
        let stands = self.stands();
        let (was, until) = self.travel;
        if stands != was {
            if was.0[0] && stands.0[0] && !crate::stage::flies(was.1, stands.1) {
                // It comes in where it belongs and has nothing to wait for.
                (self.travel, self.unboarded) = ((stands, None), None);
                return true;
            }
            let until = clock + motion::FLIGHT_SECONDS;
            self.unboarded =
                (stands.0[1] && !was.0[1]).then_some(clock + motion::COVER_NEAR_SECONDS);
            self.travel = (stands, Some(until));
            tx.wake_at_key(TRAVEL, until);
            return true;
        }
        let boards = self.unboarded.take_if(|near| clock >= *near).is_some();
        if let Some(near) = self.unboarded {
            tx.wake_at_key(BOARDING, near);
        }
        match until {
            Some(until) if clock >= until => {
                self.travel.1 = None;
                true
            }
            Some(until) => {
                tx.wake_at_key(TRAVEL, until);
                boards
            }
            None => boards,
        }
    }

    /// Lets go of a dropped row once it lies still.
    fn land(&mut self, clock: f64, tx: &mut Tx) -> bool {
        let still = self.swept.and_then(|swept| swept.until);
        if still.is_some_and(|until| clock >= until) {
            self.swept = None;
            return true;
        }
        if let Some(until) = still {
            tx.wake_at_key(SWEPT, until);
        }
        let dropped = self.requeued.is_some() || self.put.is_some();
        if !dropped {
            self.landing = None;
            return false;
        }
        let at = *self.landing.get_or_insert(clock + motion::PAGE_SECONDS);
        if clock >= at {
            self.landing = None;
            // The engine has not moved it. It goes back, and is seen to.
            if self.put.take().is_some() | self.requeued.take().is_some() {
                tx.animated();
            }
            return true;
        }
        tx.wake_at_key(LANDING, at);
        false
    }

    /// Whether the colours of everything have changed since this was last asked.
    pub(crate) fn repainted(&mut self) -> bool {
        std::mem::take(&mut self.repainted)
    }

    /// Whether the transport of the now playing page may show: the cover it lies on is there, or
    /// nearly.
    pub(crate) fn has_boarded(&self) -> bool {
        self.unboarded.is_none()
    }

    /// Whether the cover is on its way, with the now playing page or on it.
    pub fn travels(&self) -> bool {
        self.travel.0 != self.stands() || self.travel.1.is_some()
    }

    /// Tucks the buttons beside play away once a pause has lasted.
    fn tuck(&mut self, clock: f64, tx: &mut Tx) -> bool {
        let paused = matches!(self.now.player.status, Status::Paused | Status::Idle);
        if self.full.is_none() || !paused {
            self.rest_from = None;
            return std::mem::take(&mut self.tucked);
        }
        let from = *self.rest_from.get_or_insert(clock);
        if self.tucked {
            return false;
        }
        if clock >= from + TUCK {
            // Not from under the keyboard: with the button its focus would be gone (WCAG 2.4.3).
            let on = tx.focused().filter(|_| tx.focus_visible());
            self.tucked = !on.is_some_and(|key| SIDES.contains(&key));
            return self.tucked;
        }
        tx.wake_at_key(REST, from + TUCK);
        false
    }

    /// Brings the buttons beside play out again.
    pub(crate) fn untuck(&mut self) {
        self.tucked = false;
        self.rest_from = None;
    }

    /// Takes a notice without an action away after its time.
    fn time_notice(&mut self, clock: f64, tx: &mut Tx) {
        let Some(newest) = self.now.notices.last() else {
            self.notice = None;
            return;
        };
        if notice::stays(newest) {
            return;
        }
        let due = match self.notice {
            Some((id, due)) if id == newest.id => due,
            _ => clock + motion::SNACKBAR_SECONDS,
        };
        self.notice = Some((newest.id, due));
        if clock >= due {
            self.send(Command::Dismiss(newest.id));
        } else {
            tx.wake_at_key(NOTICE, due);
        }
    }

    /// Opens the pages that can be reached without waiting and closes the rest.
    fn load_pages(&mut self) {
        let near = self
            .nav
            .pages()
            .filter(|page| crate::discover::is_wanted(self, page));
        let near = near.take(PAGES).filter_map(Page::request);
        let mut wanted: HashSet<PageRequest> = near.collect();
        wanted.extend(crate::discover::beside(self));
        wanted.insert(PageRequest::Home);
        wanted.extend(self.search.open());
        wanted.extend(self.inside_request());
        if let Some(id) = self.beside() {
            wanted.insert(PageRequest::Collection(id));
        }
        if self.tab == Tab::Genres && *self.nav.page() == Page::Root(Destination::Library) {
            wanted.insert(crate::sources::GENRES);
        }
        if wanted == self.opened {
            return;
        }
        for gone in self.opened.difference(&wanted) {
            self.engine.send(Command::Close(gone.clone()));
        }
        for new in wanted.difference(&self.opened) {
            self.engine.send(Command::Open(new.clone()));
        }
        self.opened = wanted;
    }

    /// Whether the window has a list pane beside the page: the playlists of the library.
    fn wants_list(&self) -> bool {
        self.nav.at() == Destination::Library
            && match self.nav.page() {
                Page::Root(_) => self.tab == Tab::Playlists,
                Page::Collection(id) => is_list(id) && !id.is_genre(),
                Page::Shelf { .. }
                | Page::Explore { .. }
                | Page::Following
                | Page::Source { .. }
                | Page::Statistics
                | Page::Sessions
                | Page::Sound
                | Page::Settings => false,
            }
    }

    /// The playlist shown in the main pane while the library's first page stands beside it.
    pub(crate) fn beside(&self) -> Option<CollectionId> {
        let list = self.layout.get().list.is_some();
        let root = *self.nav.page() == Page::Root(Destination::Library);
        if !list || !root || self.tab != Tab::Playlists {
            return None;
        }
        Some(liked())
    }

    /// How the window is laid out at a size.
    pub(crate) fn lay_out(&self, width: f32, height: f32) -> Layout {
        Layout::new(
            width,
            height,
            Open {
                list: self.wants_list(),
                side: self.side.is_some(),
                side_width: self.side_width(),
                player: self.now.player.track.is_some(),
                // Four rows of glass at once are the most there can be.
                folded: self.folded || self.chosen.is_some(),
                rail: self.rail,
                full: self.full.is_some(),
            },
        )
    }

    /// Whether to draw dark, given what the desktop uses.
    pub(crate) fn dark(&self, system: bool) -> bool {
        match self.now.settings.appearance {
            Appearance::System => system,
            Appearance::Light => false,
            Appearance::Dark => true,
        }
    }

    /// Whether the last page asked for failed for want of a connection.
    pub(crate) fn offline(&self) -> bool {
        self.now
            .pages
            .values()
            .any(|page| matches!(**page, Loadable::Failed(Problem::Offline)))
    }
}

/// Names the liked songs.
pub(crate) fn liked() -> CollectionId {
    CollectionId {
        kind: sung_model::CollectionKind::Liked,
        id: "".into(),
    }
}

/// The covers of a window over `engine`, none yet.
fn covers(engine: &dyn Engine, bell: &Bell) -> Covers {
    let covers = Covers::new(bell.waker(), engine.pictures());
    if engine.has_card() {
        covers.on_card()
    } else {
        covers
    }
}

/// Whether a group stands in the library's list of playlists.
fn is_list(id: &CollectionId) -> bool {
    use sung_model::CollectionKind::{Album, Artist, Liked, OnlinePlaylist, Playlist};
    match id.kind {
        Playlist | Liked | OnlinePlaylist => true,
        Album | Artist => false,
    }
}
