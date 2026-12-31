//! The now playing page set up in other ways, and what lies behind it.

use std::sync::Arc;
use std::time::Duration;

use rune::Key;
use sung_model::{Backdrop, Command, Loadable, LyricLine, Scene, Setting, Staged, Status};
use sung_testkit::State;

use crate::filling::screened;
use crate::rig::{NARROW, Rig, Screen, WIDE};
use crate::scenes;

/// Has the engine do what it was asked, as far as it is about the page.
fn obey(rig: &mut Rig) {
    for command in rig.asked() {
        if let Command::Set(setting) = command {
            rig.engine
                .change(|now| Arc::make_mut(&mut now.settings).apply(setting));
        }
    }
}

fn staged(scene: Scene, screen: Screen) -> Rig {
    let mut rig = Rig::new(screened(scene), screen);
    choose(&rig, Staged::Scene(scene));
    rig.key(Key::Function(11));
    rig.wait(1.5);
    rig.asked();
    rig
}

fn choose(rig: &Rig, choice: Staged) {
    rig.engine
        .change(|now| Arc::make_mut(&mut now.settings).apply(Setting::Stage(choice)));
}

fn pause(rig: &Rig) {
    rig.engine
        .change(|now| Arc::make_mut(&mut now.player).status = Status::Paused);
}

fn heard(rig: &mut Rig) -> usize {
    let before = rig.engine.heard();
    rig.wait(1.0);
    rig.engine.heard() - before
}

/// The key goes through all of them and comes back to the first, and says so to the engine alone.
#[test]
fn a_key_goes_through_the_stages() {
    let mut rig = staged(Scene::Cover, WIDE);
    // This song has no video, so that one is passed over.
    for wanted in [1, 2, 3, 4, 5, 0] {
        rig.typed("s");
        obey(&mut rig);
        rig.wait(1.0);
        let scene = Scene::ALL[wanted];
        assert_eq!(rig.engine.now().settings.stage.scene, scene);
        assert_eq!(
            rig.has(&format!("stage {}", scene.name())),
            scene != Scene::Cover
        );
    }
    rig.key(Key::Escape);
    rig.wait(1.0);
    rig.typed("s");
    assert_eq!(rig.asked(), [], "it is about the page, which is closed");
}

/// The same for what lies behind it. A picture that was never chosen is passed over.
#[test]
fn a_key_goes_through_the_backdrops() {
    let mut rig = staged(Scene::Cover, WIDE);
    let mut seen = Vec::new();
    for _ in 0..4 {
        rig.typed("b");
        obey(&mut rig);
        rig.wait(0.5);
        seen.push(rig.engine.now().settings.stage.backdrop);
    }
    let all = [
        Backdrop::Drift,
        Backdrop::Cover,
        Backdrop::Black,
        Backdrop::Quiet,
    ];
    assert_eq!(seen, all);
}

/// The choice opens out of its button, chooses, and gives the keyboard back.
#[test]
fn the_choice_is_made_with_the_keyboard_alone() {
    let mut rig = staged(Scene::Cover, WIDE);
    for _ in 0..12 {
        if rig.focus().as_deref() != Some("page stages") {
            rig.key(Key::Tab);
        }
    }
    assert_eq!(rig.focus().as_deref(), Some("page stages"));
    rig.key(Key::Enter);
    rig.wait(1.0);
    assert_eq!(rig.focus().as_deref(), Some("stage of Cover"));
    rig.key(Key::Right);
    rig.key(Key::Right);
    rig.key(Key::Enter);
    let records = Command::Set(Setting::Stage(Staged::Scene(Scene::Records)));
    assert!(rig.asked().contains(&records));
    rig.key(Key::Escape);
    rig.wait(1.0);
    assert!(rig.has("now playing"), "only the choice goes");
    assert_eq!(rig.focus().as_deref(), Some("page stages"));
}

/// In a narrow window it comes out of the menu, and the keyboard goes back to that.
#[test]
fn the_keyboard_goes_back_where_there_is_no_button() {
    let mut rig = staged(Scene::Cover, NARROW);
    for (key, to) in [
        (Key::Tab, "playing more"),
        (Key::Down, "menu view"),
        (Key::Down, "menu stages"),
    ] {
        for _ in 0..20 {
            if rig.focus().as_deref() != Some(to) {
                rig.key(key.clone());
            }
        }
        assert_eq!(rig.focus().as_deref(), Some(to));
        rig.key(Key::Enter);
        rig.wait(1.0);
    }
    assert_eq!(rig.focus().as_deref(), Some("stage of Cover"));
    rig.key(Key::Escape);
    rig.wait(1.0);
    assert_eq!(rig.focus().as_deref(), Some("playing more"));
}

