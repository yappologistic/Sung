//! What is told to others about the song that plays: that it began, where it is, and whether
//! enough of it was heard to count.
//!
//! This only looks when the engine wakes anyway, which it does every few seconds while a song
//! plays. A listen is told that much late at most.

use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use sung_model::{Clock, Track};
use sung_server::Report;

/// How often a server is told where a song is. It takes a player for gone after half a minute.
const EVERY: Duration = Duration::from_secs(10);
/// A place that is so far from where the song would have got to by itself was gone to.
const JUMP: Duration = Duration::from_secs(2);
/// After half of a song, or this much of it, it was listened to. The rule is that of Last.fm, and
/// everybody has it from there.
const ENOUGH: Duration = Duration::from_mins(4);

/// The song that plays, as far as others are told.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Telling<'a> {
    /// Names this playing of it.
    pub(crate) key: u64,
    pub(crate) track: &'a Arc<Track>,
    pub(crate) clock: Clock,
}

#[derive(Debug)]
struct Now {
    key: u64,
    track: Arc<Track>,
    /// When it was first heard.
    began: SystemTime,
    /// How much was heard, in the time of the song.
    listened: Duration,
    /// It was told that this is enough.
    is_heard: bool,
    /// Where it was the last time somebody looked, and when that was.
    clock: Clock,
    looked: Instant,
    /// When its place was told last.
    told: Instant,
}

/// Follows the song that plays.
#[derive(Debug, Default)]
pub(crate) struct Progress(Option<Now>);

impl Progress {
    /// Takes what plays now, or `None`, and returns what there is to tell.
    pub(crate) fn look(
        &mut self,
        playing: Option<Telling<'_>>,
        time: Instant,
        clock: SystemTime,
    ) -> Vec<Report> {
        let mut reports = Vec::new();
        if let Some(now) = &mut self.0 {
            now.listen(time, &mut reports);
            let same = playing.filter(|playing| playing.key == now.key);
            if let Some(playing) = same {
                now.follow(playing, time, &mut reports);
                return reports;
            }
            reports.push(Report::Stopped {
                track: Arc::clone(&now.track),
                at: now.at(time),
            });
        }
        self.0 = playing.map(|playing| {
            reports.push(Report::Started(Arc::clone(playing.track)));
            Now {
                key: playing.key,
                track: Arc::clone(playing.track),
                began: clock,
                listened: Duration::ZERO,
                is_heard: false,
                clock: playing.clock,
                looked: time,
                told: time,
            }
        });
        reports
    }
}

impl Now {
    fn at(&self, time: Instant) -> Duration {
        self.clock.position(time, self.track.duration)
    }

    /// Counts what was heard since the last time.
    fn listen(&mut self, time: Instant, reports: &mut Vec<Report>) {
        // Up to the end of the song, wherever the engine was held up.
        self.listened += self.at(time).saturating_sub(self.at(self.looked));
        self.looked = time;
        if !self.is_heard && self.listened >= enough(&self.track) {
            self.is_heard = true;
            reports.push(Report::Heard(Arc::clone(&self.track), self.began));
        }
    }

    /// Goes on with the same playing.
    fn follow(&mut self, playing: Telling<'_>, time: Instant, reports: &mut Vec<Report>) {
        let before = self.at(time);
        let was_paused = is_paused(&self.clock);
        self.track = Arc::clone(playing.track);
        self.clock = playing.clock;
        let (at, paused) = (self.at(time), is_paused(&self.clock));
        let is_due = !paused && time.saturating_duration_since(self.told) >= EVERY;
        if is_due || paused != was_paused || at.abs_diff(before) > JUMP {
            self.told = time;
            reports.push(Report::At {
                track: Arc::clone(&self.track),
                at,
                paused,
            });
        }
    }
}

fn is_paused(clock: &Clock) -> bool {
    clock.rate <= 0.0
}

/// How much of a song has to be heard so that it counts.
pub(crate) fn enough(track: &Track) -> Duration {
    let half = track.duration.map_or(ENOUGH, |length| length / 2);
    half.clamp(Duration::from_secs(1), ENOUGH)
}

#[cfg(test)]
mod tests {
    use sung_model::{Source, TrackId};

    use super::*;

