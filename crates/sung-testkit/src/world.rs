//! Whole snapshots, one for each thing a screen can be asked to show.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use sung_model::{
    Album, AlbumRef, Cider, Clock, Collection, CollectionId, CollectionKind, Colour, Command,
    Device, Edit, Files, Folder, Follows, Library, LightUp, Link, Listens, Loadable, LyricLine,
    Lyrics, LyricsSource, More, Moving, MusicFolder, Notice, NoticeKind, Offer, Origin, Outlet,
    OwnColours, Page, PageBody, PageRequest, Player, Playlist, Problem, Queue, QueueItem, Repeat,
    Scan, SearchFilter, SearchResults, Server, ServerFolder, Setting, Settings, Shades, Shelf,
    Sleep, Snapshot, Source, Sources, StartPage, Status, Track, TrackId, Video, View,
};

use crate::songs::{album, artist, collection, playlist, track, tracks};
use crate::{facts, finds};

/// What a snapshot is an example of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum State {
    /// Everything loaded, a song playing.
    #[default]
    Playing,
    /// The same for somebody who follows artists and podcasts.
    Following,
    /// The same, paused.
    Paused,
    /// A song waiting for its first sound.
    Buffering,
    /// A song that cannot play.
    Failed,
    /// A song from an engine that has not said how long it is.
    UnknownLength,
    /// Nothing in the player.
    Idle,
    /// The first moments: no page and no library has arrived.
    Loading,
    /// A new person, with an old library that could be brought over.
    Empty,
    /// No network. Pages fail, what is saved stays.
    Offline,
    /// A search of which only the best match has arrived.
    Filling,
    /// A server's songs in the library, which this build cannot play.
    Unavailable,
    /// Something was removed and can be put back.
    Undo,
    /// Something went wrong that a person should know.
    Notice,
    /// Songs were added to a playlist that held some of them, and the notice offers more.
    Offer,
    /// Lyrics without times.
    PlainLyrics,
    /// No lyrics for this song.
    NoLyrics,
    /// Ten thousand liked songs.
    Large,
    /// Everything about how a song plays was changed: 1.25 times the speed, 3 dB louder, a
    /// crossfade of 6 seconds, the volume in steps of 2 and the music ending in 23 minutes.
    Tuned,
    /// A song in mono plays.
    Mono,
    /// Playlists in folders, one of them open and one without any, and an album in the rail.
    Filed,
    /// The music ends with this song.
    SleepSong,
    /// Nothing is remembered.
    Private,
    /// No songs are added and nothing repeats, so the end of the queue is known.
    Ending,
    /// The headphones were pulled out, which paused the music.
    Unplugged,
    /// Cider is asked for the first time.
    CiderConnecting,
    /// Cider was connected before and is not running.
    CiderAbsent,
    /// Cider wants another token.
    CiderRefused,
    /// Cider is connected, its pages are here, and a song of Apple Music plays.
    Cider,
    /// The same, with every page still on its way.
    CiderLoading,
    /// A server is asked for the first time.
    ServerConnecting,
    /// The server does not answer.
    ServerAbsent,
    /// The server does not know the name or the password.
    ServerRefused,
    /// A server is connected, its pages are here, and a song of it plays.
    Server,
    /// The same, with every page still on its way.
    ServerLoading,
    /// Two music folders, one of them gone with its disk, and songs whose file is gone.
    Files,
    /// The folders are being gone through.
    FilesLooking,
    /// New files are being read.
    FilesReading,
    /// Listens are reported, three wait to be sent, and cookies were brought.
    Listens,
    /// The token for the reports is wrong.
    ListensRefused,
    /// Sung was never used on this computer: nothing is there, and nobody was welcomed.
    New,
    /// The same, and nothing Sung works with is installed.
    Bare,
    /// Everything about how things look was changed: a colour of the person's own, compact rows,
    /// a grid of playlists, Home in another order with a shelf hidden, and large words of which
    /// those that were sung are left out.
    Dressed,
    /// The colour comes from the desktop, which has a green one.
    DesktopColour,
    /// The person wrote down colours of their own.
    OwnColours,
    /// The cover of the song moves. The frames are in [`frame`](crate::frame).
    Moving,
    /// What would move the cover is being looked for.
    MovingLooking,
    /// The person wants the cover of this song to stand still.
    MovingDeclined,
    /// The song has a video. What it shows is in [`showing`](crate::showing).
    Video,
    /// The video is being looked for.
    VideoLooking,
    /// Words from a file, which the person moved by a second and a half.
    OwnLyrics,
    /// Lyrics with a time for every word.
    WordByWord,
    /// Lyrics in other letters, with Latin ones beneath.
    OtherLetters,
    /// Lyrics with a time for every word and a second voice in brackets.
    TwoVoices,
    /// A song that is to have no lyrics.
    Silenced,
}

