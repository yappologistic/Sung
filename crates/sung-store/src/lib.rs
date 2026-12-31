//! What Sung keeps: `settings.toml` for what a person chooses, `library.db` for what cannot be
//! fetched again.
//!
//! One thread owns every write. Calls on [`Store`] put a message in its queue and return, so the
//! caller never waits for a disk; what changed comes back as an [`Event`] on that thread, after
//! it is saved. Reads that a page waits for ([`Store::collection`], [`Store::lyrics`]) use a
//! connection of their own and do block, so call them off the interface thread.
//!
//! [`Secrets`] keeps tokens and passwords, in files of their own.
//!
//! Nothing readable is ever replaced because it could not be understood: a damaged file is
//! renamed and the person is told ([`Saved::trouble`]).

mod colours;
mod counted;
mod explored;
mod files;
mod follows;
mod import;
mod index;
mod library;
mod loudness;
mod mend;
mod notes;
mod own;
mod playlists;
mod schema;
mod secrets;
mod sessions;
mod settings;
mod share;
mod stale;
mod table;
mod tags;
mod tracks;
mod whole;
mod writer;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use parking_lot::Mutex;
use rusqlite::Connection;
use serde::{Deserialize, Deserializer, Serialize};
use sung_language::tr;
use sung_model::{
    Art, Calendar, Collection, CollectionId, CollectionKind, Edit, Files, Library, PageBody,
    Playlist, Queue, Repeat, SearchFilter, SearchResults, Settings, Shelf, Smart, Span, Statistics,
    Table, Tags, Track, TrackId, Version, View,
};

pub use colours::read_colours;
pub use counted::until;
pub use explored::SavedExplored;
pub use follows::{Followed, News, SavedFollows};
pub use import::Report;
use index::Index;
use library::Kept;
use notes::Notes;
use own::Own;
pub use secrets::Secrets;
use settings::Earlier;
pub use settings::{Way, proxy};
pub use whole::replace_file;
use writer::Job;

/// Where the files go.
#[derive(Clone, Debug)]
pub struct Dirs {
    /// Holds `settings.toml`.
    pub config: PathBuf,
    /// Holds `library.db`.
    pub data: PathBuf,
    /// The directory of the C++ version's `library.json`, if that should be offered for import.
    /// It is only ever read.
    pub old: Option<PathBuf>,
}

impl Dirs {
    /// Holds the pictures that [`Edit::SetCover`] names. Those that no playlist and no earlier
    /// version of one has any more are removed at each start.
    pub fn covers(&self) -> PathBuf {
        self.data.join("covers")
    }
}

