//! What the interface asks for. Sending one never waits: the answer is a later
//! [`Snapshot`](crate::Snapshot).

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crate::{
    Collection, CollectionId, Explore, FolderEdit, MovingChoice, Origin, Question, Repeat, Rules,
    Secret, Setting, Source, Track, TrackId, Unwanted,
};

/// Which results a search shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SearchFilter {
    /// A little of everything.
    #[default]
    All,
    /// Songs.
    Songs,
    /// Albums.
    Albums,
    /// Artists.
    Artists,
    /// Playlists.
    Playlists,
    /// The songs in music videos and recordings of concerts. The online catalogue only.
    Videos,
    /// Podcasts: shows as playlists and their episodes as songs. The online catalogue only.
    Podcasts,
}

/// A page whose content has to be fetched or gathered.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PageRequest {
    /// The shelves on Home.
    Home,
    /// Results for some words.
    Search {
        /// What was typed, trimmed. Never empty.
        query: Arc<str>,
        /// Which results.
        filter: SearchFilter,
    },
    /// An album, a playlist, an artist or the liked songs.
    Collection(CollectionId),
    /// What a connected source holds, answered with [`PageBody::Search`](crate::PageBody::Search)
    /// in which only the lists that the view is about are filled.
    Browse {
        /// Whose.
        source: Source,
        /// Which part.
        view: View,
    },
    /// Results for some words from one connected source, answered as [`PageRequest::Search`] is.
    Find {
        /// Where to look.
        source: Source,
        /// What was typed, trimmed. Never empty.
        query: Arc<str>,
        /// Which results. [`SearchFilter::All`] is songs, albums and artists.
        filter: SearchFilter,
    },
    /// Matches in the person's own music, answered at once and as [`PageRequest::Search`] is:
    /// at most 8 songs and 4 of each other kind.
    Own {
        /// What was typed, trimmed. Never empty.
        query: Arc<str>,
    },
    /// What the online catalogue has for everybody.
    Explore(Explore),
}

/// A part of what a source holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum View {
    /// Its albums.
    Albums,
    /// Its artists.
    Artists,
    /// Its playlists.
    Playlists,
    /// Songs to find something new in: the chart of Apple Music, or a hundred songs of a server
    /// by chance, others each time.
    Discover,
    /// All of its songs. The person's own files only.
    Songs,
    /// Its kinds of music, in [`SearchResults::playlists`](crate::SearchResults::playlists). See
    /// [`CollectionId::is_genre`]. Not Apple Music.
    Genres,
    /// The folders that have music in them, in the same list. See [`CollectionId::is_folder`].
    /// The person's own files only.
    Folders,
    /// The songs that are liked there. Servers only.
    Liked,
}

/// When the music should stop by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SleepAfter {
    /// Never. Takes back what was chosen before.
    Off,
    /// After so many minutes, at most a day.
    Minutes(u16),
    /// The next time the clock on the wall shows so many minutes past midnight.
    Clock(u16),
    /// At the end of the current song.
    Song,
    /// At the end of the queue. Songs are not added by themselves then, and it does nothing while
    /// the queue repeats, so do not offer it there.
    Queue,
}

/// The part of a picture that becomes a cover: a square.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crop {
    /// Where its middle is across the picture, 0 to 1.
    pub x: f32,
    /// Where its middle is down the picture, 0 to 1.
    pub y: f32,
    /// How much smaller than the largest square it is, 1 to 3.
    pub zoom: f32,
}

impl Default for Crop {
    fn default() -> Self {
        Self {
            x: 0.5,
            y: 0.5,
            zoom: 1.0,
        }
    }
}

/// Something that can be emptied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clearing {
    /// The songs played lately.
    History,
    /// What was counted: [`Statistics`](crate::Statistics) and the calendar.
    Statistics,
    /// Songs kept on the disk. The one that plays stays.
    Songs,
    /// Pictures kept on the disk.
    Pictures,
}

