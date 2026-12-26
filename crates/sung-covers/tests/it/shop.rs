use std::collections::HashMap;
use std::io::{BufRead as _, BufReader, Write as _};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use serde_json::{Value, json};
use sung_covers::{Places, Shop, Song};
use sung_model::{ArtistRef, Source, Track, TrackId};
use sung_net::{Cancel, Client, Error};

/// Answers with what was written down for an address, and with 404 otherwise.
struct Fake {
    site: String,
    asked: Receiver<String>,
}

type Pages = Vec<(String, String)>;

impl Fake {
    fn new(pages: impl FnOnce(&str) -> Pages) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let site = format!("http://{}", listener.local_addr().unwrap());
        let pages: Arc<HashMap<String, String>> = Arc::new(pages(&site).into_iter().collect());
        let (tell, asked) = channel();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let Some(Ok(first)) = lines.next() else {
                    continue;
                };
                while lines
                    .next()
                    .is_some_and(|line| line.is_ok_and(|line| !line.is_empty()))
                {}
                let path = first.split(' ').nth(1).unwrap().to_owned();
                let (status, body) = match pages.get(&path) {
                    Some(body) if body == "busy" => ("429 Busy\r\nRetry-After: 60", ""),
                    Some(body) => ("200 OK", &**body),
                    None => ("404 Not Found", ""),
                };
                let length = body.len();
                // Before the answer, or whoever has that may look too early.
                if tell.send(path).is_err() {
                    return;
                }
                write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
                )
                .ok();
            }
        });
        Self { site, asked }
    }

    fn shop(&self) -> Shop {
        let places = Places {
            search: format!("{}/search", self.site),
            pages: format!("{}/pages", self.site),
            films: format!("{}/films", self.site),
        };
        Shop::new(Client::new("test"), places)
    }

    fn asked(&self) -> Vec<String> {
        self.asked.try_iter().collect()
    }
}

fn song(title: &str, artist: &str, album: Option<&str>, seconds: u64) -> Song {
    Song {
        title: title.into(),
        artist: artist.into(),
        album: album.map(Into::into),
        length: (seconds > 0).then(|| Duration::from_secs(seconds)),
    }
}

fn item(id: u64, title: &str, artist: &str, album: &str, seconds: u64) -> Value {
    json!({
        "collectionId": id, "trackName": title, "artistName": artist, "collectionName": album,
        "trackTimeMillis": seconds * 1000,
        "artworkUrl100": format!("https://is1-ssl.mzstatic.com/image/thumb/{id}.jpg/100x100bb.jpg"),
    })
}

fn edition(id: u64, album: &str, day: &str, songs: u64) -> Value {
    json!({
        "wrapperType": "collection", "collectionId": id, "collectionName": album,
        "artistName": "The Band", "releaseDate": format!("{day}T07:00:00Z"), "trackCount": songs,
    })
}

fn results(items: &[Value]) -> String {
    json!({ "resultCount": items.len(), "results": items }).to_string()
}

const FIND: &str =
    "/search/search?term=The%20Band%20blue%20song&media=music&entity=song&limit=40&country=us";

fn ids(shop: &Shop, song: &Song) -> Vec<u64> {
    let found = shop.albums(song, &Cancel::new()).unwrap();
    found.iter().map(|album| album.id).collect()
}

#[test]
fn what_says_too_little_is_not_looked_for() {
    let track = |title: &str, artist: &str| Track {
        id: TrackId("yt:a".into()),
        source: Source::YouTube,
        remote: "a".into(),
        title: title.into(),
        artists: vec![ArtistRef {
            name: artist.into(),
            id: None,
        }],
        album: None,
        duration: None,
        art: None,
        explicit: false,
    };
    let known = Song::of(&track("Blue Song", "The Band - Topic")).unwrap();
    assert_eq!(known, song("Blue Song", "The Band", None, 0));
    for (title, artist) in [
        ("Blue Song", " - Topic"),
        ("(Official Video)", "The Band"),
        ("...", "A"),
    ] {
        assert_eq!(Song::of(&track(title, artist)), None, "{title} {artist}");
    }
}

#[test]
fn a_song_is_found_on_its_own_album_only() {
    let fake = Fake::new(|_| {
        vec![(
            FIND.into(),
            results(&[
                item(1, "Blue Song (Live)", "The Band", "Blue", 200),
                item(2, "Blue Song", "Another Band", "Blue", 200),
                item(3, "Blue Song", "The Band", "Greatest Hits", 200),
                item(4, "Blue Song", "The Band", "Blue", 260),
                json!({ "trackName": "Blue Song" }),
                json!(null),
                item(5, "BLUE song", "The Bänd", "Blue!", 203),
                item(5, "Blue Song", "The Band", "Blue", 200),
            ]),
        )]
    });
    let shop = fake.shop();
    let found = shop
        .albums(
            &song("Blue Song (Official Video)", "The Band", Some("Blue"), 200),
            &Cancel::new(),
        )
        .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, 5);
    let art = "https://is1-ssl.mzstatic.com/image/thumb/5.jpg/100x100bb.jpg";
    assert_eq!(&*found[0].art.as_ref().unwrap().0, art);
    assert_eq!(fake.asked(), [FIND]);
}

