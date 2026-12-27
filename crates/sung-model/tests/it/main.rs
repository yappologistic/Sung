//! Integration tests for `sung-model`.

#![expect(
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    reason = "helpers here are only called by tests, with small numbers"
)]

mod desk;
mod folders;
mod keys;
mod table;

use std::sync::Arc;
use std::time::{Duration, Instant};

use sung_model::{
    Clock, LyricLine, Lyrics, LyricsSource, Player, Queue, QueueItem, Secret, Setting, Settings,
    Snapshot, Source, Track, TrackId,
};

fn seconds(n: u64) -> Duration {
    Duration::from_secs(n)
}

#[test]
fn the_position_follows_the_clock_and_stops_at_the_end() {
    let taken = Instant::now();
    let playing = Clock {
        at: seconds(10),
        taken,
        rate: 1.0,
    };
    assert_eq!(playing.position(taken + seconds(5), None), seconds(15));
    assert_eq!(
        playing.position(taken + seconds(90), Some(seconds(60))),
        seconds(60)
    );
    let paused = Clock {
        rate: 0.0,
        ..playing
    };
    assert_eq!(paused.position(taken + seconds(5), None), seconds(10));
}

#[test]
fn the_line_being_sung_is_the_last_that_started() {
    let line = |start: Option<u64>| LyricLine {
        start: start.map(seconds),
        end: None,
        text: "la".into(),
        beats: Arc::default(),
        latin: None,
    };
    let lyrics = Lyrics {
        lines: Arc::new([line(Some(5)), line(Some(8)), line(Some(12))]),
        source: LyricsSource::Lrclib,
        shift: 0,
    };
    assert_eq!(lyrics.line_at(seconds(4)), None);
    assert_eq!(lyrics.line_at(seconds(8)), Some(1));
    assert_eq!(lyrics.line_at(seconds(99)), Some(2));
    let plain = Lyrics {
        lines: Arc::new([line(None)]),
        ..lyrics
    };
    assert!(!plain.timed());
    assert_eq!(plain.line_at(seconds(99)), None);
}

/// 0 is as wide as it is by itself, and stays 0.
#[test]
fn the_side_pane_has_a_width_within_its_limits() {
    let mut settings = Settings::default();
    assert_eq!(settings.side_width, 0);
    for (asked, kept) in [(500, 500), (1, 320), (9999, 640), (0, 0)] {
        settings.apply(Setting::SideWidth(asked));
        assert_eq!(settings.side_width, kept);
        let by_hand = Settings {
            side_width: asked,
            ..Settings::default()
        };
        assert_eq!(by_hand.bounded().side_width, kept);
    }
}

#[test]
fn every_choice_stays_within_its_limits() {
    let mut settings = Settings::default();
    let choices = [
        (
            Setting::Speed(0),
            Setting::Crossfade(200),
            Setting::VolumeStep(0),
        ),
        (
            Setting::Speed(65_535),
            Setting::Crossfade(12),
            Setting::VolumeStep(255),
        ),
        (
            Setting::Speed(123),
            Setting::Crossfade(0),
            Setting::VolumeStep(2),
        ),
    ];
    for ((speed, crossfade, step), wanted) in
        choices
            .into_iter()
            .zip([(50, 12, 1), (200, 12, 10), (125, 0, 2)])
    {
        settings.apply(speed);
        settings.apply(crossfade);
        settings.apply(step);
        let now = (settings.speed, settings.crossfade, settings.volume_step);
        assert_eq!(now, wanted);
        assert_eq!(
            settings.clone().bounded(),
            settings,
            "a choice is within bounds"
        );
    }
    let by_hand = Settings {
        speed: 9999,
        glass: 255,
        ..Settings::default()
    }
    .bounded();
    assert_eq!((by_hand.speed, by_hand.glass), (200, 100));
}

