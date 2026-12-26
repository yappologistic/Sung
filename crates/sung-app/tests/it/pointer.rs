//! What a pointer does.

use std::time::Duration;

use sung_model::{Command, Loadable, PageRequest, Setting, Status};
use sung_testkit::State;

use crate::density::compact;
use crate::rig::{FRAME, NARROW, Rig, Screen, WIDE};

#[test]
fn a_press_is_answered_in_the_same_frame() {
    let mut rig = Rig::new(State::Playing, WIDE);
    let (x, y) = rig.place("bar next");
    rig.runtime().pointer_move(x, y);
    rig.wait(0.5);
    let look = |rig: &mut Rig| -> Vec<_> {
        let all = rig.elements().into_iter();
        let mine = all.filter(|element| element.path.contains("bar next"));
        mine.map(|element| (element.fill, element.effective_fill, element.scale))
            .collect()
    };
    let before = look(&mut rig);
    rig.runtime().pointer_down(x, y);
    rig.wait(FRAME);
    assert_ne!(look(&mut rig), before, "it does not show the press");
    rig.runtime().pointer_up(x, y);
    rig.wait(FRAME);
    assert_eq!(rig.asked(), [Command::Next]);
}

#[test]
fn the_seek_bar_follows_the_hand_and_asks_once() {
    let mut rig = Rig::new(State::Playing, WIDE);
    let [x, y, w, h] = rig.find("bar seek").rect;
    let (from, middle) = (x + w * 0.4, y + h * 0.5);
    rig.runtime().pointer_move(from, middle);
    rig.runtime().pointer_down(from, middle);
    rig.wait(FRAME);
    for step in 1..=10_u8 {
        rig.runtime()
            .pointer_move(from + f32::from(step) * w * 0.01, middle);
        rig.wait(FRAME);
    }
    assert_eq!(rig.asked(), []);
    rig.runtime().pointer_up(x + w * 0.5, middle);
    rig.wait(FRAME);
    let asked = rig.asked();
    let [Command::Seek(to)] = asked[..] else {
        panic!("{asked:?}");
    };
    // Half of 228 seconds.
    assert!(
        to.abs_diff(Duration::from_secs(114)) < Duration::from_millis(500),
        "{to:?}"
    );
}

#[test]
fn a_song_of_unknown_length_cannot_be_sought() {
    let mut rig = Rig::new(State::UnknownLength, WIDE);
    rig.click("bar seek");
    assert_eq!(rig.asked(), []);
}

#[test]
fn a_row_of_the_queue_goes_where_it_is_dragged() {
    for close in [false, true] {
        let mut rig = Rig::named("queue", WIDE);
        compact(&mut rig, close);
        let [x, y, w, h] = rig.find("queue 3/grip").rect;
        let (x, y) = (x + w * 0.5, y + h * 0.5);
        rig.runtime().pointer_move(x, y);
        rig.runtime().pointer_down(x, y);
        rig.wait(FRAME);
        let row = rig.find("queue 3").rect[3];
        for step in 1..=20_u8 {
            rig.runtime()
                .pointer_move(x, y + row * 0.1 * f32::from(step));
            rig.wait(FRAME);
        }
        rig.wait(0.5);
        // The others have closed up and opened a place for it before it is let go.
        let order: Vec<_> = {
            let mut rows: Vec<_> = (2..=6)
                .map(|n| (n, rig.find(&format!("queue {n}")).rect[1]))
                .collect();
            rows.sort_by(|a, b| a.1.total_cmp(&b.1));
            rows.into_iter().map(|(n, _)| n).collect()
        };
        assert_eq!(order, [2, 4, 5, 3, 6]);
        assert_eq!(rig.asked(), []);
        rig.runtime().pointer_up(x, y + row * 2.0);
        rig.wait(FRAME);
        assert_eq!(rig.asked(), [Command::MoveItem { key: 3, to: 4 }]);
    }
}

#[test]
fn the_menu_of_a_song_does_what_it_says() {
    let mut rig = Rig::named("song-menu", WIDE);
    rig.click("menu queue");
    assert!(matches!(&rig.asked()[..], [Command::Enqueue(songs)] if songs.len() == 1));
    rig.wait(0.5);
    assert!(!rig.has("menu"), "the menu is still open");
}