/// What people type into search in the scenes.
const QUERY: &str = "glass";

/// The snapshot that is an example of `state`.
pub fn snapshot(state: State) -> Snapshot {
    let songs = if state == State::Large { 10_000 } else { 31 };
    let mut snapshot = Snapshot {
        player: Arc::new(player(state)),
        queue: Arc::new(queue()),
        library: Arc::new(library(songs)),
        lyrics: Arc::new(Loadable::Ready(Some(lyrics(true)))),
        pages: Arc::new(pages()),
        settings: Arc::new(settings(state)),
        sources: Arc::new(sources(state)),
        facts: Arc::new(facts::facts()),
        notices: Arc::default(),
        follows: Arc::new(match state {
            State::Following => finds::follows(),
            _ => Follows::default(),
        }),
        desktop_colour: (state == State::DesktopColour).then_some(0x0043_a047),
        on_battery: false,
        kept_settings: [1_782_900_000_000, 1_770_100_000_000, 1_769_000_000_000].into(),
        own_colours: (state == State::OwnColours).then_some(OWN),
        renewing: false,
    };
    match state {
        State::Idle => snapshot.queue = Arc::default(),
        State::Loading => {
            snapshot.queue = Arc::default();
            snapshot.library = Arc::default();
            snapshot.lyrics = Arc::default();
            snapshot.pages = Arc::new(all_pages(&Loadable::Loading));
            snapshot.facts = Arc::new(facts::all(&Loadable::Loading));
        }
        State::Empty | State::New | State::Bare => {
            let mut facts = facts::nothing();
            if state == State::Bare {
                facts.extend([facts::everything_missing()]);
            }
            snapshot.facts = Arc::new(facts);
            snapshot.queue = Arc::default();
            snapshot.library = Arc::new(Library {
                ready: true,
                importable: Some(std::path::Path::new("/home/someone/.local/share/sung").into()),
                ..Library::default()
            });
            let mut pages = pages();
            pages.insert(PageRequest::Home, ready(PageBody::Home(Arc::default())));
            pages.insert(search(), ready(PageBody::Search(SearchResults::default())));
            snapshot.pages = Arc::new(pages);
        }
        State::Offline => {
            snapshot.pages = Arc::new(all_pages(&Loadable::Failed(Problem::Offline)));
        }
        State::Filling => {
            let mut pages = pages();
            let results = SearchResults {
                words: OFFERS.map(Into::into).into(),
                top: Some(collection(CollectionKind::Artist, 0)),
                more: More::Coming,
                ..SearchResults::default()
            };
            pages.insert(search(), ready(PageBody::Search(results)));
            snapshot.pages = Arc::new(pages);
        }
        State::Unavailable => {
            let mut library = library(songs);
            library.liked = (0..songs).map(|n| foreign(track(n), n)).collect();
            snapshot.library = Arc::new(library);
        }
        State::Filed => {
            let mut library = library(songs);
            let folder = |id: u64, name: &str, open: bool, lists: &[usize]| Folder {
                id,
                name: name.into(),
                open,
                lists: lists
                    .iter()
                    .map(|n| collection(CollectionKind::Playlist, *n).id.id)
                    .collect(),
            };
            library.folders = Arc::new([
                folder(1, "Weekend", true, &[1, 4, 6]),
                folder(2, "At work", false, &[2, 3]),
                folder(3, "Later", false, &[]),
            ]);
            library.rail = Arc::new([collection(CollectionKind::Album, 2)]);
            snapshot.library = Arc::new(library);
        }
        State::Undo => {
            snapshot.notices = notice("Removed from Evening drive", NoticeKind::Undoable);
        }
        State::Offer => {
            snapshot.notices = Arc::new([Notice {
                id: 1,
                text: "Added 2 songs to Evening drive. 3 were in it already".into(),
                kind: NoticeKind::Undoable,
                offer: Some(Offer {
                    label: "Add those too".into(),
                    command: Box::new(Command::Edit(Edit::AddAgain {
                        id: collection(CollectionKind::Playlist, 0).id,
                        tracks: (0..3).map(track).collect(),
                    })),
                }),
            }]);
        }
        State::Notice => {
            snapshot.notices = notice("Could not save the playlist", NoticeKind::Problem);
        }
        State::PlainLyrics => {
            snapshot.lyrics = Arc::new(Loadable::Ready(Some(lyrics(false))));
        }
        State::OwnLyrics => {
            snapshot.lyrics = Arc::new(Loadable::Ready(Some(Lyrics {
                source: LyricsSource::File,
                shift: 1_500,
                ..lyrics(true)
            })));
        }
        State::WordByWord => {
            snapshot.lyrics = Arc::new(Loadable::Ready(Some(finds::by_word())));
        }
        State::OtherLetters => {
            snapshot.lyrics = Arc::new(Loadable::Ready(Some(finds::other_letters())));
        }
        State::TwoVoices => {
            snapshot.lyrics = Arc::new(Loadable::Ready(Some(finds::two_voices())));
        }
        State::Silenced => {
            snapshot.lyrics = Arc::new(Loadable::Ready(Some(Lyrics {
                source: LyricsSource::Nobody,
                lines: Arc::default(),
                shift: 0,
            })));
        }
        State::NoLyrics => snapshot.lyrics = Arc::new(Loadable::Ready(None)),
        State::Unplugged => {
            snapshot.notices = notice(
                "Output disconnected. The music is paused.",
                NoticeKind::Done,
            );
        }
        State::Cider | State::Server | State::Files => {
            let source = theirs(state);
            let mut pages = pages();
            pages.extend(source_pages(source));
            snapshot.pages = Arc::new(pages);
            snapshot.queue = Arc::new(Queue {
                items: queue()
                    .items
                    .iter()
                    .map(|row| QueueItem {
                        track: from(source, &row.track),
                        ..row.clone()
                    })
                    .collect(),
                current: Some(0),
            });
        }
        State::CiderLoading | State::ServerLoading => {
            let mut pages = pages();
            let coming = source_pages(theirs(state)).into_keys();
            pages.extend(coming.map(|request| (request, Arc::new(Loadable::Loading))));
            snapshot.pages = Arc::new(pages);
        }
        _ => {}
    }
    snapshot
}