/// A change to the library. Every change to a playlist can be undone, and what it was is kept as
/// a version.
#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    /// Like or unlike a song. One of a server is liked there.
    Like(Arc<Track>, bool),
    /// Like or unlike several.
    LikeAll(Vec<Arc<Track>>, bool),
    /// Make a playlist holding these songs.
    CreatePlaylist {
        /// Its title.
        title: Arc<str>,
        /// Its first songs.
        tracks: Vec<Arc<Track>>,
    },
    /// Rename a playlist.
    RenamePlaylist {
        /// Which.
        id: CollectionId,
        /// The new title.
        title: Arc<str>,
    },
    /// Delete a playlist. Undone with [`Command::Undo`].
    DeletePlaylist(CollectionId),
    /// Add songs to the end of a playlist. Those that are in it already are left out, and a
    /// notice offers to add them as well.
    AddToPlaylist {
        /// Which.
        id: CollectionId,
        /// The songs.
        tracks: Vec<Arc<Track>>,
    },
    /// The same with those that are in it already.
    AddAgain {
        /// Which.
        id: CollectionId,
        /// The songs.
        tracks: Vec<Arc<Track>>,
    },
    /// Remove several songs of a playlist at once.
    RemoveRows {
        /// Which.
        id: CollectionId,
        /// The places, from 0, and the song expected at each. Where another is by now, nothing
        /// happens.
        rows: Vec<(usize, TrackId)>,
    },
    /// Move several songs of a playlist together, in the order they have.
    MoveRows {
        /// Which.
        id: CollectionId,
        /// The places, from 0, and the song expected at each.
        rows: Vec<(usize, TrackId)>,
        /// Where the first goes, counted after all of them are taken out.
        to: usize,
    },
    /// Make a playlist what it was before. See [`Question::Versions`].
    RestoreVersion {
        /// Which.
        id: CollectionId,
        /// See [`Version::id`](crate::Version::id).
        version: u64,
    },
    /// Give a playlist a picture of the person's own: PNG, JPEG or WebP, at most 32 MB and 32
    /// megapixels. A small copy is kept.
    SetCover {
        /// Which.
        id: CollectionId,
        /// The picture.
        file: PathBuf,
        /// The part of it.
        crop: Crop,
    },
    /// Give a playlist back the picture it has by itself.
    RemoveCover(CollectionId),
    /// Make a playlist that fills itself, or change its title and rules. There are at most
    /// [`Smart::MOST`](crate::Smart::MOST).
    SaveSmart {
        /// `None` makes a new one.
        id: Option<CollectionId>,
        /// Its title.
        title: Arc<str>,
        /// What its songs have to be like.
        rules: Rules,
    },
    /// Leave a song or an artist out of what plays by itself, or let it back in. At most
    /// [`Unwanted::MOST`].
    Avoid(Unwanted, bool),
    /// Rate a song, 1 to 5, or 0 to take that back. On the server it is from as well, if that is
    /// Subsonic; see
    /// [`Server::rates`](crate::Server::rates).
    Rate(Arc<Track>, u8),
    /// Make a playlist on the server. It takes songs of that server only, as every playlist there
    /// does; the others are left out, and a notice says how many. The other changes work there as
    /// they do here, but they cannot be undone and leave no versions, so ask before deleting one.
    CreateServerPlaylist {
        /// Its title, at most 120 letters.
        title: Arc<str>,
        /// Its first songs.
        tracks: Vec<Arc<Track>>,
    },
    /// Pin a group, or take the pin away.
    Pin(Collection, bool),
    /// Change the folders of the playlists.
    Folder(FolderEdit),
    /// Keep a group in the rail, or no longer.
    Rail(Collection, bool),
    /// Remove the song at a place in a playlist.
    RemoveFromPlaylist {
        /// Which.
        id: CollectionId,
        /// The place, from 0.
        index: usize,
        /// The song expected there. If another is there by now, nothing happens.
        track: TrackId,
    },
    /// Move a song within a playlist.
    MoveInPlaylist {
        /// Which.
        id: CollectionId,
        /// From this place.
        from: usize,
        /// To this place, counted after the song is taken out.
        to: usize,
    },
}