#[test]
fn a_song_cover_opens_the_now_playing_page_and_its_close_button_leaves_it() {
    for screen in [NARROW, WIDE] {
        let mut rig = Rig::new(State::Playing, screen);
        rig.click("player song");
        rig.wait(0.6);
        assert!(rig.has("now playing"));
        rig.click("page play");
        assert_eq!(rig.asked(), [Command::Toggle]);
        rig.click("close page");
        rig.wait(0.6);
        assert!(!rig.has("now playing"));
    }
}

#[test]
fn the_buttons_beside_play_tuck_in_after_a_pause_and_come_back() {
    let mut rig = Rig::named("playing-paused", WIDE);
    let out = |rig: &mut Rig| {
        let [x, _, w, _] = rig.find("page previous").rect;
        let play = rig.find("page play").rect[0];
        x + w <= play + 1.0
    };
    rig.wait(1.5);
    assert!(out(&mut rig));
    rig.wait(3.0);
    assert!(
        !rig.find("page previous").focusable,
        "tucked, it cannot be used"
    );
    let (x, y) = rig.place("page play");
    rig.runtime().pointer_move(x, y);
    rig.wait(0.6);
    assert!(out(&mut rig) && rig.find("page previous").focusable);
}

#[test]
fn the_navigation_folds_on_the_way_down_and_unfolds_on_the_way_up() {
    let mut rig = Rig::named("folded", NARROW);
    assert!(rig.has("unfold") && !rig.has("nav"));
    let (x, y) = (210.0, 300.0);
    rig.runtime().wheel(x, y, 200.0);
    rig.wait(0.6);
    assert!(rig.has("nav") && !rig.has("unfold"));
}

#[test]
fn the_old_library_is_offered_once() {
    let mut rig = Rig::new(State::Empty, WIDE);
    assert!(rig.has("import"));
    rig.click("import");
    assert!(matches!(&rig.asked()[..], [Command::ImportOld(_)]));
    rig.click("import later");
    rig.wait(0.5);
    assert!(!rig.has("import offer"));
    rig.ctrl(rune::Key::Command(','));
    rig.wait(0.6);
    assert!(
        rig.keys().iter().any(|key| key.contains("import")),
        "Settings keeps it"
    );
}

#[test]
fn settings_are_sent_as_they_are_changed() {
    let mut rig = Rig::named("settings", WIDE);
    let switches: Vec<_> = rig
        .elements()
        .into_iter()
        .filter(|element| element.role == "switch")
        .filter_map(|element| element.key)
        .collect();
    assert!(switches.len() >= 3, "{switches:?}");
    for key in switches {
        // Each is brought to the middle first.
        let y = rig.find(&key).rect[1];
        let (x, middle) = rig.place("main");
        rig.runtime().wheel(x, middle, middle - y);
        rig.wait(0.6);
        rig.click(&key);
        let asked = rig.asked();
        assert!(
            matches!(asked[..], [Command::Set(_) | Command::Private(_)]),
            "{key}: {asked:?}"
        );
    }
    let (x, middle) = rig.place("main");
    rig.runtime().wheel(x, middle, 9000.0);
    rig.wait(0.6);
    rig.click("set Theme/2");
    assert_eq!(
        rig.asked(),
        [Command::Set(Setting::Appearance(
            sung_model::Appearance::Dark
        ))]
    );
}

#[test]
fn a_page_that_failed_can_be_tried_again() {
    let mut rig = Rig::new(State::Offline, WIDE);
    let retry = rig.keys().into_iter().find(|key| key.contains("again"));
    rig.click(&retry.unwrap());
    assert_eq!(rig.asked(), [Command::Retry(PageRequest::Home)]);
}

#[test]
fn songs_from_elsewhere_say_why_they_cannot_play() {
    let mut rig = Rig::named("songs-other", WIDE);
    let texts: Vec<String> = rig.elements().into_iter().filter_map(|e| e.text).collect();
    for reason in ["Apple Music", "Jellyfin"] {
        assert!(
            texts.iter().any(|text| text.contains(reason)),
            "{reason}: {texts:?}"
        );
    }
}

