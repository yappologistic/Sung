//! The settings page: what a person changes there and what follows from it.

use rune::Key;
use sung_model::{Clearing, Command, DeskChoice, Find, Question, Setting, Settings, Shape, Staged};
use sung_testkit::{State, snapshot};

use crate::fake::Fake;
use crate::rig::{CTRL_SHIFT, NARROW, Rig, Screen, TALL, WIDE};

/// The value shown beside a slider: the words that begin at its right end.
fn shown(rig: &mut Rig, slider: &str) -> String {
    let [x, y, w, h] = rig.find(slider).rect;
    let mut words = rig.elements().into_iter().filter(|element| {
        let [left, top, _, high] = element.rect;
        let level = (top + high * 0.5 - y - h * 0.5).abs() < 2.0;
        level && left >= x + w - 1.0 && left < x + w + 60.0
    });
    words.find_map(|element| element.text).unwrap()
}

fn settings(rig: &mut Rig, with: impl FnOnce(&mut Settings)) {
    rig.engine.change(|now| {
        let mut settings = (*now.settings).clone();
        with(&mut settings);
        now.settings = settings.into();
    });
    rig.wait(0.1);
}

#[test]
fn arrow_keys_change_the_glass_by_five() {
    let mut rig = Rig::named("settings", WIDE);
    // A press in the middle is where the handle is already, so it asks for nothing.
    rig.click("set Liquid glass");
    assert_eq!(rig.asked(), []);
    while rig.focus().as_deref() != Some("set Liquid glass") {
        rig.key(Key::Tab);
    }
    for (key, percent) in [(Key::Right, 55), (Key::Right, 60), (Key::Left, 55)] {
        rig.key(key);
        // The engine has answered none of them yet.
        assert_eq!(rig.asked(), [Command::Set(Setting::Glass(percent))]);
        assert_eq!(shown(&mut rig, "set Liquid glass"), format!("{percent}%"));
    }
    // What the engine then says holds, whoever changed it.
    settings(&mut rig, |now| now.glass = 10);
    assert_eq!(shown(&mut rig, "set Liquid glass"), "10%");
}

#[test]
fn the_slider_is_off_while_the_glass_has_to_be_solid() {
    let mut rig = Rig::named("settings", WIDE);
    settings(&mut rig, |now| now.high_contrast = true);
    rig.click("set Liquid glass");
    rig.key(Key::Right);
    // The key goes past it to the song, as from anywhere else on the page.
    let asked = rig.asked();
    assert!(matches!(asked.as_slice(), [Command::Seek(_)]), "{asked:?}");
}

const TALL_NARROW: Screen = Screen::new(360.0, 7600.0);

#[test]
fn songs_overlap_for_as_long_as_the_slider_says_and_the_engine_is_told_once() {
    const NAME: &str = "set Crossfade";
    for screen in [TALL, TALL_NARROW] {
        let mut rig = Rig::named("settings", screen);
        assert_eq!(shown(&mut rig, NAME), "Off");
        let [x, y, w, h] = rig.find(NAME).rect;
        let y = y + h * 0.5;
        rig.runtime().pointer_down(x + 1.0, y);
        for part in 1..=5_u8 {
            rig.runtime().pointer_move(x + w * 0.1 * f32::from(part), y);
            rig.wait(0.05);
        }
        assert_eq!(shown(&mut rig, NAME), "6 s", "it follows the hand");
        assert_eq!(rig.asked(), [], "it is not chosen yet");
        rig.runtime().pointer_up(x + w * 0.5, y);
        rig.wait(0.05);
        assert_eq!(rig.asked(), [Command::Set(Setting::Crossfade(6))]);
        settings(&mut rig, |now| now.crossfade = 6);
        for _ in 0..80 {
            if rig.focus().as_deref() == Some(NAME) {
                break;
            }
            rig.key(Key::Tab);
        }
        for (key, seconds, words) in [
            (Key::Right, 7, "7 s"),
            (Key::End, 12, "12 s"),
            (Key::Home, 0, "Off"),
        ] {
            rig.key(key);
            assert_eq!(rig.asked(), [Command::Set(Setting::Crossfade(seconds))]);
            assert_eq!(shown(&mut rig, NAME), words);
        }
        // Whoever changes it.
        settings(&mut rig, |now| now.crossfade = 3);
        assert_eq!(shown(&mut rig, NAME), "3 s");
    }
}

