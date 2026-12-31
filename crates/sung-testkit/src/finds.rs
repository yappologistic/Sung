//! What there is to discover and to follow, invented.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use sung_model::{
    ArtistRef, Beat, Charts, Collection, CollectionId, CollectionKind, EVERYWHERE, Explore,
    Explored, Extra, Follows, Front, Listened, LyricLine, Lyrics, Mood, More, Note, OtherWords,
    Playlist, Ranked, SearchResults, Shelf, Show, Source, Track, TrackId, Trend,
};

use crate::songs::{collection, tracks};

/// Moods and kinds with colours a site could give them, the last few without one.
const MOODS: [(&str, u32); 22] = [
    ("Commute", 0xff_a512),
    ("Feel good", 0xf7_e25a),
    ("Focus", 0x2f_7ff0),
    ("Workout", 0xff_3b30),
    ("Romance", 0xf0_3f8f),
    ("Sleep", 0x52_4ac8),
    ("Chill", 0x41_c7b9),
    ("Party", 0xc0_3ae0),
    ("Sad", 0x7a_8a99),
    ("African", 0xe0_7a1f),
    ("Classical", 0xc9_b07c),
    ("Country & Americana", 0xa8_5a32),
    ("Dance & Electronic", 0x00_c8ff),
    ("Family", 0x8b_d33c),
    ("Folk & Acoustic", 0x6b_8f47),
    ("Hip-Hop", 0xff_6a3d),
    ("Indie & Alternative", 0xd9_d9d9),
    ("Jazz", 0x1d_558a),
    ("Latin", 0xff_2d78),
    ("Metal", 0x30_3030),
    ("Reggae & Caribbean music of all kinds and ages", 0),
    ("Soul", 0),
];

/// Every page of it that a scene goes to.
pub(crate) fn explored() -> [(Explore, Explored); 5] {
    let row =
        |kind, from: usize, count: usize| (from..from + count).map(move |n| collection(kind, n));
    let shelf = |title: &str, items| Shelf {
        title: title.into(),
        items,
    };
    let albums = |count| row(CollectionKind::Album, 0, count).collect::<Arc<[_]>>();
    let lists = |from, count| row(CollectionKind::OnlinePlaylist, from, count).collect();
    let mood = |(at, (name, colour)): (usize, &(&str, u32))| Mood {
        name: (*name).into(),
        colour: *colour,
        id: format!("mood{at}").into(),
    };
    let trend = |at: usize| match at % 3 {
        0 => Trend::Up,
        1 => Trend::Same,
        _ => Trend::Down,
    };
    let ranked = |(at, artist)| Ranked {
        artist,
        trend: trend(at),
    };
    let front = Front {
        albums: albums(12),
        videos: tracks(12),
        moods: MOODS.iter().enumerate().map(mood).collect(),
    };
    let charts = Charts {
        lists: lists(0, 5),
        songs: tracks(16),
        trends: (0..16).map(trend).collect(),
        artists: row(CollectionKind::Artist, 0, 12)
            .enumerate()
            .map(ranked)
            .collect(),
    };
    let moods = [
        shelf("Gentle mornings", lists(0, 8)),
        shelf("Long evenings", lists(3, 8)),
    ];
    [
        (Explore::Front, Explored::Front(Arc::new(front))),
        (
            Explore::Charts(EVERYWHERE.into()),
            Explored::Charts(Arc::new(charts)),
        ),
        (
            Explore::Albums,
            Explored::Shelves([shelf("Albums and singles", albums(12))].into()),
        ),
        (Explore::Videos, Explored::Songs(tracks(16))),
        (
            Explore::Mood("mood0".into()),
            Explored::Shelves(moods.into()),
        ),
    ]
}

/// Podcast `n`.
fn podcast(n: usize) -> Collection {
    let shows = [
        ("Slow Harbours", "Marble Coast Radio"),
        ("The Long Field Notes", "Oda Verne"),
        ("Machines That Hum", "Rill and friends"),
        (
            "A Short History of Lighthouses and the People Who Kept Them",
            "Tern Island",
        ),
        ("Weather, Mostly", "Ines Fallow"),
    ];
    let (title, author) = shows.get(n % shows.len()).copied().unwrap_or_default();
    Collection {
        id: CollectionId {
            kind: CollectionKind::OnlinePlaylist,
            id: format!("MPSPPLshow{n}").into(),
        },
        title: title.into(),
        detail: author.into(),
        art: collection(CollectionKind::Album, n + 3).art,
    }
}

