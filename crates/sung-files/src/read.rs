//! A file as a song.

use std::fmt::Write as _;
use std::fs;
use std::os::unix::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sha2::{Digest as _, Sha256};
use sung_audio::{About, Error};
use sung_model::{AlbumRef, Art, ArtistRef, Sound, Source, Tags, Track, TrackId};
use sung_process::Stop;

use crate::walk::{File, single, time};

/// A song that was read from its file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// Where it is.
    pub path: PathBuf,
    /// Another one when the file or its cover is changed.
    pub stamp: String,
    /// The song.
    pub track: Track,
    /// What its file says beyond that.
    pub tags: Tags,
}

/// The id that the song in a file gets. It goes by the path alone, so that a file whose tags were
/// changed is still the same song.
pub fn track_id(path: &Path) -> TrackId {
    let mut id = String::from("local_");
    for byte in Sha256::digest(path.as_os_str().as_bytes()) {
        // Writing into a text cannot fail.
        let _ = write!(id, "{byte:02x}");
    }
    TrackId(id.into())
}

/// Reads a single file. `None` if it is not music, or its name is no text.
pub fn read(path: &Path, stop: &Stop) -> Result<Option<Found>, Error> {
    let unread = |error: std::io::Error| Error::Decode(error.to_string());
    match single(path).map_err(unread)? {
        Some(file) => found(file, None, stop).map(Some),
        None => Ok(None),
    }
}

/// Reads a file that was found. `id` is that of the song it is known as.
pub(crate) fn found(file: File, id: Option<TrackId>, stop: &Stop) -> Result<Found, Error> {
    let File { path, stamp, cover } = file;
    let about = About::read(&path, stop)?;
    let art = match cover {
        Some(cover) => picture(&cover),
        None if about.has_picture => picture(&path),
        None => None,
    };
    let track = track(&path, id, &about, art);
    let tags = tags(&about);
    Ok(Found {
        path,
        stamp,
        track,
        tags,
    })
}

/// A picture in a file as it is now, so that another one gets another name.
fn picture(path: &Path) -> Option<Art> {
    let about = fs::metadata(path).ok()?;
    Art::own(&time(&about), path.to_str()?)
}

fn track(path: &Path, id: Option<TrackId>, about: &About, art: Option<Art>) -> Track {
    let name = path.file_stem().and_then(|name| name.to_str());
    let of_album = about.album_artist.as_deref().or(about.artist.as_deref());
    let group = |kind: &str, name: &str| -> Arc<str> { format!("local_{kind}:{name}").into() };
    Track {
        id: id.unwrap_or_else(|| track_id(path)),
        source: Source::Local,
        remote: path.to_string_lossy().into(),
        title: about.title.as_deref().or(name).unwrap_or_default().into(),
        artists: about
            .artist
            .as_deref()
            .map(|name| ArtistRef {
                name: name.into(),
                id: Some(group("artist", &name.to_lowercase())),
            })
            .into_iter()
            .collect(),
        // Two albums called "Greatest Hits" are two because of whose they are.
        album: about.album.as_deref().map(|title| AlbumRef {
            title: title.into(),
            id: Some(group(
                "album",
                &format!("{title}\u{1f}{}", of_album.unwrap_or_default()),
            )),
        }),
        duration: about.length.and_then(Track::length),
        art,
        explicit: false,
    }
}

/// What a file's tags say beyond the song.
pub fn tags(about: &About) -> Tags {
    let shared = |text: &Option<String>| text.as_deref().map(Arc::from);
    Tags {
        album_artist: shared(&about.album_artist),
        composer: shared(&about.composer),
        genre: shared(&about.genre),
        year: about.year,
        number: about.number,
        disc: about.disc,
    }
}

/// What a file's sound is.
pub fn sound(about: &About) -> Sound {
    Sound {
        codec: about.codec.as_deref().map(Arc::from),
        bit_rate: about.bit_rate,
        sample_rate: about.sample_rate,
        depth: about.depth,
        channels: about.channels,
    }
}
