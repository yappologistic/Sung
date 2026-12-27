//! The video of the song in place of its cover.

use std::sync::Arc;
use std::time::Duration;

use rune::{Key, Mods};
use sung_model::{
    Backdrop, Command, Moving, Scene, Season, Setting, Settings, Showing, Staged, Status, Video,
};
use sung_testkit::{State, showing};

use crate::rig::{NARROW, Rig, Screen, WIDE};

const STAGE: &str = "stage Video";
const KEYS: Mods = Mods {
    ctrl: true,
    shift: true,
    ..Mods::NONE
};

/// The page of a song with a video, as whoever chose that has it.
fn page(screen: Screen) -> Rig {
    let mut rig = Rig::new(State::Video, screen);
    set(&rig, |now| now.stage.scene = Scene::Film);
    rig.key(Key::Function(11));
    rig.wait(1.0);
    rig
}

fn set(rig: &Rig, change: impl FnOnce(&mut Settings)) {
    rig.engine
        .change(|now| change(Arc::make_mut(&mut now.settings)));
}

fn player(rig: &Rig, change: impl FnOnce(&mut sung_model::Player)) {
    rig.engine
        .change(|now| change(Arc::make_mut(&mut now.player)));
}

/// The song goes on from here with the clock on the wall.
fn play(rig: &Rig, seconds: u64, rate: f32) {
    player(rig, |player| {
        player.clock.at = Duration::from_secs(seconds);
        player.clock.taken = std::time::Instant::now();
        player.clock.rate = rate;
    });
}

/// How often it is asked for in a second.
fn asked(rig: &mut Rig) -> usize {
    rig.engine.watched();
    rig.wait(1.0);
    rig.engine.watched().len()
}

fn area([_, _, wide, high]: [f32; 4]) -> f32 {
    wide * high
}

/// Until a picture is there the cover stands with its controls, and nobody is told anything.
#[test]
fn the_cover_stays_until_there_is_a_picture() {
    for screen in [WIDE, NARROW] {
        let mut rig = Rig::new(State::VideoLooking, screen);
        set(&rig, |now| now.stage.scene = Scene::Film);
        rig.key(Key::Function(11));
        rig.wait(1.0);
        let stands = |rig: &mut Rig| rig.has("page cover") && !rig.has("video") && !rig.has(STAGE);
        assert!(stands(&mut rig));
        assert!(asked(&mut rig) > 0, "it is looked for");
        // It is found, and its first picture is on its way.
        rig.engine.screens(None);
        player(&rig, |player| player.video = Video::There);
        rig.wait(1.0);
        assert!(stands(&mut rig));
        // What comes is still that of another moment.
        let wrong = Showing {
            is_right: false,
            ..showing(Duration::from_secs(3))
        };
        rig.engine.screens(Some(wrong));
        rig.wait(1.0);
        assert!(stands(&mut rig));
        rig.engine.screens(Some(showing(Duration::from_secs(85))));
        rig.wait(1.0);
        assert!(rig.has("video") && rig.has(STAGE) && !rig.has("page cover"));
        assert!(rig.has("bar cover") && rig.has("bar play"));
        // It turns out that it cannot be fetched.
        player(&rig, |player| player.video = Video::None);
        rig.wait(1.0);
        assert!(stands(&mut rig));
        assert_eq!(asked(&mut rig), 0);
        assert!(rig.engine.now().notices.is_empty());
    }
}

/// The picture is asked for with the moment the song is at and how fast it goes, when it changes and
/// not with every one of the screen.
#[test]
fn it_goes_with_the_song() {
    let mut rig = page(WIDE);
    let near = |(at, rate): &(Duration, f32)| {
        (39.9..80.0).contains(&at.as_secs_f32()) && (rate - 1.5).abs() < 0.01
    };
    // Until the next one is there, one looks whether it has come. It may be a while until that.
    for (next, often) in [(None, true), (Some(Duration::from_secs(200)), false)] {
        play(&rig, 40, 1.5);
        let on = showing(Duration::from_secs(40));
        rig.engine.screens(Some(Showing { next, ..on }));
        rig.wait(0.5);
        // The seek bar goes on in steps by the clock on the wall. From here the next is far off.
        play(&rig, 40, 1.5);
        rig.engine.watched();
        let wakes = (0..20).map(|_| {
            rig.wait(1.0 / 60.0);
            rig.runtime().next_wake().unwrap()
        });
        let longest = wakes.max().unwrap();
        let soon = longest <= Duration::from_millis(51);
        assert_eq!(soon, often, "{next:?}: {longest:?}");
        let watched = rig.engine.watched();
        assert!(watched.iter().all(near), "{watched:?}");
    }
    // Paused it has the picture of where the song is, and of where it is put, and no more.
    player(&rig, |player| player.status = Status::Paused);
    play(&rig, 41, 0.0);
    rig.wait(0.2);
    let watched = rig.engine.watched();
    assert_eq!(watched.last(), Some(&(Duration::from_secs(41), 0.0)));
    assert_eq!(asked(&mut rig), 0);
    play(&rig, 90, 0.0);
    assert_eq!(asked(&mut rig), 1);
    assert!(rig.has("video"), "it stands where it is");
    rig.wait(6.0);
    assert!(rig.runtime().next_wake().is_none());
}