#[test]
fn long_recordings_go_on_where_they_stopped_unless_told_not_to() {
    let mut rig = Rig::named("settings", TALL);
    rig.click("set Resume long recordings");
    settings(&mut rig, |now| now.resume_long = false);
    rig.click("set Resume long recordings");
    assert_eq!(
        rig.asked(),
        [false, true].map(|on| Command::Set(Setting::ResumeLong(on)))
    );
}

#[test]
fn private_listening_is_switched_and_seen_beside_the_song() {
    for (screen, state, on) in [
        (TALL, State::Playing, false),
        (TALL, State::Private, true),
        (NARROW, State::Playing, false),
        (NARROW, State::Private, true),
    ] {
        let mut rig = Rig::new(state, screen);
        assert_eq!(rig.has("private"), on, "in the bar");
        let label = rig.find("player song").label.unwrap();
        assert_eq!(label.ends_with(", private listening"), on, "{label}");
        rig.key(Key::Function(11));
        rig.wait(1.0);
        assert_eq!(rig.has("private"), on, "on the page");
    }
    for on in [false, true] {
        let mut rig = Rig::named("settings", TALL);
        rig.engine.change(|now| {
            let mut player = (*now.player).clone();
            player.private = on;
            now.player = player.into();
        });
        rig.wait(0.1);
        rig.click("set Private listening");
        assert_eq!(rig.asked(), [Command::Private(!on)]);
    }
}

/// What is on the disk is told while Settings is open, and thrown away only after a question.
#[test]
fn what_is_kept_is_cleared_after_a_question() {
    let screen = TALL;
    let mut rig = Rig::named("settings", screen);
    assert!(
        rig.engine
            .asked()
            .contains(&Command::Ask(Question::Storage))
    );
    assert!(rig.says("203 songs, 812 MB"));
    for (button, clearing) in [
        ("clear songs", Clearing::Songs),
        ("clear pictures", Clearing::Pictures),
        ("clear history", Clearing::History),
    ] {
        for (answer, asked) in [("cancel", vec![]), ("yes", vec![Command::Clear(clearing)])] {
            rig.asked();
            rig.click(button);
            rig.wait(0.5);
            rig.click(answer);
            rig.wait(0.5);
            assert_eq!(rig.asked(), asked, "{button} {answer}");
        }
    }
    rig.click("set Keep songs for playing offline/3");
    rig.wait(0.1);
    assert_eq!(rig.asked(), [Command::Set(Setting::KeptSongs(4_096))]);
}

/// With nothing there, there is nothing to clear.
#[test]
fn nothing_kept_is_nothing_to_clear() {
    let mut rig = Rig::named("settings", TALL);
    rig.engine.change(|now| {
        let mut library = (*now.library).clone();
        library.history = std::sync::Arc::new([]);
        now.library = library.into();
    });
    rig.wait(0.2);
    rig.click("clear history");
    rig.wait(0.5);
    assert!(!rig.has("dialog"));
}

/// Whatever comes to be the last line of the page, the player leaves it free.
#[test]
fn the_last_line_can_be_scrolled_clear_of_the_player() {
    for screen in [Screen::new(1200.0, 800.0), Screen::new(420.0, 760.0)] {
        let mut rig = Rig::named("settings", screen);
        for _ in 0..3 {
            rig.runtime()
                .wheel(screen.size.0 * 0.6, screen.size.1 * 0.4, -9000.0);
            rig.wait(0.5);
        }
        let last = rig.find("clear history").rect;
        let player = rig.find("player").rect;
        assert!(last[1] > 0.0, "{last:?}");
        assert!(last[1] + last[3] <= player[1], "{last:?} under {player:?}");
    }
}

