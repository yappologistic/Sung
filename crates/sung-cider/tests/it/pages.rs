//! What Apple Music holds.

use std::time::{Duration, Instant};

use sung_cider::{Account, Answer, Connection, Trouble, page};
use sung_model::{
    CollectionId, CollectionKind, Link, More, PageBody, PageRequest, SearchFilter, SearchResults,
    Source, View,
};
use sung_net::{Cancel, Client};

use crate::rig::{Cider, TOKEN};

fn browse(view: View) -> PageRequest {
    PageRequest::Browse {
        source: Source::AppleMusic,
        view,
    }
}

fn find(query: &str, filter: SearchFilter) -> PageRequest {
    PageRequest::Find {
        source: Source::AppleMusic,
        query: query.into(),
        filter,
    }
}

fn group(kind: CollectionKind, id: &str) -> PageRequest {
    PageRequest::Collection(CollectionId {
        kind,
        id: id.into(),
    })
}

fn results(answer: &Answer) -> &SearchResults {
    match &answer.body {
        PageBody::Search(results) => results,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_library_comes_a_hundred_at_a_time() {
    let cider = Cider::start();
    let (connection, links) = cider.connection(TOKEN);
    let cancel = Cancel::new();
    let ask = |next: Option<&str>| page(&connection, &browse(View::Albums), next, &cancel).unwrap();
    let mut answer = ask(None);
    assert_eq!(*links.lock(), [Link::Connecting, Link::Ready]);
    let mut albums = Vec::new();
    for rows in [100, 100, 30] {
        let found = results(&answer);
        assert_eq!(found.albums.len(), rows);
        albums.extend(found.albums.iter().map(|album| album.id.id.clone()));
        let more = answer.next.clone();
        let wanted = if more.is_some() {
            More::There
        } else {
            More::End
        };
        assert_eq!(found.more, wanted);
        if let Some(next) = more {
            answer = ask(Some(&next));
        }
    }
    assert_eq!((&*albums[0], &*albums[229]), ("am_l.0", "am_l.229"));
    let artists = page(&connection, &browse(View::Artists), None, &cancel).unwrap();
    assert_eq!(&*results(&artists).artists[0].title, "Elder");
    let playlists = page(&connection, &browse(View::Playlists), None, &cancel).unwrap();
    assert_eq!(&*results(&playlists).playlists[0].id.id, "am_p.mix");
    let chart = page(&connection, &browse(View::Discover), None, &cancel).unwrap();
    assert_eq!(results(&chart).tracks.len(), 2);
    // It connected once, and every request had the token.
    assert_eq!(cider.asked("/active").len(), 1);
    assert!(cider.asked("").iter().all(|one| one[3] == TOKEN));
}

#[test]
fn searching_finds_songs_albums_and_artists() {
    let cider = Cider::start();
    let (connection, _) = cider.connection(TOKEN);
    let cancel = Cancel::new();
    let all = page(
        &connection,
        &find("light", SearchFilter::All),
        None,
        &cancel,
    )
    .unwrap();
    let found = results(&all);
    assert_eq!((found.albums.len(), found.more), (1, More::End));
    let songs = find("song 1", SearchFilter::Songs);
    let first = page(&connection, &songs, None, &cancel).unwrap();
    assert_eq!(results(&first).tracks.len(), 25);
    let next = first.next.unwrap();
    let second = page(&connection, &songs, Some(&next), &cancel).unwrap();
    assert_ne!(results(&second).tracks[0], results_track(&first.body));
    let none = page(
        &connection,
        &find("&types=x#/", SearchFilter::All),
        None,
        &cancel,
    )
    .unwrap();
    assert_eq!(results(&none), &SearchResults::default());
}

fn results_track(body: &PageBody) -> std::sync::Arc<sung_model::Track> {
    match body {
        PageBody::Search(results) => results.tracks[0].clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn groups_come_whole() {
    let cider = Cider::start();
    let (connection, _) = cider.connection(TOKEN);
    let cancel = Cancel::new();
    let ask = |kind, id: &str| page(&connection, &group(kind, id), None, &cancel);
    let PageBody::Album(album) = ask(CollectionKind::Album, "am_l.1").unwrap().body else {
        panic!()
    };
    assert_eq!(
        (&*album.summary.title, album.year.as_deref()),
        ("Light", Some("2016"))
    );
    // One of five is not carried any more and cannot be played.
    let songs: Vec<_> = album.tracks.iter().map(|track| &*track.id.0).collect();
    assert_eq!(songs, ["am_174", "am_175", "am_176", "am_i.d"]);
    assert_eq!(*album.discs, [1, 1, 1, 2]);
    let list = ask(CollectionKind::OnlinePlaylist, "am_p.mix")
        .unwrap()
        .body;
    let PageBody::Playlist(list) = list else {
        panic!()
    };
    assert_eq!((list.tracks.len(), list.editable), (150, false));
    let PageBody::Artist(artist) = ask(CollectionKind::Artist, "am_r.1").unwrap().body else {
        panic!()
    };
    assert_eq!(artist.shelves[0].items.len(), 3);
    assert_eq!(ask(CollectionKind::Album, "am_l.9999"), Err(Trouble::Gone));
}

#[test]
fn every_way_not_to_be_let_in_is_told_apart() {
    let mut cider = Cider::start();
    let cancel = Cancel::new();
    let (connection, links) = cider.connection("another");
    assert_eq!(connection.reach(&cancel), Err(Trouble::Refused));
    assert_eq!(*links.lock(), [Link::Connecting, Link::Refused]);
    // The right token later is all it takes.
    connection.set(Some(cider.account(TOKEN)));
    assert_eq!(connection.reach(&cancel), Ok(()));
    links.lock().clear();
    cider.close();
    let gone = page(&connection, &browse(View::Albums), None, &cancel);
    assert_eq!(gone, Err(Trouble::Absent));
    assert_eq!(*links.lock(), [Link::Absent]);
    connection.set(None);
    assert_eq!(links.lock().last(), Some(&Link::Off));
}

#[test]
fn another_program_at_that_address_is_no_cider() {
    // It takes the connection and says something that is not HTTP, or nothing.
    for says in [
        &b"220 smtp ready\r\n"[..],
        b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello",
    ] {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            use std::io::{Read as _, Write as _};
            for stream in listener.incoming().take(8) {
                let mut stream = stream.unwrap();
                let _ = stream.read(&mut [0; 2048]);
                stream.write_all(says).ok();
            }
        });
        let connection = Connection::new(Client::new("test"), |_| ());
        connection.set(Some(Account {
            address: address.into(),
            token: None,
        }));
        let answer = connection.reach(&Cancel::new());
        assert!(
            matches!(
                answer,
                Err(Trouble::Stranger | Trouble::Silent | Trouble::Absent)
            ),
            "{answer:?}"
        );
    }
}

#[test]
fn whoever_waits_for_an_answer_can_leave() {
    // It takes the connection and never answers.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let connection = Connection::new(Client::new("test"), |_| ());
    connection.set(Some(Account {
        address: address.into(),
        token: None,
    }));
    let cancels = [Cancel::new(), Cancel::new()];
    let begin = Instant::now();
    std::thread::scope(|scope| {
        for cancel in &cancels {
            let connection = &connection;
            scope.spawn(move || assert_eq!(connection.reach(cancel), Err(Trouble::Cancelled)));
        }
        std::thread::park_timeout(Duration::from_millis(200));
        cancels.iter().for_each(Cancel::cancel);
    });
    assert!(begin.elapsed() < Duration::from_secs(1));
}