/// Why something could not be read or saved.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// A file or directory.
    #[error("{0}")]
    File(#[from] std::io::Error),
    /// The database.
    #[error("{}", tr!("the library could not be read or saved: {error}", error = .0))]
    Database(#[from] rusqlite::Error),
    /// A song or a list inside the database.
    #[error("{}", tr!("a row in the library is not what it should be: {error}", error = .0))]
    Row(#[from] serde_json::Error),
    /// The library was written by a later version.
    #[error("{}", tr!("the library belongs to a newer version of Sung"))]
    Newer,
    /// A library to import that is not one.
    #[error("{0}")]
    Import(&'static str),
    /// There is no room for more of something.
    #[error("{0}")]
    Full(&'static str),
}

impl StoreError {
    /// What a person is told while Sung runs: that something was not saved, and why.
    fn unsaved(&self) -> String {
        let is_full = match self {
            Self::File(error) => matches!(
                error.kind(),
                std::io::ErrorKind::StorageFull | std::io::ErrorKind::QuotaExceeded
            ),
            Self::Database(error) => {
                error.sqlite_error_code() == Some(rusqlite::ErrorCode::DiskFull)
            }
            _ => false,
        };
        if is_full {
            return tr!("The disk is full, so what changes now is not saved").to_owned();
        }
        match self {
            Self::File(error) => {
                let said = error.to_string();
                // The number of an error of the system says nothing to a person.
                let said = said.split(" (os error ").next().unwrap_or_default();
                tr!("That could not be saved: {error}", error = said)
            }
            Self::Database(error) => tr!("The library could not be saved: {error}", error),
            other => other.to_string(),
        }
    }
}

/// How the player was left.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedPlayer {
    /// Where in the current song.
    #[serde(deserialize_with = "place")]
    pub position: Duration,
    /// 0 to 1.
    pub volume: f32,
    /// Silenced.
    pub muted: bool,
    /// What happens at the end.
    pub repeat: Repeat,
    /// The order the queue had before it was shuffled, as row keys. `None` while not shuffled.
    pub unshuffled: Option<Vec<u64>>,
}

/// Reads a place in a song. Nothing is played beyond the longest one, and calculating with more
/// could end the program at each start.
fn place<'a, D: Deserializer<'a>>(from: D) -> Result<Duration, D::Error> {
    Ok(Duration::deserialize(from)?.min(Track::LONGEST))
}

impl Default for SavedPlayer {
    fn default() -> Self {
        Self {
            position: Duration::ZERO,
            volume: 0.7,
            muted: false,
            repeat: Repeat::Off,
            unshuffled: None,
        }
    }
}

/// Everything there was on disk at the start.
#[derive(Clone, Debug)]
pub struct Saved {
    /// What the person chose.
    pub settings: Settings,
    /// Their music.
    pub library: Arc<Library>,
    /// Every song of it.
    pub songs: Songs,
    /// The person's files.
    pub files: Files,
    /// The queue.
    pub queue: Queue,
    /// The rest of the player.
    pub player: SavedPlayer,
    /// See [`Store::save_trims`].
    pub trims: Vec<(TrackId, f32)>,
    /// See [`Store::save_marks`].
    pub marks: Vec<(TrackId, Duration)>,
    /// See [`Store::save_follows`].
    pub follows: SavedFollows,
    /// See [`Store::save_films`].
    pub films: Vec<(TrackId, Option<String>)>,
    /// See [`Store::save_finds`].
    pub finds: Vec<(TrackId, SavedFind)>,
    /// See [`Store::save_listens`].
    pub listens: Vec<SavedListen>,
    /// See [`Store::save_home`].
    pub home: Option<SavedHome>,
    /// See [`Store::save_sight`].
    pub sight: Option<Sight>,
    /// See [`Store::save_place`].
    pub place: Option<Place>,
    /// What was wrong with the files, in words for the person. Their data is still there.
    pub trouble: Vec<String>,
}

/// A file of the person's own, as it was read.
#[derive(Clone, Debug, PartialEq)]
pub struct OwnFile {
    /// Where it is.
    pub path: PathBuf,
    /// Tells it from the same file after a change.
    pub stamp: String,
    /// The song. Its id is that of the song it is known as.
    pub track: Track,
    /// What it says beyond that.
    pub tags: Tags,
    /// Somebody named it, so it comes back if it was taken out.
    pub by_hand: bool,
}

/// A file that is known: where it is, the song, its stamp, and whether it was gone.
pub type KnownFile = (PathBuf, TrackId, String, bool);

/// What a look through the folders found out about files that were known.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    /// Songs whose file is not there any more.
    pub gone: Vec<TrackId>,
    /// Songs whose file is there again.
    pub back: Vec<TrackId>,
    /// Folders that are not there now. The others are.
    pub absent: Vec<PathBuf>,
}

/// One time a song was played.
#[derive(Clone, Debug)]
pub struct Play {
    /// The song.
    pub track: Arc<Track>,
    /// When it began.
    pub at: SystemTime,
    /// How much was heard.
    pub listened: Duration,
    /// Whether it reached its end.
    pub finished: bool,
}

/// Words and timing the person chose for a song.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SavedLyrics {
    /// The text of an LRC file.
    pub text: Option<String>,
    /// How much later, in milliseconds, the words should come.
    pub shift: i32,
}

/// What a search for the cover of a song found.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedFind {
    /// When, in seconds since 1970.
    pub at: u64,
    /// The cover of its album.
    pub art: Option<Art>,
    /// Whether a film was looked for as well.
    pub looked: bool,
    /// The album whose film it is, by its number in the shop.
    pub film: Option<u64>,
}

