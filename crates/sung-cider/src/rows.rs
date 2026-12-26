//! Apple's rows as songs and groups. Whatever is missing or strange in a row costs that row or
//! that field and nothing else.

use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Deserializer};
use serde_json::Value;
use sung_model::{
    AlbumRef, Art, ArtistRef, Collection, CollectionId, CollectionKind, Source, Track, TrackId,
};

/// What ids of this source start with.
const PREFIX: &str = "am_";
/// The width of covers, in pixels: what the player shows at most.
const COVER: &str = "600";

/// A list and the address of what follows it.
#[derive(Debug, Default, Deserialize)]
pub(crate) struct Rows {
    #[serde(default)]
    pub(crate) data: Vec<Value>,
    #[serde(default, deserialize_with = "lenient")]
    next: Option<String>,
}

impl Rows {
    /// Where the list goes on.
    pub(crate) fn next(&self) -> Option<&str> {
        // It is sent back as it is, so it has to be an address there.
        self.next.as_deref().filter(|next| next.starts_with("/v1/"))
    }

    pub(crate) fn rows(self) -> impl Iterator<Item = Row> {
        let rows = self.data.into_iter();
        rows.filter_map(|row| serde_json::from_value(row).ok())
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct Row {
    id: String,
    #[serde(default, deserialize_with = "lenient")]
    attributes: Option<Attributes>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Attributes {
    #[serde(deserialize_with = "lenient")]
    name: Option<String>,
    #[serde(deserialize_with = "lenient")]
    artist_name: Option<String>,
    #[serde(deserialize_with = "lenient")]
    curator_name: Option<String>,
    #[serde(deserialize_with = "lenient")]
    album_name: Option<String>,
    #[serde(deserialize_with = "lenient")]
    duration_in_millis: Option<f64>,
    #[serde(deserialize_with = "lenient")]
    disc_number: Option<u16>,
    #[serde(deserialize_with = "lenient")]
    release_date: Option<String>,
    #[serde(deserialize_with = "lenient")]
    content_rating: Option<String>,
    #[serde(deserialize_with = "lenient")]
    artwork: Option<Artwork>,
    #[serde(deserialize_with = "lenient")]
    play_params: Option<PlayParams>,
}

#[derive(Debug, Deserialize)]
struct Artwork {
    url: String,
}

/// What Cider needs to play a song.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct PlayParams {
    #[serde(deserialize_with = "lenient")]
    pub(crate) id: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub(crate) catalog_id: Option<String>,
}

/// A value, or nothing where another kind of value stands.
pub(crate) fn lenient<'de, D: Deserializer<'de>, T: serde::de::DeserializeOwned>(
    from: D,
) -> Result<Option<T>, D::Error> {
    let value = Value::deserialize(from)?;
    Ok(serde_json::from_value(value).ok())
}

/// Whether this names something in the person's own library: `l.` albums, `p.` playlists, `r.`
/// artists and `i.` songs. Ids of the catalogue are numbers, and its playlists start with `pl.`.
pub(crate) fn is_own(id: &str) -> bool {
    matches!(id.as_bytes(), [b'l' | b'p' | b'r' | b'i', b'.', _, ..])
}

/// The id at Apple of a [`TrackId`] or a [`CollectionId`].
pub(crate) fn remote(id: &str) -> &str {
    id.strip_prefix(PREFIX).unwrap_or(id)
}

/// A length, if it is one.
pub(crate) fn length(millis: Option<f64>) -> Option<Duration> {
    Track::length(Duration::try_from_secs_f64(millis? / 1000.0).ok()?)
}

/// Apple writes the address of a picture with places for its size and format.
fn cover(url: &str) -> Option<Art> {
    let filled = url
        .replace("{w}", COVER)
        .replace("{h}", COVER)
        .replace("{c}", "bb")
        .replace("{f}", "jpg");
    filled.starts_with("https://").then(|| Art(filled.into()))
}

impl Row {
    /// `None` for one that cannot be played, because Apple does not carry it any more.
    pub(crate) fn track(self) -> Option<Arc<Track>> {
        let attributes = self.attributes?;
        let play = attributes.play_params?;
        // What is in the catalogue is named as there. Then a song is the same one in the
        // library, in the chart and in what Cider says it plays.
        let remote: Arc<str> = play.catalog_id.unwrap_or(self.id).into();
        let artist = attributes.artist_name.into_iter();
        Some(Arc::new(Track {
            id: TrackId(format!("{PREFIX}{remote}").into()),
            source: Source::AppleMusic,
            remote,
            title: attributes.name?.into(),
            artists: artist
                .map(|name| ArtistRef {
                    name: name.into(),
                    id: None,
                })
                .collect(),
            album: attributes.album_name.map(|title| AlbumRef {
                title: title.into(),
                id: None,
            }),
            duration: length(attributes.duration_in_millis),
            art: attributes.artwork.and_then(|art| cover(&art.url)),
            explicit: attributes.content_rating.as_deref() == Some("explicit"),
        }))
    }

    pub(crate) fn collection(self, kind: CollectionKind) -> Option<Collection> {
        let attributes = self.attributes?;
        let detail = attributes.artist_name.or(attributes.curator_name);
        Some(Collection {
            id: CollectionId {
                kind,
                id: format!("{PREFIX}{}", self.id).into(),
            },
            title: attributes.name?.into(),
            detail: detail.unwrap_or_default().into(),
            art: attributes.artwork.and_then(|art| cover(&art.url)),
        })
    }

    /// Which disc of its album a song is on.
    pub(crate) fn disc(&self) -> Option<u16> {
        self.attributes.as_ref()?.disc_number
    }

    pub(crate) fn year(&self) -> Option<Arc<str>> {
        let date = self.attributes.as_ref()?.release_date.as_deref()?;
        let year = date.get(..4)?;
        year.bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| year.into())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn row(value: Value) -> Row {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn a_song_is_the_same_one_in_the_library_and_in_the_catalogue() {
        let attributes = |params: Value| {
            json!({"name": "Numb", "artistName": "Elder", "albumName": "Light",
                "durationInMillis": 201_500, "contentRating": "explicit",
                "artwork": {"url": "https://a.example/{w}x{h}{c}.{f}"}, "playParams": params})
        };
        let own = row(json!({"id": "i.aaa", "attributes":
            attributes(json!({"id": "i.aaa", "isLibrary": true, "catalogId": "174"}))}));
        let there = row(json!({"id": "174", "attributes": attributes(json!({"id": "174"}))}));
        let own = own.track().unwrap();
        assert_eq!(Some(&own), there.track().as_ref());
        assert_eq!(&*own.id.0, "am_174");
        assert_eq!(own.duration, Some(Duration::from_millis(201_500)));
        assert_eq!(
            own.art.as_ref().unwrap().0.as_ref(),
            "https://a.example/600x600bb.jpg"
        );
        assert!(own.explicit && Source::of(&own.id.0) == Source::AppleMusic);
        let only_own = row(json!({"id": "i.b", "attributes": attributes(json!({"id": "i.b"}))}));
        assert_eq!(&*only_own.track().unwrap().remote, "i.b");
    }

    /// Every field of a row replaced by every kind of value: the list always arrives, and the
    /// rows around the strange one with it.
    #[test]
    fn a_strange_row_costs_only_itself() {
        let good = json!({"id": "1", "attributes": {"name": "A", "artistName": "B",
            "albumName": "C", "durationInMillis": 1000, "releaseDate": "2016-07-15",
            "artwork": {"url": "https://a"}, "playParams": {"id": "1", "catalogId": "1"}}});
        let odd = [
            json!(null),
            json!(-1.5e300),
            json!("x"),
            json!([1]),
            json!({"url": 4}),
            json!(true),
        ];
        let places = [
            "/id",
            "/attributes",
            "/attributes/name",
            "/attributes/artistName",
            "/attributes/albumName",
            "/attributes/durationInMillis",
            "/attributes/releaseDate",
            "/attributes/artwork",
            "/attributes/artwork/url",
            "/attributes/playParams",
            "/attributes/playParams/id",
            "/attributes/playParams/catalogId",
        ];
        for place in places {
            for value in &odd {
                let mut strange = good.clone();
                *strange.pointer_mut(place).unwrap() = value.clone();
                let list = json!({"data": [good, strange, 7, good], "next": value});
                let list: Rows = serde_json::from_value(list).unwrap();
                assert_eq!(list.next(), None);
                let rows: Vec<Row> = list.rows().collect();
                assert!(rows.len() >= 2);
                let years = rows.iter().filter(|row| row.year().is_some()).count();
                assert!(years >= 2);
                let tracks = rows.into_iter().filter_map(Row::track).count();
                assert!(tracks >= 2, "{place} {value}");
            }
        }
    }
}