#[test]
fn the_window_follows_the_engine() {
    let mut rig = Rig::new(State::Playing, WIDE);
    assert_eq!(
        rig.find("bar play").accessible_name.as_deref(),
        Some("Pause")
    );
    rig.engine.change(|now| {
        let mut player = (*now.player).clone();
        player.status = Status::Paused;
        now.player = player.into();
    });
    rig.wait(FRAME);
    assert_eq!(
        rig.find("bar play").accessible_name.as_deref(),
        Some("Play")
    );
    rig.engine
        .change(|now| now.player = sung_model::Player::default().into());
    rig.wait(0.5);
    assert!(!rig.has("bar play"), "there is no bar without a song");
    rig.engine
        .change(|now| now.lyrics = Loadable::Loading.into());
    rig.wait(FRAME);
}

/// Where rows of ten thousand songs are, after a long throw of the wheel.
#[test]
fn ten_thousand_songs_are_a_few_dozen_elements() {
    let mut rig = Rig::named("songs-many", Screen::new(1200.0, 800.0));
    let rows = |rig: &mut Rig| {
        let keys = rig.keys();
        keys.iter()
            .filter(|key| key.starts_with("song ") && !key.contains('/'))
            .count()
    };
    assert!((8..60).contains(&rows(&mut rig)), "{}", rows(&mut rig));
    let far = rig.keys().into_iter().filter_map(|key| {
        key.strip_prefix("song youtube:song")
            .and_then(|n| n.parse::<usize>().ok())
    });
    assert!(far.max().unwrap() > 1000);
}

#[test]
fn an_open_rail_and_a_queue_make_room_for_each_other() {
    let mut rig = Rig::new(State::Playing, Screen::new(900.0, 700.0));
    rig.click("rail menu");
    rig.wait(0.6);
    assert!(rig.has("rail lists"));
    rig.ctrl(rune::Key::Command('l'));
    rig.wait(0.6);
    assert!(rig.has("side") && !rig.has("rail lists"));
    rig.click("rail menu");
    rig.wait(0.6);
    assert!(!rig.has("side") && rig.has("rail lists"));
}

/// A song carried far, so that its old place is out of sight: no row jumps when it is let go, nor
/// when the engine says where it is.
#[test]
fn nothing_jumps_when_a_far_carried_song_of_the_queue_lands() {
    let mut rig = Rig::named("queue", WIDE);
    let rows = |rig: &mut Rig| -> Vec<(String, [f32; 4])> {
        let all = rig.elements().into_iter();
        let all = all.filter(|el| el.role == "listitem" && !el.exiting);
        let named = all.filter_map(|el| Some((el.key?, el.rect)));
        named.filter(|(key, _)| key.starts_with("queue ")).collect()
    };
    let (x, y) = rig.place("queue 3/grip");
    let low = WIDE.size.1 - 12.0;
    rig.runtime().pointer_move(x, y);
    rig.runtime().pointer_down(x, y);
    for step in 1..=10_u8 {
        rig.runtime()
            .pointer_move(x, y + (low - y) * 0.1 * f32::from(step));
        rig.wait(FRAME);
    }
    rig.wait(1.5);
    rig.asked();
    rig.runtime().pointer_up(x, low);
    rig.wait(FRAME);
    let asked = rig.asked();
    let [Command::MoveItem { key: 3, to }] = asked[..] else {
        panic!("{asked:?}");
    };
    assert!(to > 12, "{to}");
    let mut now = rows(&mut rig);
    for frame in 0..50 {
        if frame == 2 {
            rig.engine.change(|now| {
                let mut queue = (*now.queue).clone();
                let mut items = queue.items.to_vec();
                let from = items.iter().position(|item| item.key == 3).unwrap();
                let item = items.remove(from);
                items.insert(to, item);
                queue.items = items.into();
                now.queue = queue.into();
            });
        }
        rig.wait(FRAME);
        let next = rows(&mut rig);
        for (key, rect) in &next {
            let Some((_, was)) = now.iter().find(|(other, _)| other == key) else {
                continue;
            };
            let by = rect[1] - was[1];
            assert!(
                by.abs() < 0.4 * rect[3],
                "{key} jumps by {by} in frame {frame}"
            );
        }
        now = next;
    }
}