/// A press beside it closes it too, and does nothing else.
#[test]
fn a_press_beside_the_choice_closes_it() {
    let mut rig = staged(Scene::Cover, WIDE);
    rig.click("page stages");
    rig.wait(1.0);
    assert!(rig.has("beside stages"));
    rig.click("beside stages");
    rig.wait(1.0);
    assert!(!rig.has("beside stages") && rig.has("now playing"));
    assert_eq!(rig.asked(), []);
}

/// The arrows go through the queue and Enter plays what they stopped at.
#[test]
fn a_record_is_found_and_played() {
    let mut rig = staged(Scene::Records, WIDE);
    let (current, keys) = {
        let now = rig.engine.now();
        let keys: Vec<u64> = now.queue.items.iter().map(|item| item.key).collect();
        (now.queue.current.unwrap(), keys)
    };
    rig.key(Key::Enter);
    assert_eq!(rig.asked(), [Command::Toggle], "the one that is on");
    rig.key(Key::Right);
    rig.key(Key::Right);
    rig.wait(1.0);
    assert!(rig.has(&format!("record {}", keys[current + 2])));
    rig.key(Key::Enter);
    assert_eq!(rig.asked(), [Command::PlayItem(keys[current + 2])]);
    // Left alone it goes back to what plays.
    rig.wait(7.5);
    rig.key(Key::Enter);
    assert_eq!(rig.asked(), [Command::Toggle]);
}

/// The wheel and a hand do the same, and neither goes past the ends.
#[test]
fn the_records_follow_the_wheel_and_a_hand() {
    let mut rig = staged(Scene::Records, WIDE);
    let keys: Vec<u64> = {
        let now = rig.engine.now();
        now.queue.items.iter().map(|item| item.key).collect()
    };
    let current = rig.engine.now().queue.current.unwrap();
    rig.runtime().pointer_move(600.0, 300.0);
    let mut event = rune::WheelEvent::default();
    (event.x, event.y, event.dy) = (600.0, 300.0, -120.0);
    (event.ticks, event.notch) = (Some(-1.0), true);
    rig.runtime().wheel_event(event);
    rig.wait(1.0);
    rig.key(Key::Enter);
    let played = |commands: Vec<Command>| {
        let [Command::PlayItem(key)] = commands[..] else {
            panic!("{commands:?}");
        };
        keys.iter().position(|one| *one == key).unwrap()
    };
    let wheeled = played(rig.asked());
    assert_eq!(wheeled.abs_diff(current), 1);
    // A hand that pulls the row far to the left, beyond its end.
    rig.runtime().pointer_down(900.0, 300.0);
    for step in 1..=60_u8 {
        rig.runtime()
            .pointer_move(900.0 - 300.0 * f32::from(step), 300.0);
        rig.wait(1.0 / 60.0);
    }
    rig.runtime().pointer_up(-17100.0, 300.0);
    rig.wait(2.0);
    assert_eq!(
        rig.asked(),
        [],
        "a hand that lets go of the row plays nothing"
    );
    rig.key(Key::Enter);
    assert_eq!(played(rig.asked()), keys.len() - 1);
}

/// Whatever a queue is, only what stands in the window is built.
#[test]
fn a_long_queue_has_no_more_records_than_are_seen() {
    let mut rig = Rig::new(State::Large, WIDE);
    choose(&rig, Staged::Scene(Scene::Records));
    rig.key(Key::Function(11));
    rig.engine.change(crate::fake::grow);
    rig.wait(1.0);
    assert!(rig.engine.now().queue.items.len() > 500);
    let records = |rig: &mut Rig| {
        let keys = rig.keys();
        keys.iter().filter(|key| key.starts_with("record ")).count()
    };
    assert!((2..=9).contains(&records(&mut rig)));
}