/// Home as the catalogue showed it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedHome {
    /// When, in seconds since 1970.
    pub at: u64,
    /// Its shelves.
    pub shelves: Arc<[Shelf]>,
}

/// How large the window was drawn, in points, and at how many pixels a point.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sight {
    /// Its width.
    pub width: f32,
    /// Its height.
    pub height: f32,
    /// The pixels of a point.
    pub scale: f32,
}

impl Sight {
    /// Whether a window can be like that. What is read may come out of a damaged file.
    pub fn is_sound(&self) -> bool {
        let side = 1.0..=16_384.0;
        side.contains(&self.width)
            && side.contains(&self.height)
            && (0.25..=16.0).contains(&self.scale)
    }
}

/// Where the window was, in pixels of the desktop.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    /// The upper left corner of its frame.
    pub at: (i32, i32),
    /// The size of its content.
    pub size: (u32, u32),
    /// The pixels of a point there.
    pub scale: f64,
    /// Whether it filled the screen, and would have gone back to the rest of this.
    pub is_maximized: bool,
}

impl Place {
    /// Whether a window can be there. What is read may come out of a damaged file.
    pub fn is_sound(&self) -> bool {
        let side = 1..=65_536;
        side.contains(&self.size.0)
            && side.contains(&self.size.1)
            && (0.25..=16.0).contains(&self.scale)
    }
}

/// A song that was listened to, as long as others have not been told.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedListen {
    /// When it began, in seconds since 1970.
    pub at: u64,
    /// Its title.
    pub title: String,
    /// Whoever made it.
    pub artist: String,
    /// The album it is on.
    pub album: Option<String>,
    /// How long it is.
    pub seconds: Option<u64>,
}

/// How loud a song is, as measured.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loudness {
    /// Integrated loudness in LUFS.
    pub integrated: f32,
    /// The true peak in dBTP.
    pub peak: f32,
}

/// How a song begins and how it ends, as measured.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Edges {
    /// The silence before its first sound.
    pub before: Duration,
    /// How long from there until it is as loud as it is.
    pub rises: Duration,
    /// How long it takes from its last loud moment to its last sound.
    pub fades: Duration,
    /// The silence after that.
    pub after: Duration,
}

/// Every song that is liked, in a playlist or a file of the person's own, ordered by id.
pub type Songs = Arc<[Arc<Track>]>;

/// A queue to put away, or as it comes back.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedSession {
    /// The queue.
    pub queue: Queue,
    /// The place, the order from before a shuffle and what happens at the end.
    pub player: SavedPlayer,
    /// How fast it played, in percent.
    pub speed: u16,
    /// Whether similar songs followed.
    pub autoplay: bool,
}

/// A change to playlists or likes that was made, for telling the person and for taking it back.
#[derive(Clone, Debug, PartialEq)]
pub struct Edited {
    /// The playlist.
    pub id: CollectionId,
    /// Its title now.
    pub title: Arc<str>,
    /// What was done.
    pub what: What,
    /// What to give to [`Store::take_back`]. `None` if the playlist is what it was.
    pub version: Option<u64>,
}

impl Edited {
    fn liked(what: What) -> Self {
        Self {
            id: CollectionId {
                kind: CollectionKind::Liked,
                id: "liked".into(),
            },
            title: "Liked songs".into(),
            what,
            version: None,
        }
    }
}

/// What an edit did.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// Songs were added.
    Added {
        /// How many.
        songs: usize,
        /// Those that were left out, because they are in it already.
        there: Vec<Arc<Track>>,
    },
    /// So many songs were removed.
    Removed(usize),
    /// Songs were moved.
    Moved,
    /// The title is another.
    Renamed,
    /// It has another picture.
    Covered,
    /// It is an earlier version again.
    Restored,
    /// The rules or the title are others than these.
    Smart(Smart),
    /// So many songs were liked that were not.
    Liked(usize),
    /// These are no longer liked. With each is when it was liked, for [`Store::like_again`].
    Unliked(Vec<(Arc<Track>, i64)>),
}

