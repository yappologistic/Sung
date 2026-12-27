//! The page for the sound: what a person does there and what the engine is asked for it.

use std::sync::Arc;

use rune::{Key, Mods};
use sung_model::{
    Command, DeskChoice, Question, Setting, Settings, Shape, Shaping, SongEdit, Status, Tone,
};
use sung_testkit::State;

use crate::rig::{NARROW, Rig, TALL, WIDE};

/// What was asked about the sound, which the engine then does.
fn obey(rig: &mut Rig) -> Vec<Shape> {
    let asked = rig.asked().into_iter();
    let shapes = asked.filter_map(|command| match command {
        Command::Set(Setting::Sound(shape)) => Some(shape),
        _ => None,
    });
    let shapes: Vec<Shape> = shapes.collect();
    let done = shapes.clone();
    settings(rig, |settings| {
        for shape in done {
            settings.apply(Setting::Sound(shape));
        }
    });
    shapes
}

fn settings(rig: &mut Rig, with: impl FnOnce(&mut Settings)) {
    rig.engine.change(|now| {
        let mut settings = (*now.settings).clone();
        with(&mut settings);
        now.settings = settings.into();
    });
    rig.wait(0.1);
}

/// The tone for the output in use, as it was asked for last.
fn tone(shapes: &[Shape]) -> Tone {
    let Some(Shape::Tone(outlet, tone)) = shapes.last() else {
        panic!("no tone in {shapes:?}");
    };
    assert_eq!(&**outlet, "Speakers");
    *tone
}

/// The middle of a handle on the curve, which is what the eye sees of a band.
fn handle(rig: &mut Rig, band: usize) -> [f32; 2] {
    let [x, y, wide, high] = rig.find(&format!("tone {band}")).rect;
    assert!((high - 224.0).abs() < 0.1, "{high}");
    [x + wide * 0.5, y + high * 0.5]
}

#[test]
fn a_band_is_pulled_to_where_the_pointer_is() {
    for screen in [WIDE, NARROW] {
        let mut rig = Rig::named("sound", screen);
        let [x, y] = handle(&mut rig, 3);
        rig.runtime().pointer_move(x, y);
        rig.runtime().pointer_down(x, y);
        rig.wait(0.05);
        // 14 dB are half of its height, and 48 pixels are 6 of them.
        for step in 1..=6_u8 {
            rig.runtime().pointer_move(x, y - 8.0 * f32::from(step));
            rig.wait(0.02);
        }
        let shapes = obey(&mut rig);
        assert!(
            shapes.len() >= 6,
            "it is heard while it is pulled: {shapes:?}"
        );
        assert_eq!(tone(&shapes), [0, 0, 0, 12, 0, 0, 0, 0, 0, 0]);
        assert!(rig.says("250 Hz  +6 dB"));
        // Far over the top it stays at 12.
        rig.runtime().pointer_move(x + 300.0, y - 900.0);
        rig.wait(0.05);
        rig.runtime().pointer_up(x + 300.0, y - 900.0);
        rig.wait(0.05);
        assert_eq!(tone(&obey(&mut rig)), [0, 0, 0, 24, 0, 0, 0, 0, 0, 0]);
        rig.wait(1.0);
        assert_eq!(obey(&mut rig), [], "nothing more once it is let go");
    }
}