    const SECOND: Duration = Duration::from_secs(1);
    const NOTHING: [&str; 0] = [];

    fn song(seconds: u32) -> Arc<Track> {
        Arc::new(Track {
            id: TrackId("sub_1".into()),
            source: Source::Subsonic,
            remote: "1".into(),
            title: "One".into(),
            artists: Vec::new(),
            album: None,
            duration: Some(seconds * SECOND),
            art: None,
            explicit: false,
        })
    }

    /// Somebody who looks, with a clock that is set by hand.
    struct Watch {
        progress: Progress,
        begin: Instant,
        track: Arc<Track>,
    }

    impl Watch {
        fn new(seconds: u32) -> Self {
            Self {
                progress: Progress::default(),
                begin: Instant::now(),
                track: song(seconds),
            }
        }

        /// The song is at `at` after `after` seconds.
        fn look(&mut self, key: u64, after: u32, at: u32, rate: f32) -> Vec<String> {
            let time = self.begin + after * SECOND;
            let clock = Clock {
                at: at * SECOND,
                taken: time,
                rate,
            };
            let track = &self.track;
            let telling = Telling { key, track, clock };
            let reports =
                self.progress
                    .look(Some(telling), time, SystemTime::UNIX_EPOCH + after * SECOND);
            reports.iter().map(said).collect()
        }

        fn end(&mut self, after: u32) -> Vec<String> {
            let time = self.begin + after * SECOND;
            let reports = self.progress.look(None, time, SystemTime::UNIX_EPOCH);
            reports.iter().map(said).collect()
        }
    }

    fn said(report: &Report) -> String {
        match report {
            Report::Started(_) => "started".to_owned(),
            Report::Heard(_, when) => {
                let when = when.duration_since(SystemTime::UNIX_EPOCH).unwrap();
                format!("heard from {}", when.as_secs())
            }
            Report::At { at, paused, .. } => {
                format!("{} {}", if *paused { "paused" } else { "at" }, at.as_secs())
            }
            Report::Stopped { at, .. } => format!("stopped {}", at.as_secs()),
        }
    }

    #[test]
    fn half_of_a_song_is_enough_and_is_told_once() {
        let mut watch = Watch::new(100);
        assert_eq!(watch.look(1, 5, 0, 1.0), ["started"]);
        assert_eq!(watch.look(1, 10, 5, 1.0), NOTHING);
        assert_eq!(watch.look(1, 54, 49, 1.0), ["at 49"]);
        assert_eq!(watch.look(1, 55, 50, 1.0), ["heard from 5"]);
        assert_eq!(watch.look(1, 90, 85, 1.0), ["at 85"]);
        assert_eq!(watch.end(105), ["stopped 100"]);
        assert_eq!(watch.end(106), NOTHING);
    }

    #[test]
    fn going_forward_and_standing_still_are_not_listening() {
        let mut watch = Watch::new(100);
        watch.look(1, 0, 0, 1.0);
        assert_eq!(watch.look(1, 1, 90, 1.0), ["at 90"]);
        assert_eq!(watch.look(1, 5, 94, 0.0), ["paused 94"]);
        assert_eq!(watch.look(1, 500, 94, 0.0), NOTHING);
        assert_eq!(watch.look(1, 501, 94, 1.0), ["at 94"]);
        assert_eq!(watch.end(507), ["stopped 100"]);
    }

    #[test]
    fn the_end_of_a_song_counts_when_nobody_looked_before_the_next() {
        let mut watch = Watch::new(10);
        watch.look(1, 0, 0, 1.0);
        let reports = watch.look(2, 10, 0, 1.0);
        assert_eq!(reports, ["heard from 0", "stopped 10", "started"]);
    }

    #[test]
    fn a_long_one_counts_after_four_minutes_and_a_fast_one_sooner() {
        let mut watch = Watch::new(3_600);
        watch.look(1, 0, 0, 1.0);
        assert_eq!(watch.look(1, 239, 239, 1.0), ["at 239"]);
        assert_eq!(watch.look(1, 240, 240, 1.0), ["heard from 0"]);
        let mut watch = Watch::new(100);
        watch.look(1, 0, 0, 2.0);
        assert!(
            watch
                .look(1, 25, 50, 2.0)
                .contains(&"heard from 0".to_owned())
        );
    }
}
