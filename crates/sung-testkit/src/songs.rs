//! Songs, albums, artists and playlists that nobody recorded.

use std::sync::Arc;
use std::time::Duration;

use sung_model::{
    Album, AlbumRef, Artist, ArtistRef, Collection, CollectionId, CollectionKind, More, Playlist,
    Shelf, Source, Track, TrackId,
};

use crate::covers;

/// Title, artist, album and seconds. The long ones and the ones in other scripts are here
/// because rows have to survive them.
const SONGS: [(&str, &str, &str, u64); 16] = [
    ("Low Tide Radio", "Marble Coast", "Harbour Lights", 228),
    ("Paper Satellites", "Ines Fallow", "Paper Satellites", 252),
    ("Quiet Machinery", "Rill", "Across the Still Water", 177),
    ("Glasshouse", "Oda Verne", "Glasshouse", 303),
    (
        "Northbound, Slowly",
        "The Long Field",
        "Maps Without Roads",
        284,
    ),
    (
        "Kitchen Light at Four",
        "Ines Fallow",
        "Paper Satellites",
        199,
    ),
    (
        "Everything You Left in the Glove Compartment",
        "Marble Coast",
        "Harbour Lights",
        341,
    ),
    ("Ferns", "Oda Verne", "Glasshouse", 154),
    ("Salt and Static", "Tern Island", "Weather Reports", 236),
    ("朝の電車", "Aoi Minato", "窓のそば", 221),
    ("Second Hand Moon", "Rill", "Across the Still Water", 268),
    ("Copper Wire", "Delphine Marsh", "Copper Wire", 189),
    (
        "A Room with the Radio On",
        "The Long Field",
        "Maps Without Roads",
        312,
    ),
    ("Söndagsljus", "Maja Ek", "Långa skuggor", 243),
    (
        "Undertow (Live from the Old Pumping Station)",
        "Tern Island",
        "Weather Reports",
        407,
    ),
    ("Postcards", "Delphine Marsh", "Copper Wire", 162),
];

const PLAYLISTS: [&str; 10] = [
    "Evening drive",
    "Late kitchen",
    "Rain, windows",
    "Sunday, slow",
    "Long walks",
    "Winter mornings",
    "Focus, no words",
    "Songs for a very long train ride through the north",
    "Loud",
    "From Maja",
];

/// Song `n`. After the sixteenth they come round again with a number, so ten thousand of them
/// are ten thousand different songs.
pub fn track(n: usize) -> Arc<Track> {
    let (title, artist, album, seconds) = SONGS.get(n % SONGS.len()).copied().unwrap_or_default();
    let round = n / SONGS.len();
    let title = if round == 0 {
        title.to_owned()
    } else {
        format!("{title} {}", round + 1)
    };
    Arc::new(Track {
        id: TrackId(format!("youtube:song{n}").into()),
        source: Source::YouTube,
        remote: format!("song{n}").into(),
        title: title.into(),
        artists: vec![ArtistRef {
            name: artist.into(),
            id: Some(format!("artist{}", n % 8).into()),
        }],
        album: Some(AlbumRef {
            title: album.into(),
            id: Some(format!("album{}", n % 8).into()),
        }),
        duration: Some(Duration::from_secs(seconds)),
        art: Some(covers::art(n)),
        explicit: n % 7 == 3,
    })
}

/// The first `count` songs.
pub fn tracks(count: usize) -> Arc<[Arc<Track>]> {
    (0..count).map(track).collect()
}

/// Collection `n` of a kind, as it stands on a shelf.
pub fn collection(kind: CollectionKind, n: usize) -> Collection {
    let (_, artist, album, _) = SONGS.get(n % SONGS.len()).copied().unwrap_or_default();
    let name = PLAYLISTS
        .get(n % PLAYLISTS.len())
        .copied()
        .unwrap_or_default();
    let (prefix, title, detail) = match kind {
        CollectionKind::Album => ("album", album, artist),
        CollectionKind::Artist => ("artist", artist, "Artist"),
        CollectionKind::Playlist => ("playlist", name, "24 songs"),
        CollectionKind::OnlinePlaylist => ("mix", name, "Mix, updated today"),
        CollectionKind::Liked => ("liked", "Liked songs", "31 songs"),
    };
    Collection {
        id: CollectionId {
            kind,
            id: format!("{prefix}{n}").into(),
        },
        title: title.into(),
        detail: detail.into(),
        art: Some(covers::art(n)),
    }
}

/// Album `n` with its songs.
pub fn album(n: usize, songs: usize) -> Album {
    let summary = collection(CollectionKind::Album, n);
    let artist = ArtistRef {
        name: Arc::clone(&summary.detail),
        id: Some(format!("artist{}", n % 8).into()),
    };
    Album {
        summary,
        artists: vec![artist],
        year: Some("2026".into()),
        tracks: tracks(songs),
        discs: Arc::default(),
        extra: crate::finds::album_extra(songs),
    }
}

/// Playlist `n` with its songs.
pub fn playlist(n: usize, songs: usize, editable: bool) -> Playlist {
    Playlist {
        summary: collection(CollectionKind::Playlist, n),
        editable,
        more: More::End,
        tracks: tracks(songs),
        show: None,
    }
}

/// Artist `n` with popular songs and two shelves.
pub fn artist(n: usize) -> Artist {
    let shelf = |title: &str, from: usize| Shelf {
        title: title.into(),
        items: (from..from + 8)
            .map(|i| collection(CollectionKind::Album, i))
            .collect(),
    };
    Artist {
        summary: collection(CollectionKind::Artist, n),
        popular: tracks(5),
        shelves: Arc::new([shelf("Albums", 0), shelf("Singles", 5)]),
        extra: crate::finds::artist_extra(),
    }
}
