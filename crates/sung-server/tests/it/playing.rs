//! Sound, covers, words, the kept queue, and what the server hears about it.

use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use serde_json::json;
use sung_model::{ServerQuality, Source, Track};
use sung_net::{Client, Download};
use sung_server::{Connection, KeptQueue, Place, Report, Reports, Trouble};

use crate::rig::{BOTH, Rig, Server, until};

fn fetch(rig: &Rig, place: &Place) -> Result<Vec<u8>, sung_net::Error> {
    let file = tempfile::NamedTempFile::new().unwrap();
    let what = Download {
        url: &place.url,
        headers: &place.headers,
        max_bytes: 1 << 24,
    };
    let client = Client::new("test");
    client.download(&what, file.path(), &rig.cancel, |_| {})?;
    Ok(std::fs::read(file.path()).unwrap())
}

#[test]
fn the_sound_comes_as_it_is_or_smaller() {
    for source in BOTH {
        let rig = Rig::new(source);
        let song = rig.song("Song 0-0");
        let sound = |quality| rig.connection.sound(&song, quality, &rig.cancel).unwrap();
        let whole = fetch(&rig, &sound(ServerQuality::Original)).unwrap();
        assert!(whole.starts_with(b"RIFF") && whole.len() > 500_000);
        fetch(&rig, &sound(ServerQuality::Medium)).unwrap();
        let log = rig.server.log();
        let asked: [&str; 2] = if source == Source::Jellyfin {
            ["/Audio/s0-0/stream?Static=true", "AudioBitRate=192000"]
        } else {
            ["format=raw", "maxBitRate=192"]
        };
        assert!(asked.iter().all(|part| log.contains(part)), "{log}");
        assert_eq!(format!("{:?}", sound(ServerQuality::Low)), "Place(…)");
    }
}

/// Subsonic says that a song is gone in an answer that is a success.
#[test]
fn words_are_not_taken_for_a_song() {
    for source in BOTH {
        let rig = Rig::new(source);
        let song = rig.song("Song 0-0");
        let quality = ServerQuality::Original;
        let mut place = rig.connection.sound(&song, quality, &rig.cancel).unwrap();
        place.url = place.url.replace("s0-0", "s999-0");
        assert!(fetch(&rig, &place).is_err());
    }
}

#[test]
fn a_cover_is_as_wide_as_it_is_drawn() {
    for source in BOTH {
        let rig = Rig::new(source);
        let art = rig.song("Song 0-0").art.clone().unwrap();
        assert!(Connection::is_cover(&art));
        let place = rig.connection.cover(&art, 160, &rig.cancel).unwrap();
        let bytes = fetch(&rig, &place).unwrap();
        // The width, as a PNG says it.
        assert_eq!(bytes[16..20], 160_u32.to_be_bytes());
    }
}

#[test]
fn the_words_have_their_times_moved_as_the_server_says() {
    for source in BOTH {
        let rig = Rig::new(source);
        let words = |title: &str| {
            let song = rig.song(title);
            rig.connection.lyrics(&song, &rig.cancel).unwrap()
        };
        let timed = words("Song 0-0").unwrap();
        assert_eq!(timed, "[00:01.000]one\n[01:00.750]two\n");
        let plain = (source == Source::Subsonic).then_some("plain\nwords");
        assert_eq!(words("Song 0-1").as_deref(), plain);
        assert_eq!(words("Song 0-2"), None);
    }
    let rig = Rig::with(Server::start(Source::Subsonic, &["old"]));
    let song = rig.song("Song 0-1");
    let words = rig.connection.lyrics(&song, &rig.cancel).unwrap();
    assert_eq!(words.as_deref(), Some("plain\nwords"));
}

#[test]
fn subsonic_keeps_a_queue() {
    let rig = Rig::new(Source::Subsonic);
    assert_eq!(rig.connection.take_queue(&rig.cancel), Ok(None));
    let tracks: Vec<_> = ["Song 0-0", "Song 0-1", "Song 0-2"]
        .map(|title| rig.song(title))
        .into();
    let queue = KeptQueue {
        tracks,
        current: 1,
        at: Duration::from_millis(1_234),
    };
    let sent = rig.connection.send_queue(&queue, &rig.cancel).unwrap();
    assert_eq!((sent.new, sent.others), (3, 0));
    assert_eq!(rig.connection.take_queue(&rig.cancel), Ok(Some(queue)));
    let rig = Rig::new(Source::Jellyfin);
    let answer = rig.connection.take_queue(&rig.cancel);
    assert_eq!(answer, Err(Trouble::Unable));
}

/// What a server says is added to and taken from, and the largest number it can say is one of them.
#[test]
fn numbers_at_their_ends_are_taken() {
    for source in BOTH {
        let rig = Rig::new(source);
        let song = rig.song("Song 0-0");
        let queue = KeptQueue {
            tracks: vec![Arc::clone(&song)],
            current: 0,
            at: Duration::ZERO,
        };
        if source == Source::Subsonic {
            rig.connection.send_queue(&queue, &rig.cancel).unwrap();
        }
        rig.server.state("ends=1");
        let words = rig.connection.lyrics(&song, &rig.cancel).unwrap();
        assert!(words.unwrap().ends_with("]one\n"));
        if source == Source::Subsonic {
            let taken = rig.connection.take_queue(&rig.cancel).unwrap().unwrap();
            assert_eq!(taken.at, Track::LONGEST);
        }
    }
}

#[test]
fn what_is_played_is_reported_in_order() {
    for source in BOTH {
        let rig = Rig::new(source);
        let song = rig.song("Song 0-0");
        let reports = Reports::new(rig.connection.clone()).unwrap();
        let begun = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000);
        let at = |seconds, paused| Report::At {
            track: Arc::clone(&song),
            at: Duration::from_secs(seconds),
            paused,
        };
        reports.tell(Report::Started(Arc::clone(&song)));
        let count = || rig.server.state("")["reports"].as_array().unwrap().len();
        until(|| count() == 1);
        reports.tell(at(1, true));
        reports.tell(Report::Heard(Arc::clone(&song), begun));
        reports.tell(Report::Stopped {
            track: Arc::clone(&song),
            at: Duration::from_secs(2),
        });
        // Closing waits for what is not told yet.
        drop(reports);
        let heard = rig.server.state("")["reports"].clone();
        if source == Source::Subsonic {
            let wanted = json!([["false", "s0-0", null], ["true", "s0-0", 1_000_000]]);
            assert_eq!(heard, wanted);
            continue;
        }
        let kinds: Vec<_> = heard
            .as_array()
            .unwrap()
            .iter()
            .map(|one| &one[0])
            .collect();
        assert_eq!(kinds, ["Playing", "Progress", "Stopped"]);
        assert_eq!(heard[1][1]["IsPaused"], true);
        assert_eq!(heard[2][1]["PositionTicks"], 20_000_000);
        assert_eq!(heard[2][1]["ItemId"], "s0-0");
    }
}

#[test]
fn a_server_that_is_slow_does_not_hold_up_the_end() {
    let rig = Rig::new(Source::Jellyfin);
    let song = rig.song("Song 0-0");
    let reports = Reports::new(rig.connection.clone()).unwrap();
    rig.server.state("slow=20");
    for second in 0..100 {
        reports.tell(Report::Started(Arc::clone(&song)));
        reports.tell(Report::At {
            track: Arc::clone(&song),
            at: Duration::from_secs(second),
            paused: false,
        });
    }
    let begin = Instant::now();
    drop(reports);
    assert!(
        begin.elapsed() < Duration::from_secs(2),
        "{:?}",
        begin.elapsed()
    );
}