#[test]
fn a_band_goes_by_half_a_decibel_with_the_keys() {
    let mut rig = Rig::named("sound", WIDE);
    while rig.focus().as_deref() != Some("tone 0") {
        rig.key(Key::Tab);
    }
    rig.key(Key::Up);
    rig.key(Key::Up);
    // The engine has answered neither of them.
    let shapes = obey(&mut rig);
    assert_eq!(shapes.len(), 2);
    assert_eq!(tone(&shapes)[0], 2);
    assert!(rig.says("32 Hz  +1 dB"));
    rig.key(Key::Down);
    assert_eq!(tone(&obey(&mut rig))[0], 1);
    rig.key(Key::End);
    assert_eq!(tone(&obey(&mut rig))[0], 24);
    rig.key(Key::Up);
    assert_eq!(obey(&mut rig), [], "it is as far as it goes");
    rig.key(Key::Home);
    assert_eq!(tone(&obey(&mut rig))[0], -24);
    // The next one is the next stop, and the first keeps its level.
    rig.key(Key::Tab);
    assert_eq!(rig.focus().as_deref(), Some("tone 1"));
    rig.key(Key::Up);
    assert_eq!(tone(&obey(&mut rig))[..3], [-24, 1, 0]);
}

/// What a screen reader is told of each handle.
#[test]
fn each_band_says_what_it_is_and_where() {
    let mut rig = Rig::named("sound-shaped", WIDE);
    let tree = rig.runtime().accessibility_tree();
    let wanted = [
        ("tone 0", "32 Hz", "0 dB"),
        ("tone 3", "250 Hz", "+4 dB"),
        ("tone 7", "4 kHz", "−6 dB"),
    ];
    for (key, name, value) in wanted {
        let mut nodes = tree.nodes.iter().map(|(_, node)| node);
        let node = nodes.find(|node| node.author_id() == Some(key)).unwrap();
        assert_eq!((node.label(), node.value()), (Some(name), Some(value)));
        let range = (node.min_numeric_value(), node.max_numeric_value());
        assert_eq!(range, (Some(-12.0), Some(12.0)));
    }
}

#[test]
fn a_curve_is_chosen_and_the_one_that_holds_is_marked() {
    let mut rig = Rig::named("sound", TALL);
    assert_eq!(rig.is_on("tone preset Flat"), Some(true));
    for (name, wanted) in Shaping::PRESETS {
        rig.click(&format!("tone preset {name}"));
        let shapes = obey(&mut rig);
        if wanted == Tone::default() {
            assert_eq!(shapes, [], "it was that already");
        } else {
            assert_eq!(tone(&shapes), wanted);
        }
        for (other, _) in Shaping::PRESETS {
            let on = rig.is_on(&format!("tone preset {other}"));
            assert_eq!(on, Some(other == name), "{other} while {name} is chosen");
        }
        assert!(!rig.has("tone save"), "everybody has that one");
    }
}

#[test]
fn a_curve_of_ones_own_gets_a_name_another_and_goes() {
    let mut rig = Rig::named("sound", TALL);
    let mine = [3, 0, 0, 0, 0, 0, 0, 0, 0, -5];
    settings(&mut rig, |settings| {
        settings.apply(Setting::Sound(Shape::Tone("Speakers".into(), mine)));
    });
    rig.click("tone save");
    rig.wait(0.5);
    rig.key(Key::Enter);
    assert_eq!(
        obey(&mut rig),
        [],
        "without a name there is nothing to keep"
    );
    rig.typed("  Attic ");
    rig.key(Key::Enter);
    let kept = Shape::Keep("Attic".into(), mine);
    assert_eq!(obey(&mut rig), [kept]);
    rig.wait(0.5);
    assert_eq!(rig.is_on("tone own Attic"), Some(true));
    assert!(!rig.has("tone save"));
    rig.click("tone rename");
    rig.wait(0.5);
    rig.ctrl(Key::Command('a'));
    rig.typed("Cellar");
    rig.key(Key::Enter);
    let renamed = Shape::Rename("Attic".into(), "Cellar".into());
    assert_eq!(obey(&mut rig), [renamed]);
    rig.wait(0.5);
    assert_eq!(rig.is_on("tone own Cellar"), Some(true));
    rig.click("tone delete");
    assert_eq!(obey(&mut rig), [Shape::Forget("Cellar".into())]);
    // The name goes, and what is heard stays.
    assert!(!rig.has("tone own Cellar") && rig.has("tone save"));
    assert_eq!(
        rig.engine.now().settings.sound.fitted("Speakers").tone,
        mine
    );
}