/// What a file from another computer brought.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Brought {
    /// Songs that were not liked before.
    pub liked: usize,
    /// Playlists that were not there, with those that fill themselves.
    pub playlists: usize,
    /// Whom somebody followed there. They are not taken in yet.
    pub follows: Vec<Collection>,
    /// The settings with those from the file where nothing had been chosen here.
    pub settings: Settings,
}

/// What the library knows about a song beyond the song itself.
#[derive(Clone, Debug, PartialEq)]
pub struct About {
    /// The song.
    pub track: Arc<Track>,
    /// What its source said about it.
    pub tags: Tags,
    /// How loud it is.
    pub loudness: Option<Loudness>,
    /// How often it was played.
    pub plays: u32,
    /// When it was played last, if that is known.
    pub last_played: Option<SystemTime>,
}

/// What came of a write.
#[derive(Clone, Debug)]
pub enum Event {
    /// The library changed. Parts that did not are the same `Arc`.
    Library(Arc<Library>, Songs),
    /// A playlist was edited.
    Edited(Edited),
    /// What [`Store::statistics`], [`Store::calendar`] and [`Store::about`] say may be different.
    Counted,
    /// A file from another computer was added.
    Brought(Brought),
    /// The library was written into this file.
    Exported(PathBuf),
    /// The person's files changed, or their folders. The library follows.
    Files(Box<Files>),
    /// These songs were known and are written differently now, or their files are elsewhere.
    Renewed(Vec<Arc<Track>>),
    /// The songs or the title of this playlist changed.
    Playlist(Playlist),
    /// An old library was copied.
    Imported(Report),
    /// When the settings were kept that can be gone back to, the latest first.
    KeptSettings(Arc<[u64]>),
    /// Something could not be saved, in words for the person.
    Failed(String),
}

/// The library and the settings on disk. Dropping it saves what is waiting and joins its thread.
#[derive(Debug)]
pub struct Store {
    /// Before the writer, so that this is closed when that closes: the last connection to close
    /// brings the changes from the file beside the library into it, and one that cannot write
    /// leaves them there.
    reader: Mutex<Connection>,
    /// Another for what takes long, so that nobody waits for that.
    counter: Mutex<Connection>,
    /// What a search in files looks through.
    index: Mutex<Index>,
    /// The songs of the library as the last [`Event::Library`] told them.
    own: Arc<Mutex<Own>>,
    earlier: Earlier,
    writing: Writing,
}

/// The way to the writer, and its thread. Dropping it waits until everything is written.
#[derive(Debug)]
struct Writing {
    jobs: Option<Sender<Job>>,
    thread: Option<JoinHandle<()>>,
}