/// Fetching and reading it costs something, so it is asked for only where it is seen.
#[test]
fn it_is_read_only_while_it_is_seen() {
    let mut rig = page(NARROW);
    play(&rig, 40, 1.0);
    assert!(asked(&mut rig) > 20);
    rig.click("faces/1");
    rig.wait(1.0);
    assert_eq!(asked(&mut rig), 0, "the words are over it");
    rig.click("faces/0");
    rig.wait(1.0);
    assert!(asked(&mut rig) > 20);
    rig.runtime().set_live_visible(false);
    rig.wait(0.2);
    assert_eq!(asked(&mut rig), 0, "nobody sees the window");
    rig.runtime().set_live_visible(true);
    rig.wait(0.2);
    assert!(asked(&mut rig) > 20);
    // The hand drags the song along.
    let mut rig = page(WIDE);
    play(&rig, 40, 1.0);
    rig.wait(0.2);
    let (x, y) = rig.place("bar seek");
    rig.runtime().pointer_down(x, y);
    rig.runtime().pointer_move(x + 9.0, y);
    rig.wait(0.1);
    assert_eq!(asked(&mut rig), 0, "the place is not chosen yet");
    assert!(rig.has("video"));
    rig.runtime().pointer_up(x + 9.0, y);
    rig.wait(0.1);
    assert!(asked(&mut rig) > 0);
    rig.key(Key::Escape);
    rig.wait(1.0);
    assert_eq!(asked(&mut rig), 0, "the page is closed");
    for scene in Scene::ALL.iter().filter(|scene| **scene != Scene::Film) {
        let mut rig = page(WIDE);
        play(&rig, 40, 1.0);
        set(&rig, |now| now.stage.scene = *scene);
        rig.wait(0.5);
        assert_eq!(asked(&mut rig), 0, "{scene:?}");
    }
}

/// On a battery that is to be spared the cover stands there. Whoever wants less movement chose this
/// one all the same.
#[test]
fn a_battery_is_spared() {
    let mut rig = page(WIDE);
    play(&rig, 40, 1.0);
    rig.engine.unplug(true);
    set(&rig, |now| now.desk.save_power = false);
    rig.wait(0.5);
    assert!(rig.has("video"));
    set(&rig, |now| now.desk.save_power = true);
    rig.wait(0.5);
    assert!(!rig.has("video") && rig.has("page cover"));
    assert_eq!(asked(&mut rig), 0);
    rig.engine.unplug(false);
    set(&rig, |now| now.reduce_motion = true);
    rig.wait(0.5);
    assert!(rig.has("video") && asked(&mut rig) > 20);
}

/// The next song begins with its cover and not with the last picture of this one, and its video
/// comes without anybody asking for it again.
#[test]
fn another_song_has_another_video() {
    let mut rig = page(WIDE);
    let next = rig.engine.now().queue.items[3].track.clone();
    player(&rig, |player| {
        player.track = Some(next);
        player.video = Video::Maybe;
    });
    rig.wait(0.1);
    assert!(!rig.has("video") && rig.has("page cover"));
    player(&rig, |player| player.video = Video::There);
    rig.wait(0.5);
    assert!(rig.has("video"));
}