/// The request behind the search page of these snapshots.
/// What the words of that search may become.
const OFFERS: [&str; 4] = [
    "glasshouse",
    "glass onion soup for the whole harbour",
    "glass houses live",
    "glasgow ferry",
];

fn search() -> PageRequest {
    PageRequest::Search {
        query: QUERY.into(),
        filter: SearchFilter::All,
    }
}

fn settings(state: State) -> Settings {
    let mut settings = Settings::default();
    match state {
        State::Tuned => {
            settings.speed = 125;
            settings.crossfade = 6;
            settings.volume_step = 2;
        }
        State::Ending => settings.autoplay = false,
        State::New | State::Bare => settings.welcomed = false,
        State::WordByWord | State::TwoVoices => {
            settings.finds.looks.light_up = LightUp::Words;
        }
        State::DesktopColour => settings.apply(Setting::Colour(Colour::Desktop)),
        State::OwnColours => settings.apply(Setting::Colour(Colour::File)),
        State::Dressed => {
            for setting in [
                Setting::Colour(Colour::Own(0x00_7a_5f)),
                Setting::Compact(true),
                Setting::Start(StartPage::Liked),
                Setting::HomeOrder(vec!["Mixes".into(), "New in your library".into()]),
                Setting::HomeHidden("Because you played Rill".into(), true),
                Setting::LyricsSize(32),
                Setting::LyricsHideSung(true),
                Setting::LyricsPoster(true),
            ] {
                settings.apply(setting);
            }
        }
        _ => {}
    }
    settings
}

fn sources(state: State) -> Sources {
    let mut sources = Sources::default();
    match state {
        State::CiderConnecting => sources.cider = cider(Link::Connecting),
        State::CiderAbsent => sources.cider = cider(Link::Absent),
        State::CiderRefused => sources.cider = cider(Link::Refused),
        State::Cider | State::CiderLoading => sources.cider = cider(Link::Ready),
        State::ServerConnecting => sources.server = server(Link::Connecting),
        State::ServerAbsent => sources.server = server(Link::Absent),
        State::ServerRefused => sources.server = server(Link::Refused),
        State::Server | State::ServerLoading => sources.server = server(Link::Ready),
        State::Files => sources.files = files(Scan::Idle),
        State::FilesLooking => sources.files = files(Scan::Looking(812)),
        State::FilesReading => sources.files = files(Scan::Reading { done: 340, of: 812 }),
        State::Listens => {
            sources.listens = listens(Link::Ready);
            sources.cookies = Some(facts::before(12));
        }
        State::ListensRefused => sources.listens = listens(Link::Refused),
        _ => {}
    }
    sources
}