impl Store {
    /// Opens the files, making them if they are missing, and starts the writer. `changed` is
    /// called on the writer's thread and must not block it for long.
    ///
    /// Fails only when the directories cannot be written or the library is from a later version.
    pub fn open(
        dirs: &Dirs,
        changed: impl Fn(Event) + Send + 'static,
    ) -> Result<(Self, Saved), StoreError> {
        let mut trouble = Vec::new();
        for directory in [&dirs.config, &dirs.data] {
            // Nobody else on this computer has to know what somebody listens to. One that is
            // there already keeps the rights it was given.
            whole::make_private(directory)?;
        }
        let path = dirs.data.join("library.db");
        let choices = dirs.config.join(settings::NAME);
        let earlier = Earlier(dirs.config.join(settings::EARLIER));
        let is_first = !path.exists() && !choices.exists();
        let (mut settings, mut file) =
            settings::SettingsFile::open(choices, &earlier, &mut trouble)?;
        // For all that is said from here on.
        sung_language::choose(settings.language);
        if is_first {
            // Written at once: somebody who closes the first steps sees them again.
            settings.welcomed = false;
            file.save(&settings)?;
        }
        let mut connection = schema::open(&path, &mut trouble)?;
        let read = |connection: &Connection| {
            // Without its picture a playlist is still a playlist.
            let _ = playlists::find_covers(connection, &dirs.covers());
            let kept = Kept::read(connection, dirs.old.clone())?;
            let (queue, player) = library::read_player(connection, &kept.own.lock())?;
            let notes = Notes::read(connection)?;
            Ok((kept, queue, player, files::view(connection)?, notes))
        };
        let mend = |connection: &Connection| {
            let (copy, gone) = mend::mend(connection, &path)?;
            Ok((read(connection)?, copy, gone))
        };
        let (kept, queue, player, files, notes) = match read(&connection) {
            Err(error) if schema::is_damage(&error) => match mend(&connection) {
                Ok((all, copy, gone)) => {
                    trouble.push(tr!(
                        "Damaged entries left out: {count}. The library with them is kept as {file}.",
                        count = gone,
                        file = schema::name_of(&copy)
                    ));
                    all
                }
                Err(error) if schema::is_damage(&error) => {
                    // It is closed first, so that nothing is written into what is put aside.
                    drop(connection);
                    connection = schema::begin_anew(&path, &mut trouble)?;
                    match read(&connection) {
                        // A row that came along is one of those that make no sense.
                        Err(error) if schema::is_damage(&error) => mend(&connection)?.0,
                        other => other?,
                    }
                }
                Err(error) => return Err(error),
            },
            other => other?,
        };
        let reader = schema::reader(&path)?;
        stale::watch(&connection)?;
        let (library, own) = (Arc::clone(&kept.library), Arc::clone(&kept.own));
        let songs = Arc::clone(&own.lock().songs);
        let home = library::passing_note(&connection, library::HOME)?;
        let sight = library::passing_note(&connection, library::SIGHT)?.filter(Sight::is_sound);
        let place = library::passing_note(&connection, library::PLACE)?.filter(Place::is_sound);
        let (jobs, inbox) = channel();
        let writer = writer::Writer {
            connection,
            settings: file,
            earlier: earlier.clone(),
            covers: dirs.covers(),
            kept,
            saved: None,
            changed: Box::new(changed),
            owed: None,
            took: Duration::ZERO,
        };
        let thread = std::thread::Builder::new()
            .name("store".into())
            .spawn(move || writer.run(&inbox))?;
        let store = Self {
            reader: Mutex::new(reader),
            counter: Mutex::new(schema::reader(&path)?),
            index: Mutex::default(),
            own,
            earlier,
            writing: Writing {
                jobs: Some(jobs),
                thread: Some(thread),
            },
        };
        let saved = Saved {
            settings,
            library,
            songs,
            files,
            queue,
            player,
            trims: notes.trims,
            marks: notes.marks,
            follows: notes.follows,
            films: notes.films,
            finds: notes.finds,
            listens: notes.listens,
            home,
            sight,
            place,
            trouble,
        };
        Ok((store, saved))
    }

    /// Changes the library.
    pub fn edit(&self, edit: Edit) {
        self.send(Job::Edit(edit));
    }

    /// Takes back [`Edit::DeletePlaylist`]. A deleted playlist is kept until the next start.
    pub fn undelete(&self, id: CollectionId) {
        self.send(Job::Undelete(id));
    }

    /// Takes back an edit that said it left this version behind. No event says so.
    pub fn take_back(&self, id: CollectionId, version: u64) {
        self.send(Job::TakeBack(id, version));
    }

    /// Takes back [`What::Unliked`].
    pub fn like_again(&self, songs: Vec<(Arc<Track>, i64)>) {
        self.send(Job::LikeAgain(songs));
    }

    /// Takes back [`What::Smart`].
    pub fn restore_smart(&self, smart: Smart) {
        self.send(Job::RestoreSmart(smart));
    }

    /// Puts a queue away under a name.
    pub fn save_session(&self, name: Arc<str>, session: SavedSession) {
        self.send(Job::SaveSession(None, Some(name), Box::new(session)));
    }

