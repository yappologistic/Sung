//! What Apple Music holds, as pages.

use std::sync::Arc;

use serde::Deserialize;
use sung_model::{
    Album, Artist, ArtistRef, Collection, CollectionKind, More, PageBody, PageRequest, Playlist,
    SearchFilter, SearchResults, Shelf, Track, View,
};
use sung_net::{Cancel, escaped};

use crate::connection::{Api, Connection, Trouble};
use crate::rows::{Row, Rows, is_own, remote};

/// The most rows of one collection. Apple gives a hundred at a time.
const MOST: usize = 5_000;

/// A page and where it goes on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    /// The rows, or with an address from before only the new ones.
    pub body: PageBody,
    /// To be given to [`page`] for the rows that follow.
    pub next: Option<Arc<str>>,
}

/// Fetches a page of Apple Music, from `next` if it is about the rows after those that are
/// there. Blocks for as long as Apple takes, which may be seconds.
pub fn page(
    connection: &Connection,
    request: &PageRequest,
    next: Option<&str>,
    cancel: &Cancel,
) -> Result<Answer, Trouble> {
    connection.with(cancel, |api| match request {
        PageRequest::Browse { view, .. } => browse(api, *view, next, cancel),
        PageRequest::Find { query, filter, .. } => find(api, query, *filter, next, cancel),
        PageRequest::Collection(id) => {
            let body = match id.kind {
                CollectionKind::Album => album(api, remote(&id.id), cancel),
                CollectionKind::Artist => artist(api, remote(&id.id), cancel),
                _ => playlist(api, remote(&id.id), cancel),
            }?;
            Ok(Answer { body, next: None })
        }
        PageRequest::Home
        | PageRequest::Search { .. }
        | PageRequest::Own { .. }
        | PageRequest::Explore(_) => Err(Trouble::Gone),
    })
}

fn browse(api: &Api, view: View, next: Option<&str>, cancel: &Cancel) -> Result<Answer, Trouble> {
    let (part, kind) = match view {
        View::Albums => ("albums", CollectionKind::Album),
        View::Artists => ("artists", CollectionKind::Artist),
        View::Playlists => ("playlists", CollectionKind::OnlinePlaylist),
        View::Discover => return chart(api, cancel),
        View::Songs | View::Genres | View::Folders | View::Liked => return Err(Trouble::Gone),
    };
    let first = format!("/v1/me/library/{part}?limit=100");
    let rows: Rows = api.apple(next.unwrap_or(&first), cancel)?;
    let mut results = SearchResults::default();
    let next = fill(&mut results, rows, Some(kind));
    Ok(done(results, next))
}

/// The songs most played in the person's country.
fn chart(api: &Api, cancel: &Cancel) -> Result<Answer, Trouble> {
    #[derive(Deserialize)]
    struct Charts {
        results: ByKind,
    }
    #[derive(Deserialize)]
    struct ByKind {
        #[serde(default)]
        songs: Vec<Rows>,
    }
    let path = api.catalogue("/charts?types=songs&limit=50");
    let charts: Charts = api.apple(&path, cancel)?;
    let mut results = SearchResults::default();
    if let Some(songs) = charts.results.songs.into_iter().next() {
        fill(&mut results, songs, None);
    }
    Ok(done(results, None))
}

fn find(
    api: &Api,
    query: &str,
    filter: SearchFilter,
    next: Option<&str>,
    cancel: &Cancel,
) -> Result<Answer, Trouble> {
    #[derive(Deserialize)]
    struct Found {
        results: ByKind,
    }
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct ByKind {
        songs: Option<Rows>,
        albums: Option<Rows>,
        artists: Option<Rows>,
        playlists: Option<Rows>,
    }
    let types = match filter {
        SearchFilter::All => "songs,albums,artists",
        // It has no videos or podcasts to look for by themselves.
        SearchFilter::Songs | SearchFilter::Videos | SearchFilter::Podcasts => "songs",
        SearchFilter::Albums => "albums",
        SearchFilter::Artists => "artists",
        SearchFilter::Playlists => "playlists",
    };
    let term = escaped(query);
    let first = api.catalogue(&format!("/search?term={term}&types={types}&limit=25"));
    let Found { results: found } = api.apple(next.unwrap_or(&first), cancel)?;
    let mut results = SearchResults::default();
    let mut last = None;
    for (rows, kind) in [
        (found.songs, None),
        (found.albums, Some(CollectionKind::Album)),
        (found.artists, Some(CollectionKind::Artist)),
        (found.playlists, Some(CollectionKind::OnlinePlaylist)),
    ] {
        if let Some(rows) = rows {
            last = fill(&mut results, rows, kind).or(last);
        }
    }
    // A little of everything is a place to choose from and has no end to scroll to.
    Ok(done(results, last.filter(|_| filter != SearchFilter::All)))
}