fn compared(rig: &Rig) -> Vec<bool> {
    let asked = rig.asked().into_iter();
    let original = |command| match command {
        Command::Original(on) => Some(on),
        _ => None,
    };
    asked.filter_map(original).collect()
}

#[test]
fn the_original_is_heard_for_as_long_as_the_button_is_held() {
    let mut rig = Rig::named("sound-shaped", TALL);
    let (x, y) = rig.place("tone original");
    rig.runtime().pointer_move(x, y);
    rig.runtime().pointer_down(x, y);
    rig.wait(0.5);
    assert_eq!(compared(&rig), [true]);
    rig.runtime().pointer_up(x, y);
    rig.wait(0.5);
    assert_eq!(compared(&rig), [false]);
    // Let go somewhere else it ends too.
    rig.runtime().pointer_down(x, y);
    rig.wait(0.1);
    rig.runtime().pointer_move(x + 400.0, y - 300.0);
    rig.runtime().pointer_up(x + 400.0, y - 300.0);
    rig.wait(0.1);
    assert_eq!(compared(&rig), [true, false]);
}

/// Nobody can go away and leave the sound like that.
#[test]
fn whoever_leaves_the_page_does_not_leave_the_original_on() {
    let mut rig = Rig::named("sound-shaped", TALL);
    let (x, y) = rig.place("tone original");
    rig.runtime().pointer_move(x, y);
    rig.runtime().pointer_down(x, y);
    rig.wait(0.1);
    assert_eq!(compared(&rig), [true]);
    rig.key(Key::Escape);
    rig.ctrl(Key::Command('1'));
    rig.wait(0.5);
    assert_eq!(compared(&rig), [false]);
    // With the keyboard it is pressed and stays in, also under the page of what plays.
    let mut rig = Rig::named("sound-shaped", TALL);
    while rig.focus().as_deref() != Some("tone original") {
        rig.key(Key::Tab);
    }
    rig.key(Key::Enter);
    assert_eq!(compared(&rig), [true]);
    rig.ctrl(Key::Command('j'));
    rig.wait(1.0);
    assert!(rig.has("page shuffle"));
    assert_eq!(compared(&rig), [false]);
}

#[test]
fn each_output_has_its_own_curve() {
    let mut rig = Rig::named("sound", TALL);
    rig.click("tone preset Bass");
    let bass = tone(&obey(&mut rig));
    assert!(rig.says("For Speakers"));
    rig.engine.change(|now| {
        let mut player = (*now.player).clone();
        let mut outlet = (*player.outlet).clone();
        outlet.key = "Speakers#headphones".into();
        outlet.ears = true;
        player.outlet = Arc::new(outlet);
        now.player = player.into();
    });
    rig.wait(0.5);
    assert!(rig.says("For headphones, Speakers"));
    assert_eq!(rig.is_on("tone preset Flat"), Some(true));
    rig.click("tone preset Voice");
    let asked = obey(&mut rig);
    let [Shape::Tone(outlet, _)] = &asked[..] else {
        panic!("{asked:?}");
    };
    assert_eq!(&**outlet, "Speakers#headphones");
    let sound = &rig.engine.now().settings.sound;
    assert_eq!(sound.fitted("Speakers").tone, bass);
}