fn cider(link: Link) -> Cider {
    Cider {
        link,
        has_token: true,
        ..Cider::default()
    }
}

/// Where the songs of a scene come from.
fn theirs(state: State) -> Source {
    match state {
        State::Cider | State::CiderLoading => Source::AppleMusic,
        State::Server | State::ServerLoading => Source::Subsonic,
        State::Files => Source::Local,
        _ => Source::YouTube,
    }
}

/// What the ids of a source start with.
fn prefix(source: Source) -> &'static str {
    match source {
        Source::YouTube => "",
        Source::Local => "local_",
        Source::Subsonic => "sub_",
        Source::Jellyfin => "jf_",
        Source::AppleMusic => "am_",
    }
}

/// The same song as another source has it.
fn from(source: Source, song: &Track) -> Arc<Track> {
    let name = |id: &str| format!("{}{id}", prefix(source)).into();
    Arc::new(Track {
        id: TrackId(name(&song.id.0)),
        source,
        album: song.album.as_ref().map(|album| AlbumRef {
            id: album.id.as_deref().map(name),
            ..album.clone()
        }),
        ..song.clone()
    })
}

/// Groups that a source has.
fn groups(source: Source, kind: CollectionKind, count: usize) -> Arc<[Collection]> {
    let of = |n| {
        let mut group = collection(kind, n);
        group.id.id = format!("{}{}", prefix(source), group.id.id).into();
        group
    };
    (0..count).map(of).collect()
}

/// Lists of songs that stand for something else than a playlist: genres and folders.
fn heaps(source: Source, what: &str, names: &[&str]) -> Arc<[Collection]> {
    let heap = |(n, name): (usize, &&str)| Collection {
        id: CollectionId {
            kind: CollectionKind::OnlinePlaylist,
            id: format!("{}{what}{name}", prefix(source)).into(),
        },
        title: name.rsplit('/').next().unwrap_or(name).into(),
        detail: format!("{} songs", 12 + n * 31).into(),
        art: collection(CollectionKind::Album, n).art,
    };
    names.iter().enumerate().map(heap).collect()
}

const GENRES: [&str; 6] = [
    "Ambient",
    "Dream pop",
    "Folk",
    "Jazz",
    "Modern classical",
    "Electronic",
];
const FOLDERS: [&str; 4] = [
    "/home/someone/Music/Harbour Lights",
    "/home/someone/Music/Weather Reports",
    "/home/someone/Music/Loose",
    "/media/disk/Old records",
];