const EPISODES: [(&str, &str, u64); 6] = [
    ("The lamp that never went out", "5h ago", 78),
    ("Fog, bells and other instruments", "3d ago", 64),
    ("Who paints the sea wall?", "Dec 12", 91),
    (
        "An hour with somebody who has listened to the same record every morning for thirty years",
        "Dec 5",
        61,
    ),
    ("Letters from the north pier", "Nov 28", 45),
    ("What the tide tables leave out", "Mar 6, 2024", 126),
];

fn episode(n: usize, show: &Collection) -> Arc<Track> {
    let (title, _, minutes) = EPISODES
        .get(n % EPISODES.len())
        .copied()
        .unwrap_or_default();
    let id: Arc<str> = format!("episode{n}").into();
    Arc::new(Track {
        id: TrackId(Arc::clone(&id)),
        source: Source::YouTube,
        remote: id,
        title: title.into(),
        artists: vec![ArtistRef {
            name: Arc::clone(&show.title),
            id: Some("UCpodcast".into()),
        }],
        album: None,
        duration: Some(Duration::from_mins(minutes)),
        art: collection(CollectionKind::Album, n).art,
        explicit: false,
    })
}

/// The page of a podcast.
pub(crate) fn show() -> Playlist {
    let summary = podcast(0);
    let note = |n: usize| Note {
        when: EPISODES
            .get(n % EPISODES.len())
            .map_or("", |(_, when, _)| *when)
            .into(),
        text: "Two keepers, one island and a lamp that has burned since 1874. We walk up the \
               stairs, count them, and ask what a night sounds like up there.\n\n00:00 The boat\n\
               12:40 The stairs\n48:15 Night"
            .into(),
    };
    Playlist {
        editable: false,
        tracks: (0..18).map(|n| episode(n, &summary)).collect(),
        more: More::There,
        show: Some(Arc::new(Show {
            about: "Every week a harbour, the people who work there and what it sounds like when \
                    everybody has gone home. Made by three friends with one microphone and a very \
                    small boat, and sent out on Sunday evenings."
                .into(),
            notes: (0..18).map(note).collect(),
        })),
        summary,
    }
}

/// What a search for podcasts finds.
pub(crate) fn podcasts() -> SearchResults {
    let show = podcast(1);
    SearchResults {
        playlists: (0..5).map(podcast).collect(),
        tracks: (0..6).map(|n| found(episode(n, &show))).collect(),
        ..SearchResults::default()
    }
}

/// An episode as a search gives it: without its length.
fn found(episode: Arc<Track>) -> Arc<Track> {
    Arc::new(Track {
        duration: None,
        ..Arc::unwrap_or_clone(episode)
    })
}

/// Whom somebody follows.
pub(crate) fn follows() -> Follows {
    let new = |n: usize, title: &str| Collection {
        title: title.into(),
        detail: podcast(n).title,
        ..podcast(n)
    };
    let heard = [
        (0, Listened::Until(Duration::from_mins(31))),
        (2, Listened::Whole),
    ];
    let heard = heard.map(|(n, how)| (TrackId(format!("episode{n}").into()), how));
    Follows {
        groups: [
            podcast(0),
            collection(CollectionKind::Artist, 0),
            podcast(2),
            collection(CollectionKind::Artist, 4),
        ]
        .into(),
        episodes: [
            new(0, "The lamp that never went out"),
            new(2, "Seven fans, one room"),
        ]
        .into(),
        releases: (4..7)
            .map(|n| collection(CollectionKind::Album, n))
            .collect(),
        heard: Arc::new(HashMap::from(heard)),
    }
}

/// Words with a time for each, every one 600 ms after the last.
pub(crate) fn by_word() -> Lyrics {
    let mut lyrics = crate::world::lyrics(true);
    let lines = lyrics.lines.iter().map(|line| LyricLine {
        beats: beats(line),
        ..line.clone()
    });
    lyrics.lines = lines.collect();
    lyrics
}

fn beats(line: &LyricLine) -> Arc<[Beat]> {
    let Some(start) = line.start else {
        return Arc::default();
    };
    let ends = line.text.match_indices(' ').map(|(at, _)| at + 1);
    let ends = ends.chain((!line.text.is_empty()).then_some(line.text.len()));
    let beats = (0..).zip(ends).map(|(n, end)| Beat {
        start: start + Duration::from_millis(600) * n,
        stop: None,
        end,
    });
    beats.collect()
}