#[test]
fn a_song_that_the_search_does_not_show_is_looked_up_on_its_album() {
    let list = "/search/lookup?id=7&entity=song&limit=200&country=us";
    let fake = Fake::new(|_| {
        vec![
            (
                FIND.into(),
                results(&[item(7, "Red Song", "The Band", "Blue", 100)]),
            ),
            (
                list.into(),
                results(&[
                    json!({ "wrapperType": "collection", "collectionId": 7 }),
                    item(7, "Red Song", "The Band", "Blue", 100),
                    item(7, "Blue Song", "The Band", "Blue", 201),
                ]),
            ),
        ]
    });
    let shop = fake.shop();
    assert_eq!(
        ids(&shop, &song("Blue Song", "The Band", Some("Blue"), 200)),
        [7]
    );
    assert_eq!(fake.asked(), [FIND, list]);
    // The album has no such song, so nothing else is guessed.
    assert_eq!(
        ids(&shop, &song("Blue Song", "The Band", Some("Blue"), 300)),
        [0; 0]
    );
}

#[test]
fn without_an_album_the_first_one_is_meant() {
    let look = |ids: &str| format!("/search/lookup?id={ids}&entity=album&country=us");
    let songs = |ids: &[u64], albums: &[&str]| {
        let items = ids.iter().zip(albums);
        let items = items.map(|(id, album)| item(*id, "Blue Song", "The Band", album, 200));
        results(&items.collect::<Vec<_>>())
    };
    let albums = ["Blue (Deluxe)", "Blue", "Hits", "Blue Song"];
    let editions = |other: &str| {
        results(&[
            edition(1, "Blue (Deluxe)", "1999-01-02", 14),
            edition(2, "Blue", "1999-01-02", 10),
            edition(3, "Hits", other, 20),
            edition(4, "Blue Song", "1998-12-01", 1),
        ])
    };
    let fake = Fake::new(|_| {
        vec![
            (FIND.into(), songs(&[1, 2, 3, 4], &albums)),
            (look("1,2,3,4"), editions("2010-01-01")),
        ]
    });
    let shop = fake.shop();
    // The plain edition comes before the larger one of the same day.
    assert_eq!(
        ids(&shop, &song("Blue Song", "The Band", None, 200)),
        [2, 1]
    );
    assert_eq!(
        ids(
            &shop,
            &song("Blue Song", "The Band", Some("Blue Song - Single"), 200)
        ),
        [2, 1]
    );
    // Nothing tells this from another recording.
    assert_eq!(ids(&shop, &song("Blue Song", "The Band", None, 0)), [0; 0]);
    // Two different albums came out on the first day.
    let fake = Fake::new(|_| {
        vec![
            (FIND.into(), songs(&[1, 2, 3, 4], &albums)),
            (look("1,2,3,4"), editions("1999-01-02")),
        ]
    });
    assert_eq!(
        ids(&fake.shop(), &song("Blue Song", "The Band", None, 200)),
        [0; 0]
    );
}

fn page(id: u64, title: &str, artist: &str, film: &Value) -> String {
    let data = json!({ "data": [{ "data": { "sections": [{ "items": [
        { "id": "something else" },
        {
            "id": format!("album-detail-header - {id}"), "title": title,
            "subtitleLinks": [{ "title": artist }], "videoArtwork": film,
        },
    ] }] } }] });
    format!(
        "<html><script type=\"application/json\" id=\"serialized-server-data\">{data}</script></html>"
    )
}

#[test]
fn the_film_of_an_album_is_followed_to_its_file() {
    let film = |site: &str| {
        json!({ "dictionary": { "motionDetailSquare": {
            "video": format!("{site}/films/a/master.m3u8")
        } } })
    };
    let master = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=900000,CODECS=\"avc1.4d\",RESOLUTION=486x486\n\
                  http://127.0.0.1:1/elsewhere.m3u8\n\
                  #EXT-X-STREAM-INF:BANDWIDTH=900000,CODECS=\"avc1.4d\",RESOLUTION=600x600\nb.m3u8\n";
    let list = "#EXTM3U\n#EXTINF:5,\nb.mp4\n#EXT-X-ENDLIST\n";
    let fake = Fake::new(|site| {
        let items = [
            item(1, "Blue Song", "The Band", "Blue", 200),
            item(2, "Blue Song", "The Band", "Blue", 200),
            item(3, "Blue Song", "The Band", "Blue", 200),
        ];
        vec![
            (FIND.into(), results(&items)),
            (
                "/pages/us/album/1".into(),
                page(1, "Blue", "The Band", &film(site)),
            ),
            (
                "/pages/us/album/2".into(),
                page(2, "Blue", "The Band", &json!(null)),
            ),
            (
                "/pages/us/album/3".into(),
                page(3, "Blue", "The Band", &film("http://127.0.0.1:1")),
            ),
            ("/films/a/master.m3u8".into(), master.into()),
            ("/films/a/b.m3u8".into(), list.into()),
            ("/films/a/b.mp4".into(), "a film".into()),
        ]
    });
    let shop = fake.shop();
    let cancel = Cancel::new();
    let albums = shop
        .albums(&song("Blue Song", "The Band", Some("Blue"), 200), &cancel)
        .unwrap();
    let [one, two, three] = &*albums else {
        panic!("{albums:?}")
    };
    let url = shop.film(one, &cancel).unwrap().unwrap();
    // The stream at another place is not even asked for.
    assert_eq!(url, format!("{}/films/a/b.mp4", fake.site));
    assert_eq!(shop.film(two, &cancel).unwrap(), None);
    assert_eq!(shop.film(three, &cancel).unwrap(), None);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("film");
    shop.download(&url, &path, &cancel).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"a film");
}

#[test]
fn a_shop_that_wants_to_be_left_alone_is() {
    let fake = Fake::new(|_| vec![(FIND.into(), "busy".into())]);
    let shop = fake.shop();
    for _ in 0..3 {
        let answer = shop.albums(&song("Blue Song", "The Band", None, 200), &Cancel::new());
        assert!(
            matches!(answer, Err(Error::Status { code: 429, .. })),
            "{answer:?}"
        );
    }
    assert_eq!(fake.asked().len(), 1);
}
