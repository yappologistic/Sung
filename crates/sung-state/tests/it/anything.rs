//! Whatever is pressed, in any order and at any time: what the interface is told stays true, and
//! the player still plays afterwards.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sung_model::{
    CollectionId, Command, Edit, Loadable, Origin, PageBody, PageRequest, Question, Repeat,
    SearchFilter, Setting, SleepAfter, Snapshot, Span, Status, Track,
};

use crate::rig::{Rig, album, current, position, track};
use crate::soak::{alone, resident, settled};

/// Songs that play, long ones, some that cannot be had, and one whose address runs out.
const NAMES: [&str; 10] = [
    "tone-1",
    "tone-2",
    "tone-3",
    "tone-4",
    "long-1",
    "long-2",
    "gone-1",
    "never-1",
    "expires-1",
    "said-9",
];

/// Random numbers with a fixed start, so that a failure can be repeated.
struct Dice(u64);

impl Dice {
    fn below(&mut self, most: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mixed = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        usize::try_from(mixed >> 33).unwrap() % most
    }

    fn coin(&mut self) -> bool {
        self.below(2) == 0
    }

    fn songs(&mut self, most: usize) -> Vec<Arc<Track>> {
        let many = self.below(most + 1);
        (0..many).map(|_| self.song()).collect()
    }

    fn song(&mut self) -> Arc<Track> {
        // The last one waits for something no test does here.
        track(NAMES[self.below(NAMES.len() - 1)])
    }

    /// A row of the queue, or one that is not there.
    fn key(&mut self, now: &Snapshot) -> u64 {
        let items = &now.queue.items;
        let at = self.below(items.len() + 1);
        items.get(at).map_or(u64::MAX, |item| item.key)
    }

    fn page(&mut self) -> PageRequest {
        let query = format!("tone-{}", self.below(4)).into();
        match self.below(5) {
            0 => PageRequest::Home,
            1 => PageRequest::Search {
                query,
                filter: SearchFilter::Songs,
            },
            2 => PageRequest::Own { query },
            3 => PageRequest::Collection(album("MPREb-1")),
            _ => PageRequest::Search {
                query,
                filter: SearchFilter::All,
            },
        }
    }

    /// The rows a person may have picked, as they are now or were a moment ago.
    fn rows(&mut self, now: &Snapshot, id: &CollectionId) -> Vec<(usize, sung_model::TrackId)> {
        let Some(Loadable::Ready(PageBody::Playlist(list))) = now.collection(id) else {
            return Vec::new();
        };
        let rows = list.tracks.iter().enumerate();
        let mut rows: Vec<_> = rows.map(|(at, song)| (at, song.id.clone())).collect();
        rows.retain(|_| self.coin());
        rows
    }