/// Nobody measures the sound or draws a picture for what stands still, is not seen or was not
/// wanted.
#[test]
fn a_stage_costs_nothing_while_it_rests() {
    for scene in Scene::ALL {
        for backdrop in [
            Backdrop::Quiet,
            Backdrop::Drift,
            Backdrop::Cover,
            Backdrop::Black,
        ] {
            let mut rig = staged(*scene, WIDE);
            choose(&rig, Staged::Backdrop(backdrop));
            rig.wait(1.0);
            // A video from edge to edge leaves nothing of the backdrop to be seen.
            let flows = backdrop == Backdrop::Drift || *scene == Scene::Flow;
            let drifts = flows && *scene != Scene::Film;
            let listens = *scene == Scene::Horizon || drifts;
            assert_eq!(heard(&mut rig) > 20, listens, "{scene:?} {backdrop:?}");
            pause(&rig);
            rig.wait(6.0);
            assert_eq!(heard(&mut rig), 0, "{scene:?} {backdrop:?} is paused");
            // On a busy computer a cover may come only now.
            let rests = (0..50).any(|_| {
                std::thread::park_timeout(Duration::from_millis(10));
                rig.wait(0.5);
                rig.runtime().next_wake().is_none()
            });
            assert!(rests, "{scene:?} {backdrop:?}");
        }
    }
    // Nor does it for a window that nobody sees.
    let mut rig = staged(Scene::Flow, WIDE);
    rig.wait(1.0);
    rig.runtime().set_live_visible(false);
    rig.wait(1.5);
    assert_eq!(rig.runtime().next_wake(), None, "hidden");
    let mut rig = staged(Scene::Horizon, WIDE);
    choose(&rig, Staged::Backdrop(Backdrop::Drift));
    rig.key(Key::Escape);
    rig.wait(1.0);
    assert_eq!(heard(&mut rig), 0, "the page is closed");
}

/// Who asked for less movement has the same pages, standing still.
#[test]
fn a_stage_stands_still_for_who_asked_for_that() {
    for scene in Scene::ALL {
        let mut rig = staged(*scene, WIDE);
        choose(&rig, Staged::Backdrop(Backdrop::Drift));
        rig.engine
            .change(|now| Arc::make_mut(&mut now.settings).reduce_motion = true);
        rig.wait(1.0);
        assert_eq!(heard(&mut rig), 0, "{scene:?}");
        assert_eq!(
            rig.has(&format!("stage {}", scene.name())),
            *scene != Scene::Cover
        );
    }
}

/// Between any two stages there is one cover all the way, and it goes from its old place to its
/// new one without a jump.
#[test]
fn the_cover_flies_from_one_stage_to_the_next() {
    let with_cover = [Scene::Cover, Scene::Flow, Scene::Records, Scene::Horizon];
    for screen in [WIDE, NARROW] {
        for from in with_cover {
            for to in with_cover.into_iter().filter(|to| *to != from) {
                let mut rig = staged(from, screen);
                let start = rig.find("page cover").rect;
                choose(&rig, Staged::Scene(to));
                let mut last = start;
                let mut way = Vec::new();
                for _ in 0..70 {
                    rig.wait(1.0 / 60.0);
                    let now = rig.find("page cover").rect;
                    let step = (now[0] - last[0]).abs().max((now[1] - last[1]).abs());
                    way.push(step);
                    last = now;
                }
                let far = (last[0] - start[0]).abs().max((last[1] - start[1]).abs());
                let most = way.iter().copied().fold(0.0, f32::max);
                assert!(
                    most <= (far * 0.45).max(4.0),
                    "{from:?} to {to:?}: {most} of {far} in one picture"
                );
                assert!(way.iter().rev().take(10).all(|step| *step < 1.0));
            }
        }
    }
}

/// Three choices become two. The word of the third once faded beside the pill, on nothing.
#[test]
fn a_shorter_choice_leaves_no_word_beside_itself() {
    let words = |rig: &mut Rig| {
        // What is leaving too.
        let mut all = rig.runtime().elements();
        all.retain(|element| element.text.as_deref() == Some("Queue") && element.opacity > 0.0);
        all.len()
    };
    let mut rig = staged(Scene::Records, WIDE);
    choose(&rig, Staged::Scene(Scene::Cover));
    rig.wait(0.05);
    let first = words(&mut rig);
    rig.rest(2.0);
    assert_eq!(first, words(&mut rig));
}