/// Puts rows where they belong. Returns where the list goes on.
fn fill(results: &mut SearchResults, rows: Rows, kind: Option<CollectionKind>) -> Option<Arc<str>> {
    let next = rows.next().map(Arc::from);
    let Some(kind) = kind else {
        results.tracks = rows.rows().filter_map(Row::track).collect();
        return next;
    };
    let list = rows.rows().filter_map(|row| row.collection(kind)).collect();
    match kind {
        CollectionKind::Album => results.albums = list,
        CollectionKind::Artist => results.artists = list,
        _ => results.playlists = list,
    }
    next
}

fn done(mut results: SearchResults, next: Option<Arc<str>>) -> Answer {
    results.more = if next.is_some() {
        More::There
    } else {
        More::End
    };
    let body = PageBody::Search(results);
    Answer { body, next }
}

/// The address of something in the library or in the catalogue.
fn at(api: &Api, part: &str, id: &str) -> String {
    let id = escaped(id);
    if is_own(&id) {
        format!("/v1/me/library/{part}/{id}")
    } else {
        api.catalogue(&format!("/{part}/{id}"))
    }
}

/// Every row of a list, as far as [`MOST`].
fn all(api: &Api, first: String, cancel: &Cancel) -> Result<Vec<Row>, Trouble> {
    let mut found = Vec::new();
    let mut next = Some(first);
    while let Some(path) = next.take().filter(|_| found.len() < MOST) {
        let rows: Rows = api.apple(&path, cancel)?;
        next = rows
            .next()
            // A list that names itself would never end.
            .filter(|next| *next != path && !rows.data.is_empty())
            .map(str::to_owned);
        found.extend(rows.rows());
    }
    found.truncate(MOST);
    Ok(found)
}

fn head(api: &Api, path: &str, cancel: &Cancel) -> Result<Row, Trouble> {
    let rows: Rows = api.apple(path, cancel)?;
    rows.rows().next().ok_or(Trouble::Gone)
}

fn tracks(api: &Api, path: &str, cancel: &Cancel) -> Result<Arc<[Arc<Track>]>, Trouble> {
    let rows = all(api, format!("{path}/tracks?limit=100"), cancel)?;
    Ok(rows.into_iter().filter_map(Row::track).collect())
}

fn album(api: &Api, id: &str, cancel: &Cancel) -> Result<PageBody, Trouble> {
    let path = at(api, "albums", id);
    let head = head(api, &path, cancel)?;
    let year = head.year();
    let summary = head
        .collection(CollectionKind::Album)
        .ok_or(Trouble::Gone)?;
    let name = Arc::clone(&summary.detail);
    let rows = all(api, format!("{path}/tracks?limit=100"), cancel)?;
    let songs = rows.into_iter().filter_map(|row| {
        let disc = row.disc();
        Some((row.track()?, disc))
    });
    let (tracks, discs): (Vec<_>, Vec<_>) = songs.unzip();
    let artist = (!name.is_empty()).then_some(ArtistRef { name, id: None });
    Ok(PageBody::Album(Album {
        summary,
        artists: artist.into_iter().collect(),
        year,
        tracks: tracks.into(),
        discs: Album::on_discs(discs.into_iter()),
        extra: Arc::default(),
    }))
}

fn playlist(api: &Api, id: &str, cancel: &Cancel) -> Result<PageBody, Trouble> {
    let path = at(api, "playlists", id);
    let summary = head(api, &path, cancel)?
        .collection(CollectionKind::OnlinePlaylist)
        .ok_or(Trouble::Gone)?;
    Ok(PageBody::Playlist(Playlist {
        summary,
        editable: false,
        more: More::End,
        tracks: tracks(api, &path, cancel)?,
        show: None,
    }))
}

fn artist(api: &Api, id: &str, cancel: &Cancel) -> Result<PageBody, Trouble> {
    let path = at(api, "artists", id);
    let summary = head(api, &path, cancel)?
        .collection(CollectionKind::Artist)
        .ok_or(Trouble::Gone)?;
    let rows = all(api, format!("{path}/albums?limit=100"), cancel)?;
    let albums: Arc<[Collection]> = rows
        .into_iter()
        .filter_map(|row| row.collection(CollectionKind::Album))
        .collect();
    let shelf = (!albums.is_empty()).then(|| Shelf {
        title: "Albums".into(),
        items: albums,
    });
    Ok(PageBody::Artist(Artist {
        summary,
        popular: Arc::default(),
        shelves: shelf.into_iter().collect(),
        extra: Arc::default(),
    }))
}