/// What a source has to show: every view it has, a search for the same words as the other one, and
/// twelve albums, a playlist, a genre and a folder with their songs.
fn source_pages(source: Source) -> HashMap<PageRequest, Page> {
    let songs = |count: usize| {
        tracks(count)
            .iter()
            .map(|song| from(source, song))
            .collect()
    };
    let (is_apple, is_local) = (source == Source::AppleMusic, source == Source::Local);
    // One's own files are there at once. The others come page by page.
    let more = if is_local { More::End } else { More::There };
    let browse = |view| PageRequest::Browse { source, view };
    let found = |results| ready(PageBody::Search(results));
    let none = SearchResults::default;
    let lists = |playlists| {
        found(SearchResults {
            playlists,
            ..none()
        })
    };
    let songs_of = |count| {
        found(SearchResults {
            tracks: songs(count),
            ..none()
        })
    };
    let genres = heaps(source, CollectionId::GENRE, &GENRES);
    let folders = heaps(source, "folder:", &FOLDERS);
    let mut pages = HashMap::from([
        (
            browse(View::Albums),
            found(SearchResults {
                albums: groups(source, CollectionKind::Album, 24),
                more,
                ..none()
            }),
        ),
        (
            browse(View::Artists),
            found(SearchResults {
                artists: groups(source, CollectionKind::Artist, 12),
                ..none()
            }),
        ),
        (
            PageRequest::Find {
                source,
                query: QUERY.into(),
                filter: SearchFilter::All,
            },
            found(SearchResults {
                tracks: songs(8),
                albums: groups(source, CollectionKind::Album, 10),
                artists: groups(source, CollectionKind::Artist, 6),
                more,
                ..none()
            }),
        ),
    ]);
    if !is_apple {
        pages.insert(browse(View::Genres), lists(Arc::clone(&genres)));
    }
    if is_local {
        pages.insert(browse(View::Folders), lists(Arc::clone(&folders)));
        pages.insert(browse(View::Songs), songs_of(300));
    } else {
        let playlists = groups(source, CollectionKind::OnlinePlaylist, 9);
        pages.insert(browse(View::Playlists), lists(playlists));
        pages.insert(browse(View::Discover), songs_of(31));
        if !is_apple {
            pages.insert(browse(View::Liked), songs_of(17));
        }
    }
    for n in 0..12 {
        let mut album = album(n, 14);
        album.summary.id.id = format!("{}{}", prefix(source), album.summary.id.id).into();
        album.tracks = album.tracks.iter().map(|song| from(source, song)).collect();
        if n == 0 {
            let discs = [1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 3, 3, 3];
            album.discs = Album::on_discs(discs.into_iter().map(Some));
        }
        let request = PageRequest::Collection(album.summary.id.clone());
        pages.insert(request, ready(PageBody::Album(album)));
    }
    let servers = if is_apple || is_local {
        Arc::default()
    } else {
        groups(source, CollectionKind::OnlinePlaylist, 2)
    };
    for (list, editable) in genres
        .iter()
        .chain(&*folders)
        .map(|list| (list, false))
        .chain(servers.iter().map(|list| (list, true)))
    {
        let page = Playlist {
            summary: list.clone(),
            editable,
            tracks: songs(18),
            more: More::End,
            show: None,
        };
        let request = PageRequest::Collection(list.id.clone());
        pages.insert(request, ready(PageBody::Playlist(page)));
    }
    pages
}

/// A server that holds this much.
fn server(link: Link) -> Server {
    let source = Source::Subsonic;
    let is_ready = link == Link::Ready;
    let folder = |(id, name): (&str, &str)| ServerFolder {
        id: id.into(),
        name: name.into(),
    };
    Server {
        link,
        source,
        address: "https://music.example.org".into(),
        user: "someone".into(),
        name: if is_ready {
            "Navidrome 0.58".into()
        } else {
            Arc::default()
        },
        folders: if is_ready {
            [("1", "Music"), ("2", "Audiobooks")].map(folder).into()
        } else {
            Arc::default()
        },
        playlists: if is_ready {
            groups(source, CollectionKind::OnlinePlaylist, 2)
        } else {
            Arc::default()
        },
        liked: (0..31)
            .step_by(5)
            .map(|n| from(source, &track(n)).id.clone())
            .collect::<HashSet<_>>()
            .into(),
        rates: is_ready,
        folder: None,
    }
}

/// Two folders, one of them on a disk that is not plugged in.
fn files(scan: Scan) -> Files {
    let folder = |(path, songs, is_there): (&str, usize, bool)| MusicFolder {
        path: std::path::Path::new(path).into(),
        songs,
        is_there,
    };
    let gone = [2, 9, 12].map(|n| from(Source::Local, &track(n)));
    Files {
        folders: [
            ("/home/someone/Music", 1_284, true),
            ("/media/disk/Old records", 212, false),
        ]
        .map(folder)
        .into(),
        songs: 1_499,
        genres: true,
        scan,
        gone: Arc::new(
            gone.into_iter()
                .map(|song| (song.id.clone(), song))
                .collect(),
        ),
    }
}

fn listens(link: Link) -> Listens {
    let is_ready = link == Link::Ready;
    Listens {
        link,
        user: if is_ready {
            "someone".into()
        } else {
            Arc::default()
        },
        waiting: 3,
        ..Listens::default()
    }
}

/// Every third song from a server, the rest as they were.
fn foreign(song: Arc<Track>, n: usize) -> Arc<Track> {
    let source = match n % 6 {
        1 => Source::Jellyfin,
        4 => Source::AppleMusic,
        _ => return song,
    };
    Arc::new(Track {
        source,
        ..Arc::unwrap_or_clone(song)
    })
}