#[test]
fn rooms_edits_headphones_and_the_singer_are_a_press_each() {
    let mut rig = Rig::named("sound", TALL);
    assert!(!rig.has("set How much of the room") && !rig.has("set How much quieter"));
    rig.click("Room Hall");
    rig.click("Slowed or sped up Slowed and wide");
    rig.click("set Headphones like speakers/2");
    rig.click("set Quieter singer");
    let shapes = obey(&mut rig);
    let wanted = [
        Shape::Room(sung_model::Room::Hall),
        Shape::Edit(SongEdit::SlowedWide),
        Shape::Crossfeed("Speakers".into(), sung_model::Crossfeed::Wide),
        Shape::Singer(true),
    ];
    assert_eq!(shapes, wanted);
    let settings = Arc::clone(&rig.engine.now().settings);
    assert_eq!((settings.speed, settings.keep_pitch), (85, false));
    // How much only stands there while it is about something.
    assert!(rig.has("set How much of the room") && rig.has("set How much quieter"));
    rig.click("Room As it is");
    obey(&mut rig);
    assert!(!rig.has("set How much of the room"));
}

#[test]
fn a_slider_of_the_page_goes_by_fives() {
    let mut rig = Rig::named("sound", TALL);
    while rig.focus().as_deref() != Some("set Highest volume") {
        rig.key(Key::Tab);
    }
    rig.key(Key::Left);
    rig.key(Key::Left);
    assert_eq!(obey(&mut rig), [Shape::Highest(95), Shape::Highest(90)]);
    rig.key(Key::Home);
    assert_eq!(obey(&mut rig), [Shape::Highest(10)]);
}

#[test]
fn how_loud_is_only_asked_while_songs_are_made_even() {
    let mut rig = Rig::named("sound", TALL);
    assert!(rig.has("set How loud"));
    rig.click("set Even loudness");
    assert_eq!(rig.asked(), [Command::Set(Setting::EvenLoudness(false))]);
    settings(&mut rig, |settings| settings.even_loudness = false);
    assert!(!rig.has("set How loud"));
}

/// Behind the curve the music is only looked at while somebody sees it.
#[test]
fn the_sound_is_measured_only_while_the_page_is_seen_and_plays() {
    let mut rig = Rig::named("sound", WIDE);
    let looks = |rig: &mut Rig| {
        let before = rig.engine.heard();
        rig.wait(1.0);
        rig.engine.heard() - before
    };
    // Thirty times a second and no more.
    let seen = looks(&mut rig);
    assert!((25..=35).contains(&seen), "{seen}");
    rig.engine.change(|now| {
        let mut player = (*now.player).clone();
        player.status = Status::Paused;
        now.player = player.into();
    });
    rig.wait(2.0);
    assert_eq!(looks(&mut rig), 0);
    assert_eq!(
        rig.runtime().next_wake(),
        None,
        "nothing goes on in a still page"
    );
}

/// Nor on a battery that is to be spared, as everywhere else where only the sound moves things.
#[test]
fn on_a_battery_that_is_to_be_spared_nothing_moves_behind_the_curve() {
    let mut rig = Rig::named("sound", WIDE);
    settings(&mut rig, |now| {
        now.apply(Setting::Desk(DeskChoice::SavePower(true)));
    });
    rig.engine.unplug(true);
    rig.wait(2.0);
    let before = rig.engine.heard();
    rig.wait(1.0);
    assert_eq!(rig.engine.heard(), before);
    assert_eq!(rig.runtime().next_wake(), None);
}

/// The places in the rail that are told to be where one is.
fn chosen_places(rig: &mut Rig) -> Vec<String> {
    let tree = rig.runtime().accessibility_tree();
    let nodes = tree.nodes.iter().map(|(_, node)| node);
    let chosen = nodes.filter(|node| node.is_selected() == Some(true));
    let names = chosen.filter_map(|node| node.author_id().map(ToOwned::to_owned));
    names.filter(|name| name.starts_with("rail ")).collect()
}