    fn command(&mut self, now: &Snapshot) -> Command {
        match self.below(41) {
            0..=2 => Command::Play {
                tracks: self.songs(8),
                start: self.below(9),
                origin: Origin::Manual,
            },
            3 => Command::PlayCollection {
                id: album("MPREb-1"),
                shuffle: self.coin(),
            },
            4 => Command::PlayRadio(self.song()),
            5 => Command::PlayNext(self.songs(3)),
            6 => Command::Enqueue(self.songs(3)),
            7 => Command::PlayItem(self.key(now)),
            8 => Command::PlayNow(self.song()),
            9 => Command::RemoveItem(self.key(now)),
            10 => Command::RemoveItems((0..3).map(|_| self.key(now)).collect()),
            11 => Command::MoveItem {
                key: self.key(now),
                to: self.below(12),
            },
            12 => Command::MoveItems {
                keys: (0..3).map(|_| self.key(now)).collect(),
                to: self.below(12),
            },
            13 => Command::Spread,
            14 => Command::ClearUpcoming,
            15 => Command::Toggle,
            16 => Command::Resume,
            17 => Command::Pause,
            18 | 19 => Command::Next,
            20 => Command::Previous,
            21 | 22 => Command::Seek(Duration::from_millis(self.below(32_000) as u64)),
            23 => Command::Volume([-1.0, 0.0, 0.3, 1.0, 7.0, f32::NAN][self.below(6)]),
            24 => Command::Mute(self.coin()),
            25 => Command::Shuffle(self.coin()),
            26 => Command::Repeat([Repeat::Off, Repeat::All, Repeat::One][self.below(3)]),
            27 => Command::Sleep(
                [SleepAfter::Off, SleepAfter::Song, SleepAfter::Queue][self.below(3)],
            ),
            28 => Command::Trim(
                self.song().id.clone(),
                f32::from(u8::try_from(self.below(30)).unwrap()) - 15.0,
            ),
            29 => Command::Private(self.coin()),
            30 | 31 => Command::Open(self.page()),
            32 => Command::Close(self.page()),
            33 => Command::More(self.page()),
            34 | 35 => Command::Undo,
            36 => match self.below(5) {
                0 => Command::Ask(Question::Statistics(Span::Year)),
                1 => Command::Unask(Question::Statistics(Span::Year)),
                2 => Command::SaveSession("Then".into()),
                3 => Command::RetryLyrics,
                _ => Command::Dismiss(now.notices.first().map_or(0, |notice| notice.id)),
            },
            37 => Command::Edit(self.edit(now)),
            38 => Command::PutAfter {
                row: self.key(now),
                tracks: self.songs(3),
            },
            _ => Command::Set(match self.below(8) {
                0 => Setting::Speed([25, 100, 100, 150, 200, 900][self.below(6)]),
                1 => Setting::KeepPitch(self.coin()),
                2 => Setting::Crossfade([0, 0, 1, 12, 200][self.below(5)]),
                3 => Setting::EvenLoudness(self.coin()),
                4 => Setting::Autoplay(self.coin()),
                5 => Setting::ResumeLong(self.coin()),
                6 => Setting::OnlineLyrics(self.coin()),
                _ => Setting::SleepFade(self.coin()),
            }),
        }
    }

    fn edit(&mut self, now: &Snapshot) -> Edit {
        let lists = &now.library.playlists;
        let at = self.below(lists.len() + 1);
        let Some(id) = lists.get(at).map(|list| list.id.clone()) else {
            return Edit::CreatePlaylist {
                title: "Mine".into(),
                tracks: self.songs(5),
            };
        };
        match self.below(6) {
            0 => Edit::Like(self.song(), self.coin()),
            1 => Edit::AddToPlaylist {
                id,
                tracks: self.songs(5),
            },
            2 => Edit::RemoveRows {
                rows: self.rows(now, &id),
                id,
            },
            3 => Edit::MoveRows {
                rows: self.rows(now, &id),
                to: self.below(9),
                id,
            },
            4 => Edit::RenamePlaylist {
                id,
                title: "Ours".into(),
            },
            _ => Edit::DeletePlaylist(id),
        }
    }
}

/// What holds in every state there is.
fn check(now: &Snapshot) {
    let (player, queue) = (&now.player, &now.queue);
    let keys: HashSet<u64> = queue.items.iter().map(|item| item.key).collect();
    assert_eq!(keys.len(), queue.items.len(), "two rows are one");
    let row = queue.current.map(|at| &queue.items[at]);
    assert_eq!(
        row.map(|row| &row.track.id),
        player.track.as_ref().map(|track| &track.id),
        "the queue points at another song than the one that plays"
    );
    assert_eq!(
        player.track.is_none(),
        player.status == Status::Idle,
        "{:?}",
        player.status
    );
    assert!(
        player.clock.rate == 0.0 || player.status == Status::Playing,
        "the clock runs while it is {:?}",
        player.status
    );
    assert!((0.0..=1.0).contains(&player.volume), "{}", player.volume);
    assert!((0.5..=2.0).contains(&(f32::from(now.settings.speed) / 100.0)));
    assert!(player.trim.abs() <= 12.0);
    let length = player.track.as_ref().and_then(|track| track.duration);
    assert!(length.is_none_or(|length| position(now) <= length));
    assert!(now.notices.len() <= 4);
    // The kinds of pages and questions there are here.
    assert!(now.pages.len() <= 14 && now.facts.len() <= 1);
}