/// What can be changed on the page now, from the top.
fn rows(rig: &mut Rig) -> Vec<String> {
    let mut keys = rig.keys();
    let begins = [
        "set ",
        "settings ",
        "clear ",
        "export ",
        "import ",
        "arrange ",
    ];
    keys.retain(|key| begins.iter().any(|begin| key.starts_with(begin)) && !key.contains('/'));
    keys.sort();
    keys.dedup();
    keys
}

/// Types into the field to find a setting, which the button at the top opens.
fn seek(rig: &mut Rig, words: &str) {
    rig.click("find setting");
    rig.wait(0.4);
    assert_eq!(rig.focus().as_deref(), Some("setting words"));
    rig.typed(words);
    rig.wait(0.1);
}

#[test]
fn a_setting_is_found_by_its_name_its_words_its_choices_and_its_group() {
    for screen in [WIDE, NARROW] {
        let mut rig = Rig::named("settings", screen);
        let all = rows(&mut rig);
        for (words, found) in [
            ("crossf", &["set Crossfade"][..]),
            // Written under "Fade out before sleep".
            ("last 30 seconds", &["set Fade out before sleep"]),
            ("data saver", &["set Quality"]),
            ("  MOTION ", &["set Reduce motion"]),
            (
                "lyrics",
                &[
                    "set Centre the lines",
                    "set Fade lines that are far",
                    "set Find lyrics online",
                    "set Hide lines that were sung",
                    "set Latin letters underneath",
                    "set Light on the sung line",
                    "set Light up word by word",
                    "set Lines follow one another",
                    "set Poster style",
                    "set Second voices underneath",
                    "set Space between lines",
                    "set Text size",
                    "set The sung word rises",
                    "set Times beside the pointer",
                ],
            ),
        ] {
            seek(&mut rig, words);
            assert_eq!(rows(&mut rig), found, "{words}");
            rig.key(Key::Escape);
            rig.wait(0.4);
            assert_eq!(rows(&mut rig), all, "after {words}");
            assert_eq!(rig.focus().as_deref(), Some("find setting"));
        }
    }
}

#[test]
fn a_search_that_finds_nothing_says_so_and_ends_with_the_page() {
    let mut rig = Rig::named("settings", WIDE);
    seek(&mut rig, "zither");
    assert_eq!(rows(&mut rig), [""; 0]);
    assert!(rig.says("No settings with these words"));
    let mut said = rig.elements();
    said.retain(|el| el.role == "status" && el.label.as_deref() == Some("No settings"));
    assert_eq!(said.len(), 1, "a screen reader hears it");
    // What the page is searched for is forgotten with it.
    rig.click("rail Home");
    rig.wait(0.8);
    rig.ctrl(Key::Command(','));
    rig.wait(0.8);
    assert!(!rig.has("setting words"));
    assert!(rig.has("set Crossfade"));
}

/// Ctrl with F finds on this page what it finds in the catalogue everywhere else.
#[test]
fn the_keys_find_a_setting_however_far_the_page_is_scrolled() {
    let mut rig = Rig::named("settings-storage", WIDE);
    rig.ctrl(Key::Command('f'));
    rig.wait(0.5);
    assert_eq!(rig.focus().as_deref(), Some("setting words"));
    let field = rig.find("setting words");
    assert!(field.visible[3] >= field.rect[3], "{:?}", field.visible);
    rig.typed("theme");
    assert_eq!(rows(&mut rig), ["set Theme"]);
    rig.click("set Theme/2");
    let dark = Command::Set(Setting::Appearance(sung_model::Appearance::Dark));
    assert!(rig.asked().contains(&dark));
    // Elsewhere it is the search it was.
    let mut rig = Rig::named("home", WIDE);
    rig.ctrl(Key::Command('f'));
    rig.wait(0.8);
    assert_eq!(rig.focus().as_deref(), Some("search"));
}

/// Every setting is among the quick actions by its name and leads to itself, and there is no name
/// among them that leads nowhere.
#[test]
fn quick_actions_lead_to_every_setting() {
    actions_lead_to_settings(State::Playing);
}

#[test]
fn quick_actions_lead_to_every_setting_with_a_server() {
    actions_lead_to_settings(State::Server);
}