/// From edge to edge it would be over every control, and hide them while it flies.
#[test]
fn a_cover_from_edge_to_edge_flies_over_nothing() {
    for (from, to) in [
        (Scene::Cover, Scene::Wide),
        (Scene::Wide, Scene::Horizon),
        (Scene::Records, Scene::Wide),
        (Scene::Wide, Scene::Cover),
    ] {
        let mut rig = staged(from, WIDE);
        choose(&rig, Staged::Scene(to));
        for _ in 0..30 {
            rig.wait(1.0 / 60.0);
            let flying = rig.elements().into_iter().find(|el| el.flying);
            assert_eq!(flying.and_then(|el| el.key), None, "{from:?} to {to:?}");
        }
    }
}

/// It stands there whole while it flies, and then sinks half behind the water. From a stage without
/// a cover nothing flies, and it is where it belongs from the first picture on.
#[test]
fn the_sun_waits_only_for_a_cover_that_flies() {
    for (from, waits) in [
        (Scene::Records, true),
        (Scene::Words, false),
        (Scene::Wide, false),
        (Scene::Film, false),
    ] {
        let mut rig = staged(from, WIDE);
        choose(&rig, Staged::Scene(Scene::Horizon));
        rig.wait(0.1);
        assert_eq!(rig.runtime().state.travels(), waits, "from {from:?}");
        let whole = rig.find("page cover");
        assert_eq!(whole.opacity > 0.0, waits, "from {from:?}");
        rig.wait(1.5);
        assert!(!rig.runtime().state.travels(), "from {from:?}: for ever");
    }
}

/// Without words that carry times the title stands there, and with them the one that is sung.
#[test]
fn the_words_are_there_with_or_without_times() {
    let mut rig = staged(Scene::Words, WIDE);
    let sung = |rig: &mut Rig| {
        let keys = rig.keys();
        keys.iter().any(|key| key.starts_with("stage line"))
    };
    assert!(sung(&mut rig));
    let mut rig = Rig::new(State::PlainLyrics, WIDE);
    choose(&rig, Staged::Scene(Scene::Words));
    rig.key(Key::Function(11));
    rig.wait(1.0);
    assert!(!sung(&mut rig) && rig.has("stage title") && rig.has("stage artist"));
}

/// The bar has the controls on a stage, and what opens the lyrics there closes them again.
#[test]
fn the_bar_goes_back_from_the_words_to_the_stage() {
    let mut rig = staged(Scene::Records, WIDE);
    assert!(!rig.has("beside stage"));
    rig.click("bar lyrics");
    rig.wait(1.0);
    assert!(rig.has("beside stage"));
    rig.click("bar lyrics");
    rig.wait(1.0);
    assert!(!rig.has("beside stage") && rig.has("now playing"));
}

/// Whatever brings the words back on the page, the line that is sung stands in the middle of them,
/// also while the song rests and nothing else would take them there.
#[test]
fn the_words_come_back_at_the_line_that_is_sung() {
    let mut rig = staged(Scene::Cover, WIDE);
    crate::lyrics::at(&mut rig, 85.0, 0.0);
    let begun = |line: &LyricLine| line.start.is_some_and(|start| start.as_secs() <= 85);
    let line = match &*rig.engine.now().lyrics {
        Loadable::Ready(Some(words)) => words.lines.iter().rposition(begun).unwrap(),
        _ => panic!("no words"),
    };
    let in_the_middle = |rig: &mut Rig, why: &str| {
        rig.wait(1.0);
        let list = rig.find("page lyrics").rect;
        let line = rig.find(&format!("page lyric {line}")).rect;
        let off = (line[1] + line[3] * 0.5) - (list[1] + list[3] * 0.5);
        assert!(off.abs() < 60.0, "{why}: {off} from the middle");
    };
    in_the_middle(&mut rig, "opened");
    for scene in [Scene::Records, Scene::Words, Scene::Wide] {
        choose(&rig, Staged::Scene(scene));
        rig.wait(1.0);
        assert!(!rig.has("page lyrics"));
        choose(&rig, Staged::Scene(Scene::Cover));
        in_the_middle(&mut rig, scene.name());
    }
    // This song has no video, and the cover stands in for it.
    choose(&rig, Staged::Scene(Scene::Records));
    rig.wait(1.0);
    choose(&rig, Staged::Scene(Scene::Film));
    in_the_middle(&mut rig, "no video");
    // A narrow page has the cover alone.
    rig.runtime().set_viewport(NARROW.size, 1.0);
    rig.wait(1.0);
    assert!(!rig.has("page lyrics"));
    rig.runtime().set_viewport(WIDE.size, 1.0);
    in_the_middle(&mut rig, "wider");
}

