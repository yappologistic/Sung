//! The real shop: `cargo test -p sung-covers --test it live -- --ignored --nocapture`.

use std::time::{Duration, Instant};

use sung_covers::{Film, Places, Shop, Song};
use sung_net::{Cancel, Client};
use sung_process::Stop;

/// Looks up one song whose album has had a film for years, and fetches that.
#[test]
#[ignore = "needs the network"]
fn a_real_album_has_a_film() {
    let client = Client::new("Mozilla/5.0 (X11; Linux x86_64)");
    let shop = Shop::new(client, Places::default());
    let song = Song {
        title: "Blinding Lights".into(),
        artist: "The Weeknd".into(),
        album: Some("After Hours".into()),
        length: Some(Duration::from_secs(200)),
    };
    let cancel = Cancel::new();
    let begin = Instant::now();
    let albums = shop.albums(&song, &cancel).unwrap();
    println!("{:.2} s: {albums:?}", begin.elapsed().as_secs_f32());
    let film = albums
        .iter()
        .find_map(|album| shop.film(album, &cancel).unwrap())
        .unwrap();
    println!("{:.2} s: {film}", begin.elapsed().as_secs_f32());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("film");
    shop.download(&film, &path, &cancel).unwrap();
    let size = path.metadata().unwrap().len();
    println!("{:.2} s: {size} bytes", begin.elapsed().as_secs_f32());
    println!("{:?}", Film::read(&path, &Stop::new()).unwrap());
}