/// The player in a state. The clock stands still, so a picture of it is the same every time.
pub fn player(state: State) -> Player {
    let status = match state {
        State::Idle | State::Loading | State::Empty | State::New | State::Bare => {
            return Player::default();
        }
        State::Paused | State::Unplugged => Status::Paused,
        State::Buffering => Status::Loading,
        State::Failed => Status::Failed(Problem::Unavailable),
        _ => Status::Playing,
    };
    let mut song = Arc::unwrap_or_clone(track(0));
    if state == State::UnknownLength {
        song.duration = None;
    }
    if theirs(state) != Source::YouTube {
        song = Arc::unwrap_or_clone(from(theirs(state), &song));
    }
    let minutes = |minutes| Instant::now() + Duration::from_mins(minutes);
    Player {
        track: Some(Arc::new(song)),
        status,
        clock: Clock {
            at: Duration::from_secs(85),
            taken: Instant::now(),
            rate: 0.0,
        },
        volume: 0.7,
        muted: false,
        shuffle: true,
        repeat: Repeat::Off,
        devices: ["Speakers", "Headphones"]
            .map(|name| Device {
                id: name.into(),
                name: name.into(),
            })
            .into(),
        outlet: Arc::new(Outlet {
            key: "Speakers".into(),
            name: "Speakers".into(),
            ears: false,
        }),
        mono: state == State::Mono,
        sleep: match state {
            State::Tuned => Sleep::At(minutes(23)),
            State::SleepSong => Sleep::Song,
            _ => Sleep::Off,
        },
        trim: if state == State::Tuned { 3.0 } else { 0.0 },
        private: state == State::Private,
        moving: match state {
            State::Moving => Moving::Online,
            State::MovingLooking => Moving::Looking,
            State::MovingDeclined => Moving::Declined,
            _ => Moving::None,
        },
        video: match state {
            State::Video => Video::There,
            State::VideoLooking => Video::Looking,
            _ => Video::None,
        },
    }
}

fn queue() -> Queue {
    let item = |n: usize| QueueItem {
        key: u64::try_from(n).unwrap_or_default() + 1,
        track: track(n),
        origin: if n > 11 {
            Origin::Autoplay
        } else {
            Origin::Collection
        },
    };
    Queue {
        items: (0..18).map(item).collect(),
        current: Some(0),
    }
}

fn library(liked: usize) -> Library {
    let row = |kind, count: usize| (0..count).map(|n| collection(kind, n)).collect();
    Library {
        ready: true,
        liked: tracks(liked),
        playlists: (0..10)
            .map(|n| collection(CollectionKind::Playlist, n))
            .chain([facts::smart_summary()])
            .collect(),
        albums: row(CollectionKind::Album, 24),
        artists: row(CollectionKind::Artist, 12),
        history: tracks(12),
        recent: row(CollectionKind::Album, 8),
        searches: ["harbour lights", "rill", "sunday morning"]
            .map(Into::into)
            .into(),
        importable: None,
        smart: Arc::new([facts::smart()]),
        mixes: facts::mixes(),
        pins: [
            collection(CollectionKind::Album, 2),
            collection(CollectionKind::Playlist, 1),
            collection(CollectionKind::Artist, 3),
        ]
        .into(),
        sessions: facts::sessions(),
        folders: Arc::new([]),
        rail: Arc::new([]),
        stars: Arc::new((0..64).filter_map(facts::stars_of).collect()),
        unwanted: Arc::new(facts::unwanted()),
    }
}

fn ready(body: PageBody) -> Page {
    Arc::new(Loadable::Ready(body))
}