/// The page is found from where one would look for it.
#[test]
fn the_page_opens_from_settings_and_from_the_volume() {
    let mut rig = Rig::named("settings", TALL);
    rig.click("set Sound");
    rig.wait(0.5);
    assert!(rig.has("tone 0"));
    // It is a page of Settings, which are not what is found on coming back from elsewhere.
    assert_eq!(chosen_places(&mut rig), ["rail Settings"]);
    rig.click("rail Library");
    rig.click("rail Home");
    rig.wait(0.5);
    assert!(!rig.has("tone 0") && !rig.has("set Sound"));
    let mut rig = Rig::named("outputs", WIDE);
    rig.click("menu sound page");
    rig.wait(0.5);
    assert!(rig.has("tone 0"));
    // By a word that is on it and not on Settings.
    let mut rig = Rig::new(State::Playing, WIDE);
    let both = Mods {
        ctrl: true,
        shift: true,
        ..Mods::default()
    };
    rig.chord(Key::Command('p'), both);
    rig.wait(0.5);
    rig.typed("headphones like");
    rig.wait(0.5);
    rig.key(Key::Enter);
    rig.wait(0.5);
    assert!(rig.has("tone 0"));
}

#[test]
fn what_the_sound_is_stands_under_the_slider_if_that_is_asked_for() {
    const LINE: &str = "Opus, 141 kbps, 48 kHz";
    let mut rig = Rig::named("playing", WIDE);
    let id = rig.engine.now().player.track.as_ref().unwrap().id.clone();
    let question = Question::Details(id);
    assert!(!rig.has("page sound"));
    let answers = Arc::clone(&rig.engine.now().facts);
    rig.engine.change(|now| now.facts = Arc::default());
    rig.asked();
    settings(&mut rig, |settings| {
        settings.apply(Setting::Sound(Shape::Facts(true)));
    });
    assert_eq!(rig.asked(), [Command::Ask(question.clone())]);
    rig.wait(1.0);
    let before = rig.find("page shuffle").rect;
    rig.engine.change(|now| now.facts = answers);
    rig.wait(1.0);
    assert!(rig.says(LINE));
    // Nothing moves when the answer comes.
    assert_eq!(rig.find("page shuffle").rect, before);
    settings(&mut rig, |settings| {
        settings.apply(Setting::Sound(Shape::Room(sung_model::Room::Radio)));
    });
    assert!(rig.says(&format!("{LINE}, Old radio")));
    // It is not asked for once the page is closed.
    rig.asked();
    rig.key(Key::Escape);
    rig.wait(0.5);
    assert_eq!(rig.asked(), [Command::Unask(question)]);
}

/// Where another program makes the sound, the page says so, and lines that would do nothing are
/// grey.
#[test]
fn a_song_that_is_played_outside_is_left_alone_and_that_is_said() {
    let mut rig = Rig::named("sound-afar", TALL);
    assert!(rig.has("sound afar"));
    let before = rig.engine.heard();
    rig.wait(1.0);
    assert_eq!(rig.engine.heard(), before);
    let mut rig = Rig::new(State::Playing, TALL);
    assert!(!rig.has("sound afar"));
}

/// Whoever wants to sing finds that beside the words, and why not where it cannot be.
#[test]
fn the_menu_of_the_words_makes_the_singer_quieter() {
    let mut rig = Rig::named("lyrics-menu", TALL);
    rig.engine.change(|now| {
        let mut player = (*now.player).clone();
        player.mono = true;
        now.player = player.into();
    });
    rig.wait(0.2);
    assert!(rig.says("Not in mono") && !rig.offers("words singer"));
    let mut rig = Rig::named("lyrics-menu", TALL);
    assert!(rig.offers("words singer"));
    rig.click("words singer");
    assert_eq!(obey(&mut rig), [Shape::Singer(true)]);
}

/// Songs that are joined by ear overlap for as long as they ask for, so how long is no question.
#[test]
fn a_blend_by_ear_takes_the_place_of_the_crossfade() {
    let mut rig = Rig::named("settings", TALL);
    assert!(rig.offers("set Crossfade"));
    settings(&mut rig, |settings| {
        settings.apply(Setting::Sound(Shape::ByEar(true)));
    });
    assert!(rig.says("Songs are blended by ear") && !rig.offers("set Crossfade"));
}