/// The same with words of a second voice: behind the main ones, among them, and alone.
pub(crate) fn two_voices() -> Lyrics {
    const WORDS: [(usize, &str); 5] = [
        (6, "Every window (window, window) keeps a little of the sea"),
        (7, "Low tide radio (low tide radio)"),
        (8, "Say my name (say my name) between the stations (oh)"),
        (9, "(I will find you, find you in the static)"),
        (11, "Boats (on their sides like dogs in the sun"),
    ];
    let mut lyrics = by_word();
    let lines = lyrics.lines.iter().enumerate().map(|(at, line)| {
        let words = WORDS.iter().find(|(place, _)| *place == at);
        let mut line = line.clone();
        if let Some((_, words)) = words {
            line.text = (*words).into();
            line.beats = beats(&line);
        }
        line
    });
    lyrics.lines = lines.collect();
    lyrics
}

/// Words in letters that are not Latin, and one line with kanji, which has none beneath.
pub(crate) fn other_letters() -> Lyrics {
    const WORDS: [(&str, Option<&str>); 5] = [
        ("바다의 노래를 들어요", Some("badaui noraereul deureoyo")),
        ("Тихий свет в моём окне", Some("Tikhiy svet v moyem okne")),
        ("Το φως της θάλασσας", Some("To fos tis thalassas")),
        ("なみのうた", Some("nami no uta")),
        ("夜の海", None),
    ];
    let mut lyrics = crate::world::lyrics(true);
    let words = WORDS.iter().cycle();
    let lines = lyrics
        .lines
        .iter()
        .zip(words)
        .map(|(line, words)| LyricLine {
            text: words.0.into(),
            latin: words.1.map(Into::into),
            ..line.clone()
        });
    lyrics.lines = lines.collect();
    lyrics
}

/// Other words for the song that plays: by word, by line, bare, and with a long name.
pub(crate) fn other_words() -> Arc<[OtherWords]> {
    let other = |title: &str, album: &str, seconds, lines: Arc<[LyricLine]>| OtherWords {
        title: title.into(),
        artist: "The Tin Lanterns".into(),
        album: album.into(),
        length: Duration::from_secs(seconds),
        text: format!("the text of {title}, {seconds}").into(),
        lines,
    };
    let title = "Low Tide Radio";
    let long = "Low Tide Radio (Live at the Old Harbour Office on the Last Evening of the Season)";
    Arc::new([
        other(title, "Salt Maps", 228, by_word().lines),
        other(title, "Salt Maps", 229, crate::world::lyrics(true).lines),
        other(title, "", 226, crate::world::lyrics(false).lines),
        other(long, "Evenings", 311, crate::world::lyrics(true).lines),
    ])
}

/// What the catalogue says of an artist beyond their songs.
pub(crate) fn artist_extra() -> Arc<Extra> {
    let videos = tracks(9);
    Arc::new(Extra {
        about: "They began in a boathouse with two guitars and a radio that only got one station. \
                Three records later they still tune by it.\n\nThe first was made in nine days and \
                sold from the back of a van. The second took a winter, and the harbour froze while \
                it was mixed. Critics called it their quietest record and their best one; the band \
                called it the one with the kettle in it, because the kettle is on every song. The \
                third has a choir, a storm and a song without words that people hum on the ferry."
            .into(),
        audience: "214M monthly audience".into(),
        plays: played(5),
        videos,
        versions: Arc::default(),
    })
}

/// The same of an album.
pub(crate) fn album_extra(songs: usize) -> Arc<Extra> {
    let versions = [6, 7].map(|n| collection(CollectionKind::Album, n));
    Arc::new(Extra {
        about: "Made in a boathouse over one winter, with the doors shut and a kettle on.".into(),
        plays: played(songs),
        versions: versions.into(),
        ..Extra::default()
    })
}

fn played(songs: usize) -> Arc<HashMap<TrackId, Arc<str>>> {
    const COUNTS: [&str; 4] = ["2.4B plays", "379M plays", "12K plays", "1 play"];
    let tracks = tracks(songs);
    let counts = tracks.iter().zip(COUNTS.iter().cycle());
    let counts = counts.map(|(track, count)| (track.id.clone(), Arc::from(*count)));
    Arc::new(counts.collect())
}