fn actions_lead_to_settings(state: State) {
    let shift = CTRL_SHIFT;
    let mut rig = Rig::new(state, TALL);
    rig.ctrl(Key::Command(','));
    rig.wait(0.8);
    let mut on_page = rows(&mut rig);
    on_page.retain(|key| key.starts_with("set "));
    let mut named = std::collections::BTreeSet::new();
    // There is one of these in every name.
    for letter in ["a", "e", "i", "o", "u"] {
        rig.chord(Key::Command('p'), shift);
        rig.wait(0.4);
        rig.typed(letter);
        let keys = rig.keys().into_iter();
        named.extend(keys.filter_map(|key| key.strip_prefix("act ").map(str::to_owned)));
        rig.key(Key::Escape);
        rig.wait(0.4);
    }
    named.retain(|key| key.starts_with("set "));
    assert!(named.len() > 30, "{named:?}");
    for key in on_page {
        assert!(named.contains(&key), "{key} is not among the actions");
    }
    for key in named {
        let name = &key["set ".len()..];
        seek(&mut rig, name);
        assert!(rig.says(name), "{name} is not on the page");
        rig.key(Key::Escape);
        rig.wait(0.4);
    }
    rig.click("rail Home");
    rig.wait(0.8);
    rig.chord(Key::Command('p'), shift);
    rig.wait(0.4);
    rig.typed("even loud");
    rig.key(Key::Enter);
    rig.wait(0.8);
    assert_eq!(rows(&mut rig), ["set Even loudness"]);
}

/// What the desktop asks for holds, and the row says that it is the desktop.
#[test]
fn what_the_desktop_decides_is_said_and_cannot_be_changed() {
    let mut rig = Rig::named("settings", TALL);
    let said = "The system asks for this";
    assert!(!rig.says(said));
    for name in ["set High contrast", "set Reduce motion"] {
        if name == "set High contrast" {
            rig.runtime().set_system_increased_contrast(true);
        } else {
            rig.runtime().set_system_increased_contrast(false);
            rig.runtime().set_system_reduced_motion(true);
        }
        rig.wait(0.2);
        let row = rig.find(name);
        assert_eq!(rig.is_on(name), Some(true), "{name}");
        assert!(row.disabled, "{name}");
        assert!(rig.says(said), "{name}");
        rig.asked();
        rig.click(name);
        assert_eq!(rig.asked(), []);
    }
    rig.runtime().set_system_reduced_motion(false);
    rig.runtime().set_system_reduced_transparency(true);
    rig.wait(0.2);
    assert!(!rig.says(said));
    assert!(rig.find("set Liquid glass").disabled);
    assert!(rig.says("Solid, as the system asks"));
    rig.runtime().set_system_reduced_transparency(false);
    settings(&mut rig, |now| now.high_contrast = true);
    assert!(rig.says("Solid while the contrast is high"));
}