/// A picture is chosen before it is shown, and one that was chosen is asked for again only when
/// its card is pressed a second time.
#[test]
fn a_picture_is_asked_for_once() {
    let mut rig = staged(Scene::Cover, WIDE);
    rig.click("page stages");
    rig.wait(1.0);
    rig.click("backdrop of Picture");
    rig.wait(0.2);
    assert_eq!(rig.asked(), [], "nothing to show yet");
    let file = std::path::PathBuf::from("/pictures/hills.jpg");
    rig.runtime().resolve_file_dialog(Some(file)).unwrap();
    rig.wait(0.2);
    let chosen = Staged::Picture(Some("/pictures/hills.jpg".into()));
    assert_eq!(rig.asked(), [Command::Set(Setting::Stage(chosen.clone()))]);
    choose(&rig, chosen);
    choose(&rig, Staged::Backdrop(Backdrop::Quiet));
    rig.wait(0.5);
    rig.click("backdrop of Picture");
    let again = Staged::Backdrop(Backdrop::Picture);
    assert_eq!(rig.asked(), [Command::Set(Setting::Stage(again))]);
}

/// A picture is made softer once, away from the window, and what is there stays until it is. As it is
/// it costs what it did.
#[test]
fn a_picture_is_made_softer_once() {
    const FILE: &str = "/pictures/cover:7";
    let mut rig = staged(Scene::Cover, WIDE);
    let asked = |rig: &Rig| {
        let all = rig.engine.fetched().into_iter();
        let own = all.filter(|(address, _)| address.ends_with(FILE));
        own.map(|(_, pixels)| pixels).collect::<Vec<_>>()
    };
    let soften = |rig: &Rig, softness: u8| {
        rig.engine
            .change(|now| scenes::picture(Arc::make_mut(&mut now.settings), softness));
    };
    let until = |rig: &mut Rig, key: &str| {
        // On a busy computer that takes a while.
        let begun = std::time::Instant::now();
        while !rig.has(key) {
            assert!(begun.elapsed().as_secs() < 30, "{key}: {:?}", rig.keys());
            std::thread::park_timeout(Duration::from_millis(5));
            rig.wait(0.1);
        }
    };
    let bare = format!("backdrop {FILE}");
    let soft = |softness: u8| format!("backdrop own:{FILE} {softness}");
    let closed = rig.engine.closed();
    let held = closed.write();
    soften(&rig, 40);
    rig.wait(1.0);
    assert!(rig.has(&format!("{bare} coming")), "nothing is there yet");
    drop(held);
    until(&mut rig, &soft(40));
    // It is made of a small one, and the large one is not even fetched.
    assert!(
        asked(&rig).iter().all(|pixels| *pixels <= 480),
        "{:?}",
        asked(&rig)
    );
    // The last one stays until the next is there.
    let held = closed.write();
    soften(&rig, 80);
    rig.wait(1.0);
    assert!(rig.has(&soft(40)), "{:?}", rig.keys());
    drop(held);
    until(&mut rig, &soft(80));
    let fetched = asked(&rig).len();
    rig.key(Key::Escape);
    rig.wait(1.0);
    rig.key(Key::Function(11));
    rig.wait(0.1);
    assert!(rig.has(&soft(80)), "it is still there");
    pause(&rig);
    rig.wait(6.0);
    assert_eq!(asked(&rig).len(), fetched);
    soften(&rig, 0);
    rig.wait(1.0);
    assert!(rig.has(&bare) && !rig.has(&soft(80)));
    let large = asked(&rig).into_iter().max().unwrap();
    assert!(large >= 1000, "{large}: as sharp as it was");
}

/// The slider for it stands under the one for how dark, and only for a picture.
#[test]
fn how_soft_a_picture_is_is_chosen_in_settings() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.ctrl(Key::Command(','));
    rig.wait(1.0);
    rig.ctrl(Key::Command('f'));
    rig.typed("softness");
    rig.wait(1.0);
    assert!(!rig.has("set Backdrop softness"), "there is no picture");
    rig.engine
        .change(|now| scenes::picture(Arc::make_mut(&mut now.settings), 0));
    rig.wait(1.0);
    assert_eq!(rig.find("set Backdrop softness").role, "slider");
    rig.asked();
    let [x, y, wide, high] = rig.find("set Backdrop softness").rect;
    let y = y + high * 0.5;
    rig.runtime().pointer_down(x + 1.0, y);
    for part in 1..=5_u8 {
        rig.runtime()
            .pointer_move(x + wide * 0.1 * f32::from(part), y);
        rig.wait(0.05);
    }
    rig.runtime().pointer_up(x + wide * 0.5, y);
    rig.wait(0.05);
    let asked = rig.asked();
    let [Command::Set(Setting::Stage(Staged::Softness(to)))] = asked[..] else {
        panic!("{asked:?}");
    };
    assert!((40..=60).contains(&to), "{to} in the middle");
}

