//! Where the song is, moving without the view being built again.

use std::time::{Duration, Instant};

use rune::{Live, LiveText};
use sung_model::{Player, Status};
use sung_theme::metrics;
use sung_ui::{Place, Wheel};

use crate::words;

/// After asking to seek, the engine's old clock is not believed for this long. It answers in a
/// few milliseconds; this is for one that does not answer.
const BELIEVE: Duration = Duration::from_secs(1);

/// The shortest time between two looks at the clock.
const SHORTEST: Duration = Duration::from_millis(50);

/// The most steps of the seek handle in a second.
const MOST_PARTS: f32 = 5.0;

/// The sliders and the time, as last drawn.
#[derive(Debug)]
pub(crate) struct Transport {
    /// The seek slider in the bar.
    pub bar: Place,
    /// The one on the now playing page, which has another width.
    pub page: Place,
    /// The volume in the bar's own control.
    pub volume: Place,
    /// The volume on the now playing page.
    pub page_volume: Place,
    /// The same in words.
    pub loudness: LiveText,
    /// The played share, for the line shown where there is no slider.
    pub share: Live<f32>,
    /// What the wheel has turned over the seek bar or the volume and not yet done.
    pub wheel: Wheel,
    /// The time gone.
    pub elapsed: LiveText,
    /// The place a pointer holds the seek handle at.
    held: Option<f32>,
    /// A place asked for and not confirmed: which, when, and the engine's clock at that time.
    asked: Option<(Duration, Instant, Instant)>,
    shown: Duration,
}

impl Default for Transport {
    fn default() -> Self {
        Self {
            bar: Place::default(),
            page: Place::default(),
            volume: Place::default(),
            page_volume: Place::default(),
            loudness: LiveText::new(crate::volume::words(0.0)),
            share: Live::new(0.0),
            wheel: Wheel::default(),
            elapsed: LiveText::new("0:00"),
            held: None,
            asked: None,
            shown: Duration::ZERO,
        }
    }
}

impl Transport {
    /// Moves both volume sliders and the number beside one.
    pub(crate) fn show_volume(&mut self, volume: f32) {
        self.volume.set(volume);
        self.page_volume.set(volume);
        self.loudness.set(crate::volume::words(volume));
    }

    /// The position to show at `now`.
    pub(crate) fn position(&self, player: &Player, now: Instant) -> Duration {
        let duration = player.track.as_ref().and_then(|track| track.duration);
        if let (Some(held), Some(duration)) = (self.held, duration) {
            return duration.mul_f32(held);
        }
        match self.asked {
            Some((to, when, clock)) if clock == player.clock.taken && now - when < BELIEVE => to,
            _ => player.clock.position(now, duration),
        }
    }

    /// Moves everything to where the song is at `now`.
    pub(crate) fn show(&mut self, player: &Player, now: Instant) -> Duration {
        let at = self.position(player, now);
        let duration = player.track.as_ref().and_then(|track| track.duration);
        // Something else on the page may ask for a picture many times in between, and each move of a
        // handle lays the window out again.
        let step = self.parts(player).map_or(at, |parts| step(at, parts));
        let share = duration.map_or(0.0, |duration| {
            (step.as_secs_f32() / duration.as_secs_f32().max(0.001)).clamp(0.0, 1.0)
        });
        if step != self.shown || share.to_bits() != self.bar.value().to_bits() {
            self.bar.set(share);
            self.page.set(share);
            self.share.set(share);
            if at.as_secs() != self.shown.as_secs() || self.shown.is_zero() {
                self.elapsed.set(words::time(at));
            }
            self.shown = step;
        }
        at
    }

    /// Holds the handle at a share of the song while a pointer drags it.
    pub(crate) fn hold(&mut self, share: f32) {
        self.held = Some(share);
    }

    /// Whether a pointer drags it.
    pub(crate) fn is_held(&self) -> bool {
        self.held.is_some()
    }

    /// Lets go of the handle without seeking.
    pub(crate) fn release(&mut self) {
        self.held = None;
    }

    /// Lets go of the handle and stays at `to` until the engine has caught up.
    pub(crate) fn ask(&mut self, to: Duration, player: &Player, now: Instant) {
        self.held = None;
        self.asked = Some((to, now, player.clock.taken));
    }

    /// How many steps the handle takes in a second. `None` while it does not go by itself.
    ///
    /// They are even parts of a second, so that the time changes in the same frame as one of them
    /// and not in one of its own. As many as bring a step closest to half a point, and at most five.
    fn parts(&self, player: &Player) -> Option<f32> {
        let moving = player.status == Status::Playing && player.clock.rate > 0.0;
        if !moving || self.held.is_some() {
            return None;
        }
        let whole = player
            .track
            .as_ref()?
            .duration
            .map_or(0.0, |all| all.as_secs_f32());
        Some(if whole > 0.0 {
            (2.0 * metrics::SEEK_MOST / whole)
                .round()
                .clamp(1.0, MOST_PARTS)
        } else {
            1.0
        })
    }