/// Every switch of the page: it is told as it is, a press asks for the other, and it turns once
/// that holds.
#[test]
fn every_switch_asks_for_its_setting_and_shows_it() {
    type Make = fn(bool) -> Setting;
    let switches: [(&str, Make); 40] = [
        ("Compact rows", Setting::Compact),
        ("High contrast", Setting::HighContrast),
        ("Bold text", |on| Setting::Stage(Staged::BoldText(on))),
        ("Always show the focus", |on| {
            Setting::Stage(Staged::FocusRing(on))
        }),
        ("Glow behind the cover", |on| {
            Setting::Stage(Staged::Glow(on))
        }),
        ("Wave follows the music", |on| {
            Setting::Stage(Staged::LivelyWave(on))
        }),
        ("Open filling the screen", |on| {
            Setting::Stage(Staged::Fill(on))
        }),
        ("Songs fly to their place", |on| {
            Setting::Stage(Staged::Flights(on))
        }),
        ("Reduce motion", Setting::ReduceMotion),
        ("Moving cover in the mini player", |on| {
            Setting::Stage(Staged::MiniMoves(on))
        }),
        ("Moving covers", Setting::MovingCovers),
        ("Album covers for music videos", Setting::AlbumCovers),
        ("Even loudness", Setting::EvenLoudness),
        ("Blend by ear", |on| Setting::Sound(Shape::ByEar(on))),
        ("Keep playing", Setting::Autoplay),
        ("Fade out before sleep", Setting::SleepFade),
        (
            "Pause when the output disconnects",
            Setting::PauseOnDisconnect,
        ),
        ("Resume long recordings", Setting::ResumeLong),
        ("Announce songs", Setting::Notifications),
        ("Find lyrics online", Setting::OnlineLyrics),
        ("Hide lines that were sung", Setting::LyricsHideSung),
        ("Poster style", Setting::LyricsPoster),
        ("Keep playing when the window is closed", |on| {
            Setting::Desk(DeskChoice::Background(on))
        }),
        ("Ask before closing while music plays", |on| {
            Setting::Desk(DeskChoice::AskClosing(on))
        }),
        ("Keep the computer awake while playing", |on| {
            Setting::Desk(DeskChoice::Awake(on))
        }),
        ("Save power on battery", |on| {
            Setting::Desk(DeskChoice::SavePower(on))
        }),
        ("Export settings with the library", |on| {
            Setting::Desk(DeskChoice::BareExport(!on))
        }),
        ("Give songs stars", |on| {
            Setting::Desk(DeskChoice::Stars(on))
        }),
        ("Mark explicit songs", |on| {
            Setting::Desk(DeskChoice::MarkExplicit(on))
        }),
        ("Light up word by word", |on| {
            Setting::Finds(Find::ByWord(on))
        }),
        ("Centre the lines", |on| Setting::Finds(Find::Centred(on))),
        ("Fade lines that are far", |on| {
            Setting::Finds(Find::Fade(on))
        }),
        ("Times beside the pointer", |on| {
            Setting::Finds(Find::Times(on))
        }),
        ("Latin letters underneath", |on| {
            Setting::Finds(Find::Latin(on))
        }),
        ("Second voices underneath", |on| {
            Setting::Finds(Find::Voices(on))
        }),
        ("Lines follow one another", |on| {
            Setting::Finds(Find::Follow(on))
        }),
        ("Light on the sung line", |on| {
            Setting::Finds(Find::Light(on))
        }),
        ("The sung word rises", |on| Setting::Finds(Find::Rise(on))),
        ("Lift covers under the pointer", |on| {
            Setting::Finds(Find::Lift(on))
        }),
        // It is no setting that is kept: a new start is not private.
        ("Private listening", Setting::Welcomed),
    ];
    let mut rig = Rig::new(State::Playing, TALL);
    rig.ctrl(Key::Command(','));
    rig.wait(0.8);
    let on_page = rig.elements();
    let on_page = on_page.iter().filter(|el| el.role == "switch").count();
    assert_eq!(on_page, switches.len(), "a switch is not in this test");
    for (title, make) in switches {
        let key = format!("set {title}");
        let was = rig.is_on(&key).unwrap_or_else(|| panic!("{title}"));
        rig.asked();
        rig.click(&key);
        let asked = rig.asked();
        if title == "Private listening" {
            assert_eq!(asked, [Command::Private(!was)]);
            continue;
        }
        assert_eq!(asked, [Command::Set(make(!was))], "{title}");
        for on in [!was, was] {
            settings(&mut rig, |now| now.apply(make(on)));
            assert_eq!(rig.is_on(&key), Some(on), "{title}");
        }
    }
}

/// The switch for Discord is there only when the program was started with a Discord application.
#[test]
fn discord_is_offered_only_when_an_application_was_given() {
    let mut bare = Rig::over(Fake::new(snapshot(State::Playing)), TALL);
    bare.ctrl(Key::Command(','));
    bare.wait(0.8);
    assert!(!bare.has("set Show the song on Discord"));

    let engine = Fake::new(snapshot(State::Playing));
    engine.shows_discord(true);
    let mut rig = Rig::over(engine, TALL);
    rig.ctrl(Key::Command(','));
    rig.wait(0.8);
    let key = "set Show the song on Discord";
    assert_eq!(rig.is_on(key), Some(false));
    rig.click(key);
    assert_eq!(
        rig.asked(),
        [Command::Set(Setting::Desk(DeskChoice::Discord(true)))]
    );
    settings(&mut rig, |now| now.desk.discord = true);
    assert_eq!(rig.is_on(key), Some(true));
    seek(&mut rig, "discord");
    assert_eq!(rows(&mut rig), [key]);
}