/// The wave asks for the sound while a song plays and is seen, and only if it was chosen.
#[test]
fn the_wave_follows_the_sound_only_for_who_chose_it() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.engine.sounds([0.4; sung_model::BANDS]);
    assert_eq!(heard(&mut rig), 0, "it was not chosen");
    choose(&rig, Staged::LivelyWave(true));
    rig.wait(0.5);
    let often = heard(&mut rig);
    assert!((30..=62).contains(&often), "{often} times in a second");
    rig.engine.change(|now| {
        Arc::make_mut(&mut now.settings).reduce_motion = true;
    });
    rig.wait(0.5);
    assert_eq!(heard(&mut rig), 0, "nothing is to move");
    rig.engine.change(|now| {
        Arc::make_mut(&mut now.settings).reduce_motion = false;
    });
    rig.wait(0.5);
    pause(&rig);
    rig.wait(2.0);
    assert_eq!(heard(&mut rig), 0, "nothing is heard");
    assert!(!rig.runtime().frame(crate::rig::FRAME), "it lies flat");
    assert_eq!(rig.runtime().next_wake(), None);
}

/// The light has the size of the cover, ends above the title, and is there for who chose it.
#[test]
fn a_light_stands_behind_the_cover_for_who_chose_it() {
    let mut rig = staged(Scene::Cover, WIDE);
    assert!(!rig.has("page glow"));
    choose(&rig, Staged::Glow(true));
    rig.wait(1.0);
    let (light, cover) = (rig.find("page glow").rect, rig.find("page cover").rect);
    assert!((light[0] - cover[0]).abs() < 0.5 && (light[2] - cover[2]).abs() < 0.5);
    assert!(
        light[1] + light[3] < cover[1] + cover[3] - 30.0,
        "{light:?} behind {cover:?}"
    );
    choose(&rig, Staged::Scene(Scene::Wide));
    rig.wait(1.0);
    assert!(
        !rig.has("page glow"),
        "from edge to edge there is nothing behind it"
    );
}

/// Bold text is bolder wherever there is text, and as large as it was.
#[test]
fn bold_text_is_bolder_everywhere() {
    let mut rig = staged(Scene::Cover, WIDE);
    let mut styles = |bold: bool| {
        choose(&rig, Staged::BoldText(bold));
        rig.wait(1.0);
        let all = rig.elements().into_iter();
        let texts = all.filter_map(|one| Some((one.text?, one.text_style?)));
        // The words of the song are as bold as text gets by themselves.
        texts
            .filter(|(words, style)| !words.is_empty() && style.size < 27.0)
            .map(|(words, style)| (words, style.size, style.weight))
            .collect::<Vec<_>>()
    };
    let (usual, bold) = (styles(false), styles(true));
    assert!(usual.len() > 8, "{usual:?}");
    for ((words, size, weight), (same, now, bolder)) in usual.iter().zip(&bold) {
        assert_eq!((words, size.to_bits()), (same, now.to_bits()));
        assert!(bolder > weight, "{words} stays at {weight}");
    }
    assert_eq!(styles(false), usual);
}