    /// How long nothing will change by itself. `None` while the song stands still. If the handle goes
    /// `along` with something else that moves, only the time asks.
    pub(crate) fn rest(&self, player: &Player, at: Duration, along: bool) -> Option<Duration> {
        let parts = self.parts(player)?;
        let parts = if along { 1.0 } else { parts };
        let gone = Duration::from_nanos(u64::from(at.subsec_nanos())).as_secs_f32() * parts;
        // That is time in the song, which may run faster than the clock on the wall.
        let next = (gone.floor() + 1.0 - gone) / parts / player.clock.rate;
        Some(Duration::try_from_secs_f32(next).map_or(SHORTEST, |next| next.max(SHORTEST)))
    }
}

/// Where the last of `parts` steps a second was, at `at`.
fn step(at: Duration, parts: f32) -> Duration {
    let gone = Duration::from_nanos(u64::from(at.subsec_nanos())).as_secs_f32();
    let whole = (gone * parts).floor() / parts;
    Duration::from_secs(at.as_secs()) + Duration::from_secs_f32(whole)
}

#[cfg(test)]
mod tests {
    use sung_model::{Clock, Track};
    use sung_testkit::{State, snapshot};

    use super::*;

    const LONG: Duration = Duration::from_secs(240);

    /// A song that plays at this speed, and was at its tenth second at `now`.
    fn player(rate: f32, now: Instant) -> Player {
        let mut player = Player::clone(&snapshot(State::Playing).player);
        player.track = player.track.map(|track| {
            let mut track = Track::clone(&track);
            track.duration = Some(LONG);
            track.into()
        });
        player.clock = Clock {
            at: Duration::from_secs(10),
            taken: now,
            rate,
        };
        player
    }

    #[test]
    fn it_looks_again_sooner_when_the_song_plays_faster() {
        let rest = |rate: f32| {
            let transport = Transport::default();
            let player = player(rate, Instant::now());
            let rest = transport.rest(&player, Duration::from_secs(10), false);
            rest.unwrap().as_secs_f32()
        };
        let [slow, usual, fast] = [0.5, 1.0, 2.0].map(rest);
        assert!((slow - 2.0 * usual).abs() < 1e-3, "{slow} {usual}");
        assert!((fast - 0.5 * usual).abs() < 1e-3, "{fast} {usual}");
    }

    /// Follows the clock through ten seconds of a song that is this long, and says how often it
    /// looked and at which of its looks the second had just changed.
    fn looks(seconds: u64, along: bool) -> (usize, Vec<u64>) {
        let transport = Transport::default();
        let mut player = player(1.0, Instant::now());
        player.track = player.track.map(|track| {
            let mut track = Track::clone(&track);
            track.duration = Some(Duration::from_secs(seconds));
            track.into()
        });
        let (mut at, mut looks, mut changed) = (Duration::from_secs(10), 0, Vec::new());
        while at < Duration::from_secs(20) {
            let next = at + transport.rest(&player, at, along).unwrap() + Duration::from_micros(20);
            looks += 1;
            if next.as_secs() != at.as_secs() {
                changed.push(u64::from(next.subsec_millis()));
            }
            at = next;
        }
        (looks, changed)
    }

    /// A second that changes between two steps of the handle costs a frame more, and one that
    /// changes late is a clock that stumbles.
    #[test]
    fn the_time_changes_with_a_step_of_the_handle() {
        for (seconds, steps) in [(100, 5), (210, 5), (240, 4), (330, 3), (480, 2), (4000, 1)] {
            let (looks, changed) = looks(seconds, false);
            assert_eq!(looks, steps * 10, "a song of {seconds} seconds");
            assert_eq!(changed, [0; 10], "a song of {seconds} seconds");
            // Something else has it move, and only the time is its own.
            assert_eq!(self::looks(seconds, true), (10, vec![0; 10]));
        }
    }

    /// A page that draws all the time asks where the song is with every picture. The handle moves no
    /// more often for that, and stops where the song is.
    #[test]
    fn the_handle_moves_in_its_steps_however_often_it_is_asked() {
        let now = Instant::now();
        let mut player = player(1.0, now);
        let mut transport = Transport::default();
        let mut places = Vec::new();
        for picture in 0..600_u32 {
            transport.show(&player, now + Duration::from_secs(1) * picture / 60);
            let place = transport.bar.value();
            if places.last() != Some(&place) {
                places.push(place);
            }
        }
        assert_eq!(places.len(), 40, "four steps a second for ten seconds");
        assert!((places[4] - 11.0 / 240.0).abs() < 1e-5, "a whole second");
        player.status = Status::Paused;
        player.clock.rate = 0.0;
        player.clock.at = Duration::from_millis(20_130);
        transport.show(&player, now);
        assert!((transport.bar.value() - 20.13 / 240.0).abs() < 1e-6);
    }

    /// Without an answer the song did not go there, and where it is counts again.
    #[test]
    fn a_place_that_nobody_confirms_is_given_up() {
        let now = Instant::now();
        let player = player(1.0, now);
        let mut transport = Transport::default();
        transport.ask(Duration::from_secs(100), &player, now);
        let at = |after: u64| {
            let after = Duration::from_millis(after);
            transport.position(&player, now + after).as_secs()
        };
        assert_eq!([at(0), at(900), at(1_100)], [100, 100, 11]);
    }
}