fn pages() -> HashMap<PageRequest, Page> {
    let row = |kind, from: usize| (from..from + 10).map(|n| collection(kind, n)).collect();
    let shelves = [
        ("New in your library", CollectionKind::Album, 1),
        ("Because you played Rill", CollectionKind::Album, 5),
        ("Mixes", CollectionKind::OnlinePlaylist, 2),
    ];
    let home = shelves
        .map(|(title, kind, from)| Shelf {
            title: title.into(),
            items: row(kind, from),
        })
        .into();
    let results = SearchResults {
        words: OFFERS.map(Into::into).into(),
        top: Some(collection(CollectionKind::Album, 3)),
        tracks: tracks(8),
        albums: row(CollectionKind::Album, 0),
        artists: row(CollectionKind::Artist, 0),
        playlists: row(CollectionKind::OnlinePlaylist, 0),
        more: More::There,
    };
    let mut pages = HashMap::from([
        (PageRequest::Home, ready(PageBody::Home(home))),
        (search(), ready(PageBody::Search(results))),
    ]);
    for n in 0..12 {
        for (kind, body) in [
            (CollectionKind::Album, PageBody::Album(album(n, 14))),
            (
                CollectionKind::Playlist,
                PageBody::Playlist(playlist(n, 24, true)),
            ),
            (
                CollectionKind::OnlinePlaylist,
                PageBody::Playlist(playlist(n, 24, false)),
            ),
            (CollectionKind::Artist, PageBody::Artist(artist(n))),
        ] {
            let id = collection(kind, n).id;
            pages.insert(PageRequest::Collection(id), ready(body));
        }
    }
    for summary in facts::mixes()
        .iter()
        .cloned()
        .chain([facts::smart_summary()])
    {
        let request = PageRequest::Collection(summary.id.clone());
        let mix = Playlist {
            summary,
            ..playlist(3, 18, false)
        };
        pages.insert(request, ready(PageBody::Playlist(mix)));
    }
    let own = SearchResults {
        tracks: tracks(3),
        albums: Arc::new([collection(CollectionKind::Album, 2)]),
        playlists: Arc::new([
            collection(CollectionKind::Playlist, 1),
            collection(CollectionKind::Playlist, 2),
        ]),
        ..SearchResults::default()
    };
    let own_request = PageRequest::Own {
        query: QUERY.into(),
    };
    pages.insert(own_request, ready(PageBody::Search(own)));
    let show = finds::show();
    let request = PageRequest::Collection(show.summary.id.clone());
    pages.insert(request, ready(PageBody::Playlist(show)));
    let request = PageRequest::Search {
        query: QUERY.into(),
        filter: SearchFilter::Podcasts,
    };
    pages.insert(request, ready(PageBody::Search(finds::podcasts())));
    pages.extend(finds::explored().map(|(what, page)| {
        let request = PageRequest::Explore(what);
        (request, ready(PageBody::Explored(page)))
    }));
    pages
}

/// The same pages, all of them `body`.
fn all_pages(body: &Loadable<PageBody>) -> HashMap<PageRequest, Page> {
    pages()
        .into_keys()
        .map(|request| (request, Arc::new(body.clone())))
        .collect()
}

fn notice(text: &str, kind: NoticeKind) -> Arc<[Notice]> {
    Arc::new([Notice {
        id: 1,
        text: text.into(),
        kind,
        offer: None,
    }])
}

/// The words of "Low Tide Radio", six seconds to a line, or without times.
pub fn lyrics(timed: bool) -> Lyrics {
    const WORDS: [&str; 26] = [
        "Salt on the window, salt on the wire",
        "Somebody humming along with the choir",
        "The harbour is dark and the kettle is slow",
        "Nobody told us how far we could go",
        "",
        "Turn the dial until the harbour hums",
        "Every window keeps a little of the sea",
        "Low tide radio, low tide radio",
        "Say my name between the stations",
        "And I will find you in the static",
        "",
        "Boats on their sides like dogs in the sun",
        "Counting the ropes till the counting is done",
        "You said the evening would carry us home",
        "Over the sandbank, over the foam",
        "",
        "Turn the dial until the harbour hums",
        "Every window keeps a little of the sea",
        "Low tide radio, low tide radio",
        "Say my name between the stations",
        "And I will find you in the static",
        "",
        "Leave it on, leave it on",
        "Leave it on until the morning",
        "Low tide radio",
        "Low tide radio",
    ];
    let line = |(n, text): (u32, &&str)| {
        let start = Duration::from_secs(12) + Duration::from_secs(9) * n;
        LyricLine {
            start: timed.then_some(start),
            end: timed.then_some(start + Duration::from_secs(8)),
            text: (*text).into(),
            ..LyricLine::default()
        }
    };
    Lyrics {
        lines: (0..).zip(WORDS.iter()).map(line).collect(),
        source: LyricsSource::Lrclib,
        shift: 0,
    }
}

/// What the person wrote down in [`State::OwnColours`].
const OWN: OwnColours = OwnColours {
    light: Shades {
        accent: Some(0x008a_4b08),
        surface: Some(0x00fb_f4e8),
        text: Some(0x002b_2118),
    },
    dark: Shades {
        accent: Some(0x00e0_a458),
        surface: Some(0x001b_1d23),
        text: Some(0x00f2_ecdf),
    },
};
