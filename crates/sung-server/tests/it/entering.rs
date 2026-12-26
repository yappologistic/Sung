//! Who gets in, and what a server that is not there or is another one looks like.

use std::thread;
use std::time::{Duration, Instant};

use sung_model::{Link, Secret, Source, View};
use sung_net::Cancel;
use sung_server::{Account, Key, Trouble};

use crate::rig::{BOTH, PASSWORD, Rig, Server};

#[test]
fn the_right_password_gets_in_and_is_in_no_address() {
    for source in BOTH {
        let rig = Rig::new(source);
        rig.connection.reach(&rig.cancel).unwrap();
        let about = rig.connection.about(&rig.cancel).unwrap();
        let name = ["Navidrome 0.58.0", "Jellyfin 10.10.3"];
        assert_eq!(&*about.name, name[usize::from(source == Source::Jellyfin)]);
        let folders: Vec<_> = about.folders.iter().map(|folder| &*folder.name).collect();
        assert_eq!(folders, ["Music", "Spoken"]);
        assert_eq!(about.liked.len(), 1);
        assert_eq!(about.rates, source == Source::Subsonic);
        let links = rig.links.lock().clone();
        assert_eq!(links, [Link::Connecting, Link::Ready]);
        let log = rig.server.log();
        for word in ["same", "key-of-ann"] {
            assert!(!log.contains(word), "{log}");
        }
    }
}

#[test]
fn jellyfin_is_asked_with_the_key_the_next_time() {
    let server = Server::start(Source::Jellyfin, &[]);
    let rig = Rig::with(server);
    let kept = rig
        .connection
        .sign_in(rig.server.account(), &rig.cancel)
        .unwrap();
    let Key::Token { token, .. } = &kept.key else {
        panic!("the password would be kept")
    };
    assert_eq!(token.reveal(), "key-of-ann");
    assert!(!kept.device.is_empty());
    let printed = format!("{kept:?}");
    assert!(!printed.contains("key-of-ann"), "{printed}");
    let before = rig.server.log().matches("AuthenticateByName").count();
    let again = rig.connection.sign_in(kept.clone(), &rig.cancel).unwrap();
    assert_eq!(again, kept, "the same computer to the server, too");
    assert_eq!(
        rig.server.log().matches("AuthenticateByName").count(),
        before
    );
}

#[test]
fn what_is_wrong_is_told_apart() {
    for source in BOTH {
        let rig = Rig::new(source);
        let enter = |account: Account| rig.connection.sign_in(account, &rig.cancel);
        let right = rig.server.account();
        let wrong = Account {
            key: Key::Password(Secret::new("sesame")),
            ..right.clone()
        };
        assert_eq!(enter(wrong), Err(Trouble::Refused));
        let nowhere = Account {
            // A port nobody listens to.
            address: "http://127.0.0.1:9".into(),
            ..right.clone()
        };
        assert_eq!(enter(nowhere), Err(Trouble::Absent));
        let path = Account {
            address: format!("{}/files", rig.server.address).into(),
            ..right.clone()
        };
        assert_eq!(enter(path), Err(Trouble::Stranger));
        rig.server.state("words=1");
        assert_eq!(enter(right), Err(Trouble::Stranger));
    }
    // One that is there and speaks the other language.
    let other = Server::start(Source::Jellyfin, &[]);
    let rig = Rig::new(Source::Subsonic);
    let account = Account {
        address: other.address.clone(),
        ..rig.server.account()
    };
    let answer = rig.connection.sign_in(account, &rig.cancel);
    assert_eq!(answer, Err(Trouble::Stranger));
}

#[test]
fn a_server_that_goes_away_is_missed_and_found_again() {
    for source in BOTH {
        let rig = Rig::new(source);
        let art = rig.song("Song 0-0").art.clone().unwrap();
        rig.server.state("away=1");
        let request = rig.request(View::Artists);
        assert_eq!(rig.page(&request, None, None), Err(Trouble::Absent));
        assert_eq!(rig.links.lock().last(), Some(&Link::Absent));
        assert_eq!(rig.page(&request, None, None), Err(Trouble::Absent));
        rig.server.state("away=0");
        // A cover is not tried again at once. A page is, because somebody looks at it.
        let cover = || rig.connection.cover(&art, 100, &rig.cancel);
        assert_eq!(cover(), Err(Trouble::Absent));
        assert!(rig.page(&request, None, None).is_ok());
        assert_eq!(rig.links.lock().last(), Some(&Link::Ready));
        assert!(cover().is_ok());
        // The key does not fit any more.
        rig.server.state("refuse=1");
        assert_eq!(rig.page(&request, None, None), Err(Trouble::Refused));
        assert_eq!(rig.links.lock().last(), Some(&Link::Refused));
        rig.connection.set(None);
        assert_eq!(rig.links.lock().last(), Some(&Link::Off));
        assert_eq!(rig.page(&request, None, None), Err(Trouble::Elsewhere));
    }
}

#[test]
fn nobody_waits_for_a_slow_server_that_does_not_want_to() {
    for source in BOTH {
        let rig = Rig::new(source);
        rig.server.state("slow=20");
        let begin = Instant::now();
        let ends = Cancel::new();
        thread::scope(|scope| {
            // Two at once: one connects and the other waits for it.
            for _ in 0..2 {
                let (rig, ends) = (&rig, &ends);
                scope.spawn(move || {
                    assert_eq!(rig.connection.reach(ends), Err(Trouble::Cancelled));
                });
            }
            thread::sleep(Duration::from_millis(200));
            ends.cancel();
        });
        assert!(begin.elapsed() < Duration::from_secs(5));
    }
}

#[test]
fn a_connection_is_made_once_however_many_ask() {
    let rig = Rig::new(Source::Jellyfin);
    let before = rig.server.log().matches("Users/Me").count();
    thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| rig.connection.reach(&rig.cancel).unwrap());
        }
    });
    assert_eq!(rig.server.log().matches("Users/Me").count(), before + 1);
}

#[test]
fn the_password_is_never_printed() {
    let server = Server::start(Source::Subsonic, &[]);
    let account = server.account();
    assert!(!format!("{account:?}").contains(PASSWORD));
}