#[test]
fn the_time_left_counts_the_speed_and_what_was_heard() {
    let song = |name: &str, source, length: Option<u64>| {
        Arc::new(Track {
            id: TrackId(name.into()),
            source,
            remote: name.into(),
            title: name.into(),
            artists: Vec::new(),
            album: None,
            duration: length.map(seconds),
            art: None,
            explicit: false,
        })
    };
    let songs = [
        song("heard", Source::YouTube, Some(500)),
        song("now", Source::YouTube, Some(100)),
        song("next", Source::YouTube, Some(200)),
        song("elsewhere", Source::AppleMusic, Some(60)),
    ];
    let now = Instant::now();
    let mut snapshot = Snapshot {
        player: Arc::new(Player {
            track: Some(Arc::clone(&songs[1])),
            clock: Clock {
                at: seconds(20),
                taken: now,
                rate: 2.0,
            },
            ..Player::default()
        }),
        queue: Arc::new(Queue {
            items: (1..)
                .zip(&songs)
                .map(|(key, track)| QueueItem {
                    key,
                    track: Arc::clone(track),
                    origin: sung_model::Origin::Manual,
                })
                .collect(),
            current: Some(1),
        }),
        settings: Arc::new(Settings {
            speed: 200,
            autoplay: false,
            ..Settings::default()
        }),
        ..Snapshot::default()
    };
    // Ten seconds on, 40 of this song are over. Apple Music plays at its own speed.
    let later = now + seconds(10);
    assert_eq!(snapshot.time_left(later).time, seconds(30 + 100 + 60));
    assert_eq!(snapshot.ends_in(later), Some(seconds(190)));
    let mut unknown = (*snapshot.queue).clone();
    unknown.items = unknown
        .items
        .iter()
        .cloned()
        .chain([QueueItem {
            key: 9,
            track: song("?", Source::YouTube, None),
            origin: sung_model::Origin::Manual,
        }])
        .collect();
    snapshot.queue = Arc::new(unknown);
    assert_eq!(snapshot.time_left(later).unknown, 1);
    assert_eq!(snapshot.ends_in(later), None, "one length is not known");
    assert_eq!(Snapshot::default().ends_in(now), None, "nothing plays");
}

#[test]
fn a_secret_does_not_print() {
    let secret = Secret::new(" hunter2\n");
    assert_eq!(secret.reveal(), "hunter2");
    let command = sung_model::Command::ConnectCider {
        address: None,
        token: Some(secret),
    };
    assert!(!format!("{command:?}").contains("hunter2"));
}

#[test]
fn an_id_says_whose_it_is() {
    for (id, source) in [
        ("am_l.123", Source::AppleMusic),
        ("sub_9", Source::Subsonic),
        ("jf_9", Source::Jellyfin),
        ("local_ff", Source::Local),
        ("dQw4w9WgXcQ", Source::YouTube),
        ("MPREb_abc", Source::YouTube),
        ("amigo_x", Source::YouTube),
        // Any eleven letters are the id of a video, also these.
        ("am_4w9WgXcQ", Source::YouTube),
        ("jf_4w9-gX_Q", Source::YouTube),
        ("am_17451234", Source::AppleMusic),
        ("am_i.aZ09bC", Source::AppleMusic),
        ("jf_0123456789abcdef0123456789abcdef", Source::Jellyfin),
        ("", Source::YouTube),
    ] {
        assert_eq!(Source::of(id), source, "{id}");
    }
}

#[test]
fn a_snapshot_crosses_threads() {
    fn sendable<T: Send + Sync + 'static>(_: &T) {}
    sendable(&Snapshot::default());
}

/// Whatever a server claims, what comes of it can be calculated with: added up over a long queue,
/// played at half the speed, and counted from now.
#[test]
fn a_length_that_makes_no_sense_is_none() {
    let claims = [0, 1, 1_000, 604_800_000, 604_800_001, 1 << 60, u64::MAX];
    let lengths = claims.map(|millis| Track::length(Duration::from_millis(millis)));
    let known = lengths.map(|length| length.is_some());
    assert_eq!(known, [false, true, true, true, false, false, false]);
    for length in lengths
        .into_iter()
        .flatten()
        .chain([Duration::MAX, Duration::ZERO])
    {
        let Some(length) = Track::length(length) else {
            continue;
        };
        let all = length.checked_mul(1_000_000).unwrap();
        assert!(Instant::now().checked_add(all.mul_f32(2.0)).is_some());
    }
}

/// A length also comes out of a library file from another computer, and out of a queue that was
/// saved before. It goes through the same check there.
#[test]
fn a_length_that_was_saved_is_checked_as_well() {
    let song = |duration: &str| {
        let text = format!(
            r#"{{"id":"a","source":"YouTube","remote":"a","title":"A","artists":[],"album":null,
                "art":null,"explicit":false{duration}}}"#
        );
        serde_json::from_str::<Track>(&text).unwrap().duration
    };
    let most = r#","duration":{"secs":18446744073709551615,"nanos":999999999}"#;
    assert_eq!(song(most), None);
    assert_eq!(song(r#","duration":{"secs":0,"nanos":0}"#), None);
    assert_eq!(song(r#","duration":null"#), None);
    assert_eq!(song(""), None);
    let usual = r#","duration":{"secs":200,"nanos":5}"#;
    assert_eq!(song(usual), Some(Duration::new(200, 5)));
}

/// Wherever a clock is said to be, asking for the place does not end the program.
#[test]
fn a_clock_at_the_end_of_time_can_be_asked() {
    let taken = Instant::now();
    let clock = Clock {
        at: Duration::MAX,
        taken,
        rate: 2.0,
    };
    let later = taken + Duration::from_secs(5);
    assert_eq!(clock.position(later, None), Duration::MAX);
    let length = Duration::from_secs(9);
    assert_eq!(clock.position(later, Some(length)), length);
}