    /// Puts a queue away in place of the one with this id.
    pub fn update_session(&self, id: u64, session: SavedSession) {
        self.send(Job::SaveSession(Some(id), None, Box::new(session)));
    }

    /// Gives a queue that was put away another name.
    pub fn rename_session(&self, id: u64, name: Arc<str>) {
        self.send(Job::RenameSession(id, name));
    }

    /// Forgets a queue that was put away.
    pub fn delete_session(&self, id: u64) {
        self.send(Job::DeleteSession(id));
    }

    /// A queue that was put away. It stays there.
    pub fn session(&self, id: u64) -> Result<Option<SavedSession>, StoreError> {
        sessions::read(&self.reader.lock(), id)
    }

    /// Forgets one search.
    pub fn forget_search(&self, query: Arc<str>) {
        self.send(Job::ForgetSearch(query));
    }

    /// Forgets which songs were played last. They still count.
    pub fn clear_history(&self) {
        self.send(Job::ClearHistory);
    }

    /// Forgets what was counted. The songs played last are still listed.
    pub fn clear_statistics(&self) {
        self.send(Job::ClearStatistics);
    }

    /// Keeps what a source says about songs. Of songs the library does not know, this is
    /// forgotten at the next start.
    pub fn keep_tags(&self, tags: Vec<(TrackId, Tags)>) {
        self.send(Job::Tags(tags));
    }

    /// Writes the library into a file that [`Self::import`] reads on another computer.
    pub fn export(&self, file: PathBuf, settings: Arc<Settings>) {
        self.send(Job::Export(file, settings));
    }

    /// Adds what such a file holds. `settings` are those of now.
    pub fn import(&self, file: PathBuf, settings: Arc<Settings>) {
        self.send(Job::Bring(file, settings));
    }

    /// What was listened to in a time. Takes up to a tenth of a second with a large library, so
    /// do not call it where somebody waits. The same goes for the ones below.
    pub fn statistics(&self, span: Span) -> Result<Statistics, StoreError> {
        counted::statistics(&self.counter.lock(), span)
    }

    /// The days of the last year.
    pub fn calendar(&self) -> Result<Calendar, StoreError> {
        counted::calendar(&self.counter.lock())
    }

    /// What a playlist was before, the last first.
    pub fn versions(&self, id: &CollectionId) -> Result<Vec<Version>, StoreError> {
        playlists::versions(&self.counter.lock(), id)
    }

    /// What the library knows about its songs, for the columns of a list.
    pub fn table(&self) -> Result<Table, StoreError> {
        table::read(&self.counter.lock())
    }

    /// What is known about a song. `None` if the library does not know it.
    pub fn about(&self, id: &TrackId) -> Result<Option<About>, StoreError> {
        tags::about(&self.counter.lock(), id)
    }

    /// Looks through a folder from now on, which whoever calls has to do. It is refused with
    /// [`Event::Failed`] if it is within another one. Those within it are now part of it.
    pub fn add_folder(&self, path: PathBuf) {
        self.send(Job::AddFolder(path));
    }

    /// Forgets a folder and the files in it. Songs that are also liked or in a playlist stay
    /// there.
    pub fn remove_folder(&self, path: PathBuf) {
        self.send(Job::RemoveFolder(path));
    }

    /// Keeps files that were read, in place of what was known about them.
    pub fn keep_files(&self, files: Vec<OwnFile>) {
        self.send(Job::KeepFiles(files));
    }

    /// Keeps what became of known files.
    pub fn mark_files(&self, marks: Marks) {
        self.send(Job::MarkFiles(marks));
    }

    /// Takes songs out of the person's files, or puts them back. Another look does not bring them
    /// back.
    pub fn hide_files(&self, ids: Vec<TrackId>, hide: bool) {
        self.send(Job::HideFiles(ids, hide));
    }

    /// The folders to look through.
    pub fn folders(&self) -> Result<Vec<PathBuf>, StoreError> {
        files::folders(&self.counter.lock())
    }