/// Which section the list beside the page marks.
fn read(rig: &mut Rig) -> Vec<String> {
    let tree = rig.runtime().accessibility_tree();
    let nodes = tree.nodes.iter().map(|(_, node)| node);
    let marked = nodes.filter(|node| node.is_selected() == Some(true));
    let names = marked.filter_map(|node| node.author_id()?.strip_prefix("section "));
    names.map(str::to_owned).collect()
}

const SECTIONS: [&str; 8] = [
    "Appearance",
    "Home",
    "Playback",
    "Lyrics",
    "Sources",
    "Library",
    "Desktop",
    "Storage",
];

/// A group that is new on the page and not in the list could not be reached from there.
#[test]
fn every_group_of_the_page_is_in_the_list_of_sections() {
    for state in [State::Playing, State::Server, State::Private] {
        let mut rig = Rig::new(state, TALL);
        rig.ctrl(Key::Command(','));
        rig.wait(0.8);
        let heads = rig.elements().into_iter().filter(|el| el.role == "heading");
        let mut heads: Vec<(f32, String)> = heads
            .filter_map(|el| Some((el.rect[1], el.text?)))
            .filter(|(_, words)| words != "Settings")
            .collect();
        heads.sort_by(|a, b| a.0.total_cmp(&b.0));
        let heads: Vec<String> = heads.into_iter().map(|(_, words)| words).collect();
        assert_eq!(heads, SECTIONS);
    }
}

/// Any of them can be reached from any other, and it is the one that is marked then.
#[test]
fn the_list_of_sections_leads_to_each_and_marks_it() {
    for screen in [
        WIDE,
        Screen::new(1000.0, 560.0),
        Screen::new(1800.0, 1400.0),
    ] {
        let mut rig = Rig::named("settings", screen);
        assert_eq!(read(&mut rig), ["Appearance"]);
        for name in SECTIONS.into_iter().rev().chain(SECTIONS) {
            rig.click(&format!("section {name}"));
            rig.rest(1.5);
            assert_eq!(read(&mut rig), [name], "{screen:?}");
            let [_, top, _, _] = rig.find(name).rect;
            let [_, list, _, _] = rig.find("sections").rect;
            assert!((top - list).abs() < 2.0, "{name} at {top}, not {list}");
        }
    }
}

#[test]
fn the_section_that_is_marked_follows_the_wheel() {
    let mut rig = Rig::named("settings", WIDE);
    let mut seen = read(&mut rig);
    for _ in 0..100 {
        if seen.len() == SECTIONS.len() {
            break;
        }
        rig.runtime().wheel(700.0, 300.0, -120.0);
        rig.rest(0.6);
        let now = read(&mut rig);
        if seen.last() != now.last() {
            seen.extend(now);
        }
    }
    assert_eq!(seen, SECTIONS);
}

/// The list has room beside the page or is not there, and never lies on it.
#[test]
fn the_sections_stand_beside_the_page_or_not_at_all() {
    let mut with = 0;
    for width in (360_u16..1900).step_by(70) {
        let mut rig = Rig::named("settings", Screen::new(f32::from(width), 800.0));
        let [x, _, wide, _] = rig.find("Appearance").rect;
        assert!(x >= 0.0 && x + wide <= f32::from(width), "{width}");
        if rig.has("sections") {
            with += 1;
            let [left, _, list, _] = rig.find("sections").rect;
            assert!(
                left + list <= x,
                "{width}: the list ends at {}",
                left + list
            );
        }
        for i in 0..3 {
            let [left, _, card, _] = rig.find(&format!("set Theme/{i}")).rect;
            assert!(card >= 48.0 && left >= x, "{width}: {card}");
            assert!(left + card <= x + wide, "{width}: a theme is cut");
        }
    }
    assert!((5..20).contains(&with), "{with}");
}
