//! The sleep timer: when the music stops by itself, and how it gets quieter before that. Pure:
//! the time is an argument.

use std::time::{Duration, Instant, SystemTime};

use sung_model::{Sleep, SleepAfter};

/// The music gets quieter over this long before it stops.
const FADE: Duration = Duration::from_secs(30);
/// How long it takes to be as loud as before when it goes on after all.
const BACK: Duration = Duration::from_millis(300);
/// An end that moves by less than this is the same end. The clock is set anew now and then.
const SAME: Duration = Duration::from_millis(250);
/// How often the clock on the wall is looked at while music plays towards a time of day. The clock
/// that the program waits by stands still while the computer sleeps, so nothing else tells it that
/// the time has come meanwhile.
const LOOK: Duration = Duration::from_secs(2);
/// The longest a person can choose: a day.
const LONGEST: u16 = 24 * 60;

/// What the volume of the timer does, beside the one that the person sets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Dim {
    /// Nothing.
    #[default]
    None,
    /// It falls, and there is silence at this moment.
    Falling(Instant),
    /// It stays where it was when the music stopped.
    Held,
}

/// A move of the volume: to where, and how long that takes.
pub(crate) type Move = (f32, Duration);

/// What the player does at one moment.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Now {
    pub(crate) time: Instant,
    /// The same by the clock on the wall.
    pub(crate) wall: SystemTime,
    /// When the current song ends. `None` while no sound comes out.
    pub(crate) song_ends: Option<Instant>,
    /// Nothing follows the current song.
    pub(crate) is_last: bool,
    /// Sound is wanted, whether or not it can be heard yet.
    pub(crate) is_going: bool,
    /// The person wants it to fade.
    pub(crate) fades: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Timer {
    sleep: Sleep,
    /// When that is by the clock on the wall, if a time of day was chosen.
    wall: Option<SystemTime>,
    dim: Dim,
}

impl Timer {
    pub(crate) fn sleep(&self) -> Sleep {
        self.sleep
    }

    /// `until` says how long it is until the clock on the wall shows a time. Where nobody knows it
    /// stays as it was.
    pub(crate) fn set(
        &mut self,
        after: SleepAfter,
        now: Instant,
        wall: SystemTime,
        until: impl FnOnce(u16) -> Option<Duration>,
    ) {
        let mut by_the_wall = None;
        self.sleep = match after {
            SleepAfter::Off | SleepAfter::Minutes(0) => Sleep::Off,
            SleepAfter::Minutes(minutes) => {
                Sleep::At(now + Duration::from_mins(u64::from(minutes.min(LONGEST))))
            }
            SleepAfter::Clock(minute) => match until(minute) {
                Some(left) => {
                    by_the_wall = Some(wall + left);
                    Sleep::At(now + left)
                }
                None => return,
            },
            SleepAfter::Song => Sleep::Song,
            SleepAfter::Queue => Sleep::Queue,
        };
        self.wall = by_the_wall;
    }

    /// Brings the end to where the clock on the wall has it, which goes on while the computer
    /// sleeps and may be set. A number of minutes stays as long as it is.
    pub(crate) fn follow_the_wall(&mut self, now: Now) {
        if let (Sleep::At(at), Some(wall)) = (self.sleep, self.wall) {
            let end = now.time + wall.duration_since(now.wall).unwrap_or_default();
            if end.max(at).duration_since(end.min(at)) >= SAME {
                self.sleep = Sleep::At(end);
            }
        }
    }

    /// Turns it off.
    pub(crate) fn end(&mut self) {
        self.sleep = Sleep::Off;
    }

    /// Whether it is time to stop. The ends of songs are told by the player.
    pub(crate) fn is_due(&self, now: Instant) -> bool {
        matches!(self.sleep, Sleep::At(at) if at <= now)
    }

    /// When the music will stop, if that is known.
    fn ends(&self, now: Now) -> Option<Instant> {
        match self.sleep {
            Sleep::Off => None,
            Sleep::At(at) => Some(at),
            Sleep::Song => now.song_ends,
            Sleep::Queue => now.song_ends.filter(|_| now.is_last),
        }
    }

    /// When it falls silent, if it is to fall from now on.
    fn falls_to(&self, now: Now) -> Option<Instant> {
        self.ends(now)
            .filter(|end| now.fades && now.song_ends.is_some() && now.time + FADE >= *end)
    }