    /// Every known file: its path, its song, its stamp and whether it was gone. Those that were
    /// taken out are among them, so that they are not taken for new. Blocks until everything that
    /// was asked for before is written, so call it from a worker thread.
    pub fn files(&self) -> Result<Vec<KnownFile>, StoreError> {
        let (known, answer) = channel();
        self.send(Job::KnownFiles(known));
        // Nobody answers only if the writing has ended, and then nobody asks.
        answer.recv().unwrap_or_else(|_| Ok(Vec::new()))
    }

    /// A part of the person's files. `None` for one that files do not have.
    pub fn browse_files(&self, view: View) -> Result<Option<SearchResults>, StoreError> {
        files::browse(&self.counter.lock(), &self.own, view)
    }

    /// Looks for words in the person's files.
    pub fn find_files(
        &self,
        words: &str,
        filter: SearchFilter,
    ) -> Result<SearchResults, StoreError> {
        files::find(
            &self.counter.lock(),
            &self.own,
            &mut self.index.lock(),
            words,
            filter,
        )
    }

    /// Records that a song was played.
    pub fn played(&self, play: Play) {
        self.send(Job::Played(play));
    }

    /// Records that a group was played, for "Jump back in".
    pub fn opened(&self, collection: Collection) {
        self.send(Job::Opened(collection));
    }

    /// Records a search.
    pub fn searched(&self, query: Arc<str>) {
        self.send(Job::Searched(query));
    }

    /// Forgets the searches.
    pub fn clear_searches(&self) {
        self.send(Job::ClearSearches);
    }

    /// Saves the queue and the player. Only the latest of several waiting ones is written.
    pub fn save_queue(&self, queue: Queue, player: SavedPlayer) {
        self.send(Job::Queue(queue, player));
    }

    /// Saves the player when the queue is unchanged.
    pub fn save_player(&self, player: SavedPlayer) {
        self.send(Job::Player(player));
    }

    /// Saves how much louder or quieter than they are the person wants some songs, in decibels.
    /// Replaces what was saved before, so the caller sees to it that there is an end to it.
    pub fn save_trims(&self, trims: &[(TrackId, f32)]) {
        self.note(library::TRIMS, trims);
    }

    /// Saves where long recordings were left. Replaces what was saved before, so the caller sees
    /// to it that there is an end to it.
    pub fn save_marks(&self, marks: &[(TrackId, Duration)]) {
        self.note(library::MARKS, marks);
    }

    /// Keeps the text of a file with the words of a song, or forgets it. All of them together may
    /// have 8 MB; one too many is not kept, and [`Event::Failed`] says so.
    pub fn save_words(&self, id: TrackId, text: Option<String>) {
        self.send(Job::Words(id, text));
    }

    /// Keeps by how many milliseconds the words of a song come later than they say.
    pub fn save_shift(&self, id: TrackId, by: i32) {
        self.send(Job::Shift(id, by));
    }

    /// Saves which file moves the cover of a song, or `None` for "it stands still". Replaces what
    /// was saved before, so the caller sees to it that there is an end to it.
    pub fn save_films(&self, films: &[(TrackId, Option<String>)]) {
        self.note(library::FILMS, films);
    }

    /// Saves which covers were found for songs. Replaces what was saved before, so the caller sees
    /// to it that there is an end to it.
    pub fn save_finds(&self, finds: &[(TrackId, SavedFind)]) {
        self.note(library::FINDS, finds);
    }

    /// Saves what others have to be told yet. Replaces what was saved before, so the caller sees to
    /// it that there is an end to it.
    pub fn save_listens(&self, listens: &[SavedListen]) {
        self.note(library::LISTENS, listens);
    }

    /// Saves what Home shows, in place of what was saved before.
    pub fn save_home(&self, home: &SavedHome) {
        self.note(library::HOME, home);
    }

    /// Saves how the window was drawn, for the next one to be ready for that.
    pub fn save_sight(&self, sight: Sight) {
        self.note(library::SIGHT, sight);
    }

    /// Saves where the window is, for the next one to open there.
    pub fn save_place(&self, place: Place) {
        self.note(library::PLACE, place);
    }