/// Presses whatever comes, checks what is shown after each press, and now and then that music can
/// still be had and that everything is there again after a restart.
fn press_anything(rig: &mut Rig, dice: &mut Dice, presses: usize) {
    for number in 0..presses {
        let now = rig.now();
        check(&now);
        let command = dice.command(&now);
        rig.send(command);
        if dice.below(4) == 0 {
            std::thread::sleep(Duration::from_millis(dice.below(60) as u64));
        }
        if number % 200 == 199 {
            for setting in [Setting::Speed(100), Setting::Crossfade(0)] {
                rig.send(Command::Set(setting));
            }
            rig.send(Command::Sleep(SleepAfter::Off));
            rig.send(Command::Repeat(Repeat::Off));
            rig.play(&["long-1", "tone-1"]);
            check(&rig.until_playing("long-1"));
            rig.send(Command::Pause);
            // Until this was answered, everything before it was as well.
            rig.until(|now| {
                now.player.status == Status::Paused && !matches!(now.player.clock.rate, 1.0..)
            });
        }
    }
}

#[test]
fn everything_shown_stays_true_and_the_player_plays_on() {
    for seed in 0..3 {
        println!("seed {seed}");
        let mut rig = Rig::new();
        rig.listener.set_speed(8);
        rig.listener.forget_everything();
        rig.listener.let_run();
        press_anything(&mut rig, &mut Dice(seed), 400);
        // Once this is there, everything before it was done.
        rig.send(Command::Edit(Edit::CreatePlaylist {
            title: "Last".into(),
            tracks: Vec::new(),
        }));
        let is_last = |now: &Snapshot| {
            let mut lists = now.library.playlists.iter();
            lists.any(|list| &*list.title == "Last")
        };
        rig.send(Command::Pause);
        let before = rig.until(|now| is_last(now) && now.player.clock.rate == 0.0);
        rig.close();
        rig.open();
        let after = rig.now();
        let songs = |now: &Snapshot| {
            let songs = now.queue.items.iter().map(|item| item.track.id.clone());
            songs.collect::<Vec<_>>()
        };
        assert_eq!(songs(&before), songs(&after));
        assert_eq!(before.queue.current, after.queue.current);
        assert_eq!(current(&before), current(&after));
        assert_eq!(before.settings, after.settings);
        assert_eq!(before.library.playlists, after.library.playlists);
        check(&after);
    }
}

/// An hour of it, for the night. What the process holds is looked at every minute.
#[test]
#[ignore = "takes an hour"]
fn soak_an_hour_of_anything() {
    if !alone("anything::soak_an_hour_of_anything") {
        return;
    }
    let mut rig = Rig::new();
    rig.listener.set_speed(8);
    rig.listener.forget_everything();
    rig.listener.let_run();
    let mut dice = Dice(4_711);
    let begin = Instant::now();
    let mut seen = Vec::new();
    while begin.elapsed() < Duration::from_hours(1) {
        let turn = Instant::now();
        while turn.elapsed() < Duration::from_mins(1) {
            press_anything(&mut rig, &mut dice, 200);
            // What the rig notes for other tests would grow by some megabytes in an hour.
            rig.forget_everything();
        }
        seen.push((resident(), settled()));
        println!("{:?} {:?}", begin.elapsed(), seen.last().unwrap());
    }
    // The first ten minutes fill what has a bound.
    let most = |part: &[(usize, _)]| part.iter().map(|(memory, _)| *memory).max().unwrap();
    let (early, late) = (&seen[5..15], &seen[seen.len() - 10..]);
    assert!(most(late) <= most(early) + 8 * 1024, "{seen:?}");
}