/// Everything the interface can ask the engine to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Replace the queue and play from `start`.
    Play {
        /// The new queue.
        tracks: Vec<Arc<Track>>,
        /// Where to begin, from 0.
        start: usize,
        /// How the songs came to be queued.
        origin: Origin,
    },
    /// Play a displayed list, expanding an unfiltered collection if it grew before handling.
    PlayFrom {
        /// The songs currently displayed.
        tracks: Vec<Arc<Track>>,
        /// Where to begin, from 0.
        start: usize,
        /// How the songs came to be queued.
        origin: Origin,
        /// The unfiltered source collection, if this came from one.
        collection: Option<CollectionId>,
    },
    /// Fetch a group and play it, shuffled or in order.
    PlayCollection {
        /// Which.
        id: CollectionId,
        /// In a random order.
        shuffle: bool,
    },
    /// Play a song and let songs like it follow.
    PlayRadio(Arc<Track>),
    /// Put songs straight after the current one.
    PlayNext(Vec<Arc<Track>>),
    /// Put songs at the end of the queue.
    Enqueue(Vec<Arc<Track>>),
    /// Put songs straight after a queue row, or after the current one if that comes later: nothing
    /// is put among what was played.
    PutAfter {
        /// The row's key.
        row: u64,
        /// The songs.
        tracks: Vec<Arc<Track>>,
    },
    /// Play the queue row with this key.
    PlayItem(u64),
    /// Play a song now and leave the rest of the queue as it is: it goes after the current song,
    /// or moves there if it is still to come.
    PlayNow(Arc<Track>),
    /// Take the queue row with this key out.
    RemoveItem(u64),
    /// Take several rows out at once. One undo brings all of them back.
    RemoveItems(Vec<u64>),
    /// Move a queue row to a place, counted after it is taken out.
    MoveItem {
        /// The row's key.
        key: u64,
        /// Its new place, from 0.
        to: usize,
    },
    /// Move several rows together, in the order they have now.
    MoveItems {
        /// The rows' keys.
        keys: Vec<u64>,
        /// Where the first goes, counted after all of them are taken out.
        to: usize,
    },
    /// Put the rows after the current one in a new order in which no two songs of one artist
    /// follow each other if that can be avoided. Undone like any change, unlike [`Command::Shuffle`].
    Spread,
    /// Empty the queue after the current song.
    ClearUpcoming,
    /// Play if paused, pause if playing. With an empty queue it goes on with what was heard last, or
    /// else with the liked songs, or else with what is in the library.
    Toggle,
    /// Play if paused. Unlike [`Command::Toggle`] it can be asked twice.
    Resume,
    /// Pause.
    Pause,
    /// Hear the sound without [`Settings::sound`](crate::Settings::sound) while this is on, to
    /// compare.
    Original(bool),
    /// Go to the next song.
    Next,
    /// Go back: to the start of the song after three seconds, else to the song before.
    Previous,
    /// Go to a time in the current song.
    Seek(Duration),
    /// Set the volume, 0 to 1 as heard, not as amplitude.
    Volume(f32),
    /// Silence without losing the volume, or undo it.
    Mute(bool),
    /// Turn shuffle on or off.
    Shuffle(bool),
    /// Choose what happens at the end.
    Repeat(Repeat),
    /// Stop by itself later.
    Sleep(SleepAfter),
    /// Follows an artist or a podcast, or does so no more. See [`Follows`](crate::Follows).
    Follow(Collection, bool),
    /// Play one song louder or quieter than it is, now and whenever it plays: decibels from -12
    /// to 12, rounded to a half. 0 forgets it.
    Trim(TrackId, f32),
    /// Leave no trace of what is played and searched for until this is turned off or Sung ends.
    Private(bool),
    /// Look for Cider and use it, or try again.
    ConnectCider {
        /// Where it answers. `None` is where it was last, or where it is by itself.
        address: Option<Arc<str>>,
        /// The token made in Cider. `None` is the one from last time; an empty one is for a Cider
        /// that wants none.
        token: Option<Secret>,
    },
    /// Forget Cider, its address and its token.
    DisconnectCider,
    /// Sign in to a server, in place of the one there is, or try again.
    ConnectServer {
        /// [`Source::Subsonic`] or [`Source::Jellyfin`].
        source: Source,
        /// Where it is, with `http://` or `https://`.
        address: Arc<str>,
        /// The name there.
        user: Arc<str>,
        /// `None` tries again with what is kept. Jellyfin gives a key for it, and only that is
        /// kept; Subsonic has none, so the password is, where only the person can read it.
        password: Option<Secret>,
    },
    /// Forget the server and what lets us in. Its songs stay where they are in playlists.
    DisconnectServer,
    /// Show one part of what the server holds, or all of it.
    ChooseServerFolder(Option<Arc<str>>),
    /// Keep the queue on the server, for another player to go on with. Subsonic only, and only
    /// songs of that server.
    SendQueue,
    /// Play the queue that is kept on the server, from where it was.
    TakeQueue,
    /// Look through a folder for music from now on.
    AddFolder(PathBuf),
    /// Stop looking through a folder. Its songs leave the person's files, not the playlists, the
    /// likes or the disk.
    RemoveFolder(PathBuf),
    /// Add single files. A folder among them is added as [`Command::AddFolder`] does.
    AddFiles(Vec<PathBuf>),
    /// Look through the folders again.
    Rescan,
    /// Stop looking. What was read until then stays.
    StopScan,
    /// Say where the file of a song is now. The song stays the same in playlists, likes and
    /// counts.
    Locate {
        /// The song.
        id: TrackId,
        /// Its file.
        file: PathBuf,
    },
    /// Take songs out of the person's files. The files stay on the disk, and so do the songs in
    /// playlists and likes.
    ForgetFiles(Vec<TrackId>),
    /// Report what is listened to from now on, or try again.
    ConnectListens {
        /// Where to. `None` is where it was last, or [`Listens::ADDRESS`](crate::Listens).
        address: Option<Arc<str>>,
        /// The token of the person there. `None` is the one from last time.
        token: Option<Secret>,
    },
    /// Stop reporting, and forget the token and what waits to be sent.
    DisconnectListens,
    /// Try to send what waits now.
    SendListens,
    /// Use the cookies of a browser for the online catalogue: a file in the format of Netscape,
    /// of at most 2 MB. It is copied to where only the person can read it.
    UseCookies(PathBuf),
    /// Forget them.
    ForgetCookies,
    /// Make sure a page is loaded. Loading it twice is free.
    Open(PageRequest),
    /// Load the next rows of a page whose [`SearchResults::more`](crate::SearchResults::more)
    /// says that there are some. Asking twice is free.
    More(PageRequest),
    /// Load a page again after a failure.
    Retry(PageRequest),
    /// A page is no longer on screen and may be dropped.
    Close(PageRequest),
    /// Change the library.
    Edit(Edit),
    /// Change a setting.
    Set(Setting),
    /// Use the words in a file in the LRC format for a song, of at most 256 KB, whatever its
    /// source has. They are copied.
    UseLyrics {
        /// The song.
        track: Arc<Track>,
        /// The file.
        file: PathBuf,
    },
    /// Use these words for a song, out of [`Fact::Words`](crate::Fact::Words). An empty text is no
    /// words at all.
    TakeLyrics(Arc<Track>, Arc<str>),
    /// Forget such words, and the shift, so that the song has those of its source again.
    ForgetLyrics(TrackId),
    /// Move the words of a song in time, by so many milliseconds in all: at most
    /// [`Lyrics::SHIFT`](crate::Lyrics::SHIFT) either way, above 0 for later. 0 forgets it.
    ShiftLyrics(TrackId, i32),
    /// Look for the words of the current song again.
    RetryLyrics,
    /// Say what moves the cover of a song.
    MoveCover(Arc<Track>, MovingChoice),
    /// The computer runs on its battery, or no longer. The desktop says so where that is wanted.
    OnBattery(bool),
    /// Undo the last change to the queue or the library.
    Undo,
    /// Dismiss a notice.
    Dismiss(u64),
    /// Somebody is about to search the online catalogue. Nothing is asked of it yet.
    ExpectSearch,
    /// Forget what was searched for.
    ClearSearches,
    /// Forget one search.
    ForgetSearch(Arc<str>),
    /// Empty something. This cannot be undone, so ask first.
    Clear(Clearing),
    /// Ask for something about the library, and to be told when it changes. Asking twice is free.
    Ask(Question),
    /// The answer is no longer on screen.
    Unask(Question),
    /// Play the song with this id, as [`Target::Song`](crate::Target::Song) names it.
    PlayLink(Arc<str>),
    /// Play what an address leads to, or the first song that has the words: one of the library, or
    /// else one that is found online.
    PlayFound {
        /// The words, or the address.
        words: Arc<str>,
        /// Put it at the end of the queue instead.
        queue: bool,
    },
    /// Put the queue away under a name, with its place, speed, order, repeat and autoplay.
    SaveSession(Arc<str>),
    /// Save the queue in place of a session that is there.
    UpdateSession(u64),
    /// Play a session on from where it was. The queue it replaces can be had back with
    /// [`Command::Undo`].
    OpenSession(u64),
    /// Give a session another name.
    RenameSession(u64, Arc<str>),
    /// Forget a session.
    DeleteSession(u64),
    /// Write liked songs, playlists, pins and settings into one file.
    Export(PathBuf),
    /// Add what such a file holds to what is here. Nothing here is lost or changed.
    Import(PathBuf),
    /// Go back to the settings that were kept then, one of [`Snapshot::kept_settings`]. Those of
    /// now are kept as well.
    ///
    /// [`Snapshot::kept_settings`]: crate::Snapshot::kept_settings
    SettingsOf(u64),
    /// Every option as in [`Settings::usual`]. Those of now are kept as well, and it can be undone.
    ///
    /// [`Settings::usual`]: crate::Settings::usual
    UsualSettings,
    /// Write a playlist as M3U, for other players. It only holds the person's own files, and a
    /// notice says how many songs were left out.
    ExportPlaylist {
        /// Which.
        id: CollectionId,
        /// Where to.
        file: PathBuf,
    },
    /// Read a playlist in M3U. It only takes files on this computer.
    ImportPlaylist(PathBuf),
    /// Copy the library of the C++ version found at this path. That library is only read.
    ImportOld(PathBuf),
    /// Fetches the newest of the two libraries that read the online catalogue, which age with it. A
    /// message says what came of it. [`Snapshot::renewing`](crate::Snapshot::renewing) until then.
    Renew,
}
