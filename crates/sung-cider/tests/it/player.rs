//! Cider's player from afar.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use serde_json::json;
use sung_cider::{Event, Remote, Song, Trouble};
use sung_model::{Source, Track, TrackId};
use sung_testkit::assert_no_leak;

use crate::rig::{Cider, TOKEN};

const SECOND: Duration = Duration::from_secs(1);
const PATIENCE: Duration = Duration::from_secs(10);

fn song(key: u64, remote: &str, start: Duration) -> Song {
    let track = Track {
        id: TrackId(format!("am_{remote}").into()),
        source: Source::AppleMusic,
        remote: remote.into(),
        title: "A song".into(),
        artists: Vec::new(),
        album: None,
        duration: None,
        art: None,
        explicit: false,
    };
    Song {
        key,
        track: Arc::new(track),
        start,
    }
}

fn remote(cider: &Cider) -> (Remote, Receiver<Event>) {
    let (connection, _) = cider.connection(TOKEN);
    let (told, inbox) = channel();
    let remote = Remote::start(connection, move |event| {
        told.send(event).ok();
    });
    (remote.unwrap(), inbox)
}

fn next(inbox: &Receiver<Event>, wanted: impl Fn(&Event) -> bool) -> Event {
    loop {
        let event = inbox.recv_timeout(PATIENCE).unwrap();
        if wanted(&event) {
            return event;
        }
    }
}

/// Waits until Cider is like this.
fn until(cider: &Cider, wanted: impl Fn(&serde_json::Value) -> bool) {
    let begin = Instant::now();
    loop {
        let state = cider.state();
        if wanted(&state) {
            return;
        }
        assert!(begin.elapsed() < PATIENCE, "{state}");
        std::thread::park_timeout(Duration::from_millis(10));
    }
}

#[test]
fn songs_follow_each_other_and_cider_is_left_as_it_was() {
    let cider = Cider::start();
    let (remote, inbox) = remote(&cider);
    remote.volume(0.3);
    remote.load(song(1, "174", Duration::ZERO));
    remote.play();
    let begun = next(&inbox, |event| matches!(event, Event::Sounding { .. }));
    assert!(matches!(begun, Event::Sounding { key: 1, .. }));
    assert_eq!(cider.state()["autoplay"], false);
    until(&cider, |state| state["volume"] == json!(0.3_f32));
    let Event::Over {
        key: 1,
        listened,
        finished: true,
    } = next(&inbox, |event| matches!(event, Event::Over { .. }))
    else {
        panic!()
    };
    assert!(listened.abs_diff(3 * SECOND) < SECOND / 2, "{listened:?}");
    // What is only in the library is named in another way.
    remote.load(song(2, "i.d", Duration::ZERO));
    next(&inbox, |event| {
        matches!(event, Event::Sounding { key: 2, .. })
    });
    remote.release();
    next(&inbox, |event| {
        matches!(
            event,
            Event::Over {
                key: 2,
                finished: false,
                ..
            }
        )
    });
    until(&cider, |state| {
        state["autoplay"] == true && state["playing"] == false
    });
}

#[test]
fn pause_seek_and_the_middle_of_a_song() {
    let cider = Cider::start();
    let (remote, inbox) = remote(&cider);
    remote.load(song(1, "176", 50 * SECOND));
    remote.play();
    next(&inbox, |event| matches!(event, Event::Sounding { .. }));
    until(&cider, |state| state["at"].as_f64().unwrap() >= 50.0);
    remote.pause();
    until(&cider, |state| state["playing"] == false);
    // Many places on the way, the last counts.
    for to in 100..110 {
        remote.seek(to * SECOND);
    }
    remote.play();
    let event = next(&inbox, |event| matches!(event, Event::Sounding { .. }));
    assert!(matches!(event, Event::Sounding { at, .. } if at == 109 * SECOND));
    until(&cider, |state| {
        state["playing"] == true && state["at"].as_f64().unwrap() >= 109.0
    });
}

#[test]
fn what_somebody_does_at_cider_is_followed() {
    let cider = Cider::start();
    let (remote, inbox) = remote(&cider);
    remote.load(song(1, "176", Duration::ZERO));
    remote.play();
    next(&inbox, |event| matches!(event, Event::Sounding { .. }));
    // After the time in which it may still be busy with what we asked.
    std::thread::park_timeout(3 * SECOND);
    cider.set(&json!({"playing": false}));
    next(&inbox, |event| {
        matches!(event, Event::Paused { key: 1, .. })
    });
    cider.set(&json!({"playing": true}));
    next(&inbox, |event| matches!(event, Event::Sounding { .. }));
    cider.set(&json!({"song": "999"}));
    next(&inbox, |event| matches!(event, Event::Taken { key: 1, .. }));
    next(&inbox, |event| {
        matches!(
            event,
            Event::Over {
                key: 1,
                finished: false,
                ..
            }
        )
    });
    // Their song goes on when we let go.
    remote.release();
    until(&cider, |state| state["autoplay"] == true);
    assert_eq!(cider.state()["playing"], true);
}

#[test]
fn a_cider_that_is_closed_ends_the_song() {
    let mut cider = Cider::start();
    let (remote, inbox) = remote(&cider);
    remote.load(song(1, "nothing", Duration::ZERO));
    remote.play();
    let event = next(&inbox, |event| matches!(event, Event::Broken { .. }));
    assert!(matches!(
        event,
        Event::Broken {
            trouble: Trouble::Gone,
            ..
        }
    ));
    remote.load(song(2, "176", Duration::ZERO));
    next(&inbox, |event| {
        matches!(event, Event::Sounding { key: 2, .. })
    });
    cider.close();
    let event = next(&inbox, |event| matches!(event, Event::Broken { .. }));
    assert!(matches!(
        event,
        Event::Broken {
            key: 2,
            trouble: Trouble::Absent,
            ..
        }
    ));
    next(&inbox, |event| matches!(event, Event::Over { key: 2, .. }));
}

#[test]
fn the_end_pauses_it_and_gives_it_back() {
    let cider = Cider::start();
    let (remote, inbox) = remote(&cider);
    remote.load(song(1, "176", Duration::ZERO));
    remote.play();
    next(&inbox, |event| matches!(event, Event::Sounding { .. }));
    let begin = Instant::now();
    drop(remote);
    assert!(begin.elapsed() < SECOND / 2);
    let state = cider.state();
    assert_eq!(
        (&state["playing"], &state["autoplay"]),
        (&json!(false), &json!(true))
    );
    let told: Vec<Event> = inbox.try_iter().collect();
    assert!(told.contains(&Event::Restore(false)));
    assert!(
        told.iter()
            .any(|event| matches!(event, Event::Over { key: 1, .. }))
    );
}

#[test]
fn autoplay_comes_back_after_a_crash() {
    let cider = Cider::start();
    // As the last run left it.
    cider.set(&json!({"autoplay": false}));
    let (remote, inbox) = remote(&cider);
    remote.restore();
    next(&inbox, |event| *event == Event::Restore(false));
    assert_eq!(cider.state()["autoplay"], true);
}

/// Connecting, playing, pausing and leaving, over and over.
#[test]
fn soak_playing() {
    let cider = Cider::start();
    let (remote, inbox) = remote(&cider);
    assert_no_leak(12, 1024, |round| {
        let key = round as u64;
        remote.load(song(key, "176", Duration::ZERO));
        remote.play();
        next(&inbox, |event| matches!(event, Event::Sounding { .. }));
        remote.seek(20 * SECOND);
        remote.pause();
        remote.release();
        next(&inbox, |event| matches!(event, Event::Over { .. }));
    });
}