    /// What the volume has to do now that it does not do yet.
    pub(crate) fn tend(&mut self, now: Now) -> Option<Move> {
        match (self.falls_to(now), self.dim) {
            (Some(end), Dim::Falling(before))
                if end.max(before).duration_since(end.min(before)) < SAME =>
            {
                None
            }
            (Some(end), _) => {
                self.dim = Dim::Falling(end);
                Some((0.0, end.saturating_duration_since(now.time)))
            }
            (None, Dim::None) => None,
            // Raised now it would be heard in the last moment before a pause.
            (None, _) if !now.is_going => {
                self.dim = Dim::Held;
                None
            }
            (None, _) => {
                self.dim = Dim::None;
                Some((1.0, BACK))
            }
        }
    }

    /// When there is something to do again if nothing else happens.
    pub(crate) fn wake_at(&self, now: Now) -> Option<Instant> {
        let stop = match self.sleep {
            Sleep::At(at) => Some(at),
            _ => None,
        };
        let fall = self
            .ends(now)
            .filter(|_| now.fades && now.song_ends.is_some() && self.dim == Dim::None)
            .map(|end| end.checked_sub(FADE).unwrap_or(now.time).max(now.time));
        let look = self.wall.filter(|_| stop.is_some() && now.is_going);
        let look = look.map(|_| now.time + LOOK);
        stop.into_iter().chain(fall).chain(look).min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random::Random;

    const SECOND: Duration = Duration::from_secs(1);

    const WALL: SystemTime = SystemTime::UNIX_EPOCH;

    fn playing(time: Instant, song_ends: Instant) -> Now {
        Now {
            time,
            wall: WALL,
            song_ends: Some(song_ends),
            is_last: false,
            is_going: true,
            fades: true,
        }
    }

    #[test]
    fn it_falls_silent_just_as_it_stops() {
        let start = Instant::now();
        let mut timer = Timer::default();
        timer.set(SleepAfter::Minutes(15), start, WALL, |_| None);
        let begin = start + 870 * SECOND;
        let end = begin + FADE;
        let far = end + 999 * SECOND;
        assert_eq!(timer.sleep(), Sleep::At(end));
        assert_eq!(timer.tend(playing(start, far)), None);
        assert_eq!(timer.wake_at(playing(start, far)), Some(begin));
        assert_eq!(timer.tend(playing(begin, far)), Some((0.0, FADE)));
        assert_eq!(timer.tend(playing(begin + SECOND, far)), None);
        assert_eq!(timer.wake_at(playing(begin + SECOND, far)), Some(end));
        assert!(!timer.is_due(begin + 29 * SECOND) && timer.is_due(end));
        // It stopped. The volume stays down until the music goes on.
        timer.set(SleepAfter::Off, end, WALL, |_| None);
        let rests = Now {
            song_ends: None,
            is_going: false,
            ..playing(end, far)
        };
        assert_eq!(timer.tend(rests), None);
        assert_eq!(timer.tend(rests), None);
        let goes = Now {
            is_going: true,
            ..rests
        };
        assert_eq!(timer.tend(goes), Some((1.0, BACK)));
        assert_eq!(timer.tend(playing(end, far)), None);
    }

    #[test]
    fn a_time_of_day_is_as_far_away_as_the_clock_says() {
        let start = Instant::now();
        let mut timer = Timer::default();
        let clock = |minute| (minute == 90).then_some(7 * SECOND);
        timer.set(SleepAfter::Clock(90), start, WALL, clock);
        assert_eq!(timer.sleep(), Sleep::At(start + 7 * SECOND));
        // Where nobody knows the time of day, what was set before stays.
        timer.set(SleepAfter::Clock(91), start, WALL, clock);
        assert_eq!(timer.sleep(), Sleep::At(start + 7 * SECOND));
    }

    /// The computer sleeps, and only the clock on the wall goes on.
    #[test]
    fn a_time_of_day_comes_while_the_computer_sleeps() {
        let start = Instant::now();
        let far = start + 9999 * SECOND;
        let at = |time: u32, wall: u32| Now {
            wall: WALL + wall * SECOND,
            ..playing(start + time * SECOND, far)
        };
        let mut timer = Timer::default();
        timer.set(SleepAfter::Clock(90), start, WALL, |_| Some(600 * SECOND));
        timer.follow_the_wall(at(10, 10));
        assert_eq!(timer.sleep(), Sleep::At(start + 600 * SECOND));
        assert_eq!(timer.wake_at(at(10, 10)), Some(start + 12 * SECOND));
        // Five minutes of sleep bring it nearer.
        timer.follow_the_wall(at(12, 312));
        assert_eq!(timer.sleep(), Sleep::At(start + 300 * SECOND));
        assert!(!timer.is_due(start + 12 * SECOND));
        // While nothing plays nobody has to look.
        let rests = Now {
            is_going: false,
            song_ends: None,
            ..at(12, 312)
        };
        assert_eq!(timer.wake_at(rests), Some(start + 300 * SECOND));
        // A night of it, and the time is over.
        timer.follow_the_wall(at(14, 30_000));
        assert!(timer.is_due(start + 14 * SECOND));

        // So many minutes are minutes of being awake, also after a time of day was chosen.
        timer.set(SleepAfter::Minutes(10), start, WALL, |_| None);
        timer.follow_the_wall(at(14, 30_000));
        assert_eq!(timer.sleep(), Sleep::At(start + 600 * SECOND));
        assert_eq!(timer.wake_at(at(14, 30_000)), Some(start + 570 * SECOND));
    }

    #[test]
    fn a_day_is_the_longest_and_nothing_is_off() {
        let start = Instant::now();
        let mut timer = Timer::default();
        timer.set(SleepAfter::Minutes(u16::MAX), start, WALL, |_| None);
        assert_eq!(timer.sleep(), Sleep::At(start + 86_400 * SECOND));
        timer.set(SleepAfter::Minutes(0), start, WALL, |_| None);
        assert_eq!(timer.sleep(), Sleep::Off);
    }

    /// Anything may happen in any order: songs end elsewhere because somebody seeks, the music
    /// pauses, the timer is changed. While sound comes out, the volume is on its way down exactly
    /// when the end is near and wanted to fade, it gets there at the end and not before, and
    /// otherwise it is up or going up. And it never asks to be woken for nothing.
    #[test]
    fn the_volume_is_down_only_before_an_end() {
        for seed in 0..500 {
            let mut dice = Random::seeded(seed);
            let mut time = Instant::now();
            let mut timer = Timer::default();
            let mut ends = time + 200 * SECOND;
            // Where the volume goes, and when it is there.
            let mut volume = (1.0_f32, time);
            for _ in 0..80 {
                match dice.below(8) {
                    0 => timer.set(SleepAfter::Minutes(1), time, WALL, |_| None),
                    1 => timer.set(SleepAfter::Song, time, WALL, |_| None),
                    2 => timer.set(SleepAfter::Queue, time, WALL, |_| None),
                    3 => timer.set(SleepAfter::Off, time, WALL, |_| None),
                    4 => ends = time + u32::try_from(dice.below(200)).unwrap() * SECOND,
                    _ => {}
                }
                let sounds = dice.below(4) > 0;
                let now = Now {
                    time,
                    wall: WALL,
                    song_ends: sounds.then_some(ends),
                    is_last: dice.below(2) == 0,
                    is_going: sounds || dice.below(2) == 0,
                    fades: dice.below(5) > 0,
                };
                if let Some((to, over)) = timer.tend(now) {
                    volume = (to, time + over);
                }
                assert_eq!(timer.tend(now), None, "asked twice, it did two things");
                let stops = match timer.sleep() {
                    Sleep::Off => None,
                    Sleep::At(at) => Some(at),
                    Sleep::Song => Some(ends),
                    Sleep::Queue => now.is_last.then_some(ends),
                };
                let near = stops.filter(|stop| now.fades && *stop <= time + FADE);
                match near {
                    Some(stop) if sounds => {
                        assert!(volume.0 <= 0.0);
                        // An end in the past is now.
                        let off = volume.1.max(stop).duration_since(volume.1.min(stop));
                        assert!(off < SAME || stop < time, "silent {off:?} beside the end");
                    }
                    _ if sounds || now.is_going => assert!(volume.0 >= 1.0),
                    _ => {}
                }
                if let Some(at) = timer.wake_at(now)
                    && !timer.is_due(time)
                {
                    assert!(at > time, "it would never sleep");
                }
                time += u32::try_from(dice.below(40)).unwrap() * SECOND;
            }
        }
    }
}