/// The names of kinds are set smaller, and closer, where there is little room. They get bolder there
/// as well, and still have it.
#[test]
fn bold_text_is_bolder_where_there_is_little_room() {
    let mut smallest = f32::MAX;
    for width in [360.0, 420.0, 480.0, 540.0, 600.0] {
        let mut rig = Rig::named("podcasts", Screen::new(width, 720.0));
        let mut kinds = |bold: bool| {
            choose(&rig, Staged::BoldText(bold));
            rig.wait(1.0);
            let all = rig.elements();
            let names = all.iter().filter_map(|one| {
                let (cell, _) = one.path.rsplit_once('/')?;
                let is_name =
                    cell.contains("tops/") && cell.contains(" choice/") && one.text.is_some();
                let cell = all.iter().find(|of| is_name && of.path == cell)?;
                Some((one.clone(), cell.rect[2]))
            });
            names.collect::<Vec<_>>()
        };
        let (usual, bold) = (kinds(false), kinds(true));
        assert!(usual.len() > 8 && usual.len() == bold.len(), "{width}");
        for ((usual, _), (bold, room)) in usual.iter().zip(&bold) {
            let name = usual.text.as_deref();
            let (style, before) = (bold.text_style.as_ref(), usual.text_style.as_ref());
            assert!(
                style.unwrap().weight > before.unwrap().weight,
                "{width} {name:?}"
            );
            let wide = bold.rect[2];
            assert!(wide + 4.0 <= *room, "{width} {name:?}: {wide} in {room}");
            smallest = smallest.min(style.unwrap().size);
        }
    }
    assert!(smallest < 13.0, "none was small: {smallest}");
}

/// After a click there is no ring, or, for who wants to see it always, one around what was clicked.
#[test]
fn the_focus_is_shown_after_a_click_for_who_wants_that() {
    /// What is drawn as a line and nothing else.
    fn lines(rig: &mut Rig) -> usize {
        let drawn = rig.runtime().instances();
        let bare = drawn
            .iter()
            .filter(|one| one.fill[3] == 0.0 && one.border[3] > 0.0);
        bare.count()
    }
    for always in [false, true] {
        let mut rig = Rig::new(State::Playing, WIDE);
        choose(&rig, Staged::FocusRing(always));
        rig.wait(0.5);
        let without = lines(&mut rig);
        rig.key(Key::Tab);
        rig.wait(0.5);
        assert!(lines(&mut rig) > without, "the keyboard shows it always");
        rig.click("bar shuffle");
        rig.wait(0.5);
        let at = rig.focus();
        assert_eq!(at.as_deref() == Some("bar shuffle"), always, "{at:?}");
        assert_eq!(lines(&mut rig) > without, always);
    }
}

/// Black and a picture are dark whatever the window is, and what is written on them is light. The
/// window itself stays as it is.
#[test]
fn a_dark_backdrop_makes_the_page_dark_and_nothing_else() {
    let mut rig = staged(Scene::Records, WIDE);
    // The words under the record, which are read on the page itself.
    let bright = |rig: &mut Rig| {
        let title = rig
            .engine
            .now()
            .player
            .track
            .as_ref()
            .unwrap()
            .title
            .clone();
        let mut words = rig.elements().into_iter().filter(|el| {
            let large = el
                .text_style
                .as_ref()
                .is_some_and(|style| style.size > 20.0);
            large && el.text.as_deref() == Some(&*title)
        });
        words.next_back().unwrap().text_color.unwrap().r
    };
    assert!(bright(&mut rig) < 0.1, "a light window has a light page");
    choose(&rig, Staged::Backdrop(Backdrop::Black));
    rig.wait(1.0);
    assert!(bright(&mut rig) > 0.7);
    assert!(!rig.runtime().state.theme().dark);
}

/// The bar is glass: pieces of lines and rows that ran on beneath it would be read through it.
#[test]
fn words_and_queue_beside_a_stage_end_over_the_bar() {
    for (scene, pane) in [
        ("wide-lyrics", "page lyrics"),
        ("horizon-lyrics", "page lyrics"),
        ("records-queue", "page queue scroll"),
    ] {
        let mut rig = Rig::named(scene, WIDE);
        let [_, top, _, high] = rig.find(pane).rect;
        let bar = rig.find("player").rect[1];
        assert!(
            high > 400.0 && top + high <= bar,
            "{scene}: {} over {bar}",
            top + high
        );
    }
}

/// Pulled by one side only, a window has the same cover at another place. In a row of records it
/// makes room for the disc.
#[test]
fn the_cover_goes_with_a_window_that_is_made_wider() {
    for scene in [Scene::Records, Scene::Horizon] {
        let mut rig = staged(scene, Screen::new(760.0, 480.0));
        for wide in [1600.0, 1100.0, 1400.0] {
            rig.runtime().set_viewport((wide, 480.0), 1.0);
            rig.wait(1.5);
            let [left, _, side, _] = rig.find("page cover").rect;
            let middle = left + side * 0.5;
            assert!(
                (middle - wide * 0.5).abs() < 40.0,
                "{scene:?}: the cover is at {middle} in a window of {wide}"
            );
        }
    }
}