/// Little of it is cut off where it fills the page, and nothing where that would take much. Beside
/// words, and between the controls of a high window, it stands in its own shape.
#[test]
fn it_is_shown_as_large_as_it_can_be() {
    let shape = |[_, _, wide, high]: [f32; 4]| wide / high;
    let mut rig = page(WIDE);
    let whole = rig.find("now playing").rect;
    assert_eq!(rig.find("video").rect, whole);
    rig.click("faces/1");
    rig.wait(1.5);
    let beside = rig.find("video").rect;
    let words = rig.find("beside stage").rect;
    assert!((shape(beside) - 16.0 / 9.0).abs() < 0.02, "{beside:?}");
    assert!(beside[0] + beside[2] < words[0]);
    assert!(area(beside) > area(whole) * 0.15);
    let mut rig = page(NARROW);
    let (video, whole) = (rig.find("video").rect, rig.find("now playing").rect);
    assert!((shape(video) - 16.0 / 9.0).abs() < 0.02, "{video:?}");
    assert!(video[0] >= 0.0 && video[2] > whole[2] * 0.85);
    let (top, bar) = (rig.find("close page").rect, rig.find("bar play").rect);
    assert!(video[1] > top[1] + top[3] && video[1] + video[3] < bar[1]);
    // One that is higher than wide stands in the middle of a wide window.
    let mut rig = page(WIDE);
    let mut tall = showing(Duration::from_secs(85));
    (tall.frame.width, tall.frame.height) = (tall.frame.height, tall.frame.width);
    tall.frame.number += 1;
    rig.engine.screens(Some(tall));
    play(&rig, 86, 0.0);
    rig.wait(1.0);
    assert!((shape(rig.find("video").rect) - 9.0 / 16.0).abs() < 0.02);
}

/// A picture whose size is a lie is not shown.
#[test]
fn a_broken_picture_is_left_out() {
    for (width, height, bytes) in [(0, 0, 0), (100, 100, 7), (u32::MAX, u32::MAX, 16)] {
        let mut broken = showing(Duration::from_secs(85));
        (broken.frame.width, broken.frame.height) = (width, height);
        broken.frame.pixels = vec![0; bytes].into();
        let mut rig = Rig::new(State::Video, WIDE);
        rig.engine.screens(Some(broken));
        set(&rig, |now| now.stage.scene = Scene::Film);
        rig.key(Key::Function(11));
        rig.wait(1.0);
        assert!(!rig.has("video") && rig.has("page cover"));
    }
}

/// Quick actions offer it for a song that may have one, and nowhere else.
#[test]
fn it_is_asked_for_in_quick_actions() {
    const LINE: &str = "act Watch the video";
    for (video, offered) in [
        (Video::None, false),
        (Video::Maybe, true),
        (Video::There, true),
    ] {
        let mut rig = Rig::new(State::Video, WIDE);
        player(&rig, |player| player.video = video);
        rig.chord(Key::Command('p'), KEYS);
        rig.typed("watch");
        rig.wait(0.5);
        assert_eq!(rig.has(LINE), offered, "{video:?}");
        if offered {
            rig.click(LINE);
            rig.wait(1.0);
            let film = Command::Set(Setting::Stage(Staged::Scene(Scene::Film)));
            assert!(rig.asked().contains(&film));
            assert!(rig.has("now playing"));
        }
    }
}

/// The key for the stages goes to it and on from it, and never does nothing.
#[test]
fn the_key_for_the_stages_comes_by() {
    let next = |chosen: Scene, state: State| {
        let mut rig = Rig::new(state, WIDE);
        set(&rig, |now| now.stage.scene = chosen);
        rig.key(Key::Function(11));
        rig.wait(1.0);
        rig.asked();
        rig.typed("s");
        rig.asked()
    };
    let to = |scene| vec![Command::Set(Setting::Stage(Staged::Scene(scene)))];
    assert_eq!(next(Scene::Wide, State::Video), to(Scene::Film));
    assert_eq!(next(Scene::Film, State::Video), to(Scene::Cover));
    assert_eq!(next(Scene::Wide, State::Playing), to(Scene::Cover));
    // Without a video the cover stands there already.
    assert_eq!(next(Scene::Film, State::Playing), to(Scene::Records));
}

/// What is hidden behind it does not move, and a cover that moves is not read for nothing.
#[test]
fn nothing_goes_on_behind_it() {
    let mut rig = page(WIDE);
    rig.runtime().window_focus(true);
    set(&rig, |now| {
        now.stage.backdrop = Backdrop::Drift;
        now.stage.season = Season::Snow;
    });
    player(&rig, |player| player.moving = Moving::Online);
    rig.wait(1.0);
    let (heard, filmed) = (rig.engine.heard(), rig.engine.filmed());
    rig.wait(6.0);
    assert_eq!((rig.engine.heard(), rig.engine.filmed()), (heard, filmed));
    assert!(rig.runtime().next_wake().is_none());
    // Beside the words the backdrop is to be seen again.
    rig.click("faces/1");
    rig.wait(1.0);
    assert!(rig.engine.heard() > heard);
}