    fn note(&self, name: &'static str, value: impl Serialize) {
        // Lists of texts and numbers can always be written.
        if let Ok(value) = serde_json::to_value(value) {
            self.send(Job::Note(name, value));
        }
    }

    /// Saves the settings.
    pub fn set(&self, settings: Settings) {
        self.send(Job::Settings(settings));
    }

    /// Keeps these settings to go back to, unless they are those that were kept last. The last
    /// seven stay.
    pub fn keep_settings(&self, settings: Arc<Settings>) {
        self.send(Job::KeepSettings(settings));
    }

    /// The settings that were kept at a time [`Event::KeptSettings`] told.
    pub fn settings_of(&self, at: u64) -> Result<Settings, StoreError> {
        self.earlier.read(at)
    }

    /// Copies the C++ version's library from the directory that holds its `library.json`. What
    /// is already here stays as it is, so doing it twice adds nothing.
    pub fn import_old(&self, directory: PathBuf) {
        self.send(Job::Import(directory));
    }

    /// The content of a group kept here: a playlist, the liked songs, or an album or artist only
    /// known from songs in the library. `None` for one that has to be asked for elsewhere.
    pub fn collection(&self, id: &CollectionId) -> Result<Option<PageBody>, StoreError> {
        library::collection(&self.reader.lock(), &self.own, id)
    }

    /// The person's own words and timing for a song.
    pub fn lyrics(&self, id: &TrackId) -> Result<SavedLyrics, StoreError> {
        library::lyrics(&self.reader.lock(), id)
    }

    /// Keeps how loud a song is. The latest 20,000 songs are kept, about 1 MB.
    pub fn keep_loudness(&self, id: TrackId, loudness: Loudness) {
        self.send(Job::Loudness(id, loudness));
    }

    /// How loud a song is, if that was measured.
    pub fn loudness(&self, id: &TrackId) -> Result<Option<Loudness>, StoreError> {
        loudness::read(&self.reader.lock(), id)
    }

    /// Keeps how a song begins and ends, for as many songs.
    pub fn keep_edges(&self, id: TrackId, edges: Edges) {
        self.send(Job::Edges(id, edges));
    }

    /// How a song begins and ends, if that was measured.
    pub fn edges(&self, id: &TrackId) -> Result<Option<Edges>, StoreError> {
        loudness::edges(&self.reader.lock(), id)
    }

    fn send(&self, job: Job) {
        // The writer only ends when this handle does, so there is always someone to receive it.
        if let Some(jobs) = &self.writing.jobs {
            let _ = jobs.send(job);
        }
    }
}

impl Drop for Writing {
    fn drop(&mut self) {
        drop(self.jobs.take());
        if let Some(thread) = self.thread.take() {
            // A panic there was already reported by the panic hook.
            let _ = thread.join();
        }
    }
}

/// Milliseconds since 1970, the form every time takes in the database.
fn millis(at: SystemTime) -> i64 {
    at.duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|passed| i64::try_from(passed.as_millis()).ok())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_disk_is_named_whatever_was_to_be_saved() {
        const FULL: &str = "The disk is full, so what changes now is not saved";
        // The numbers of the system for it, and for something that may not be written.
        let (full, denied) = if cfg!(windows) { (112, 5) } else { (28, 13) };
        let of_file = |number| StoreError::from(std::io::Error::from_raw_os_error(number));
        assert_eq!(of_file(full).unsaved(), FULL);
        let library = Connection::open_in_memory().unwrap();
        library
            .execute_batch("CREATE TABLE song (id); PRAGMA max_page_count = 2;")
            .unwrap();
        let error = library
            .execute("INSERT INTO song VALUES (zeroblob(100000))", [])
            .unwrap_err();
        assert_eq!(StoreError::from(error).unsaved(), FULL);
        // Another reason is said without its number.
        let said = of_file(denied).unsaved();
        assert!(said.starts_with("That could not be saved: "), "{said}");
        assert!(
            said.contains("denied") && !said.contains("os error"),
            "{said}"
        );
    }
}
