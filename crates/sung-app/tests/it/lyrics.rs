//! The words of a song: one's own, their timing, finding a line, and how they look.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rune::{FileDialogKind, Key, WheelEvent};
use sung_model::{
    Clock, Command, Loadable, Lyrics, LyricsSource, Problem, Setting, Settings, Status, Track,
};
use sung_testkit::State;

use crate::rig::{FRAME, NARROW, Rig, Screen, TALL, WIDE};
use crate::scenes::{SCENES, Scene};

/// The words beside the page, with these settings.
fn with(screen: Screen, set: fn(&mut Settings)) -> Rig {
    let scene = SCENES.iter().find(|scene| scene.name == "lyrics").unwrap();
    Rig::scene(&Scene { set, ..*scene }, screen)
}

/// The song that plays.
fn track(rig: &Rig) -> Arc<Track> {
    let mut track = None;
    rig.engine.change(|now| track.clone_from(&now.player.track));
    track.unwrap()
}

pub(crate) fn words(rig: &Rig, with: impl FnOnce(&mut Lyrics)) {
    rig.engine.change(|now| {
        let Loadable::Ready(Some(words)) = &*now.lyrics else {
            panic!("no words");
        };
        let mut words = words.clone();
        with(&mut words);
        now.lyrics = Loadable::Ready(Some(words)).into();
    });
}

/// Puts the song at a place where it stays, or goes on from at this rate.
pub(crate) fn at(rig: &mut Rig, seconds: f64, rate: f32) {
    rig.engine.change(|now| {
        let mut player = (*now.player).clone();
        player.clock = Clock {
            at: Duration::from_secs_f64(seconds),
            taken: Instant::now(),
            rate,
        };
        player.status = if rate > 0.0 {
            Status::Playing
        } else {
            Status::Paused
        };
        now.player = player.into();
    });
    rig.wait(FRAME);
}

/// Leaves nothing else to wake for: pictures and letters are there, in a song of an hour the handle hardly moves, and these lines
/// do not begin with a second of the clock but 300 ms later.
fn unsteady(rig: &mut Rig) {
    at(rig, 85.0, 0.0);
    for _ in 0..200 {
        rig.wait(0.1);
        if rig.runtime().next_wake().is_none() {
            break;
        }
        std::thread::park_timeout(Duration::from_millis(10));
    }
    assert_eq!(rig.runtime().next_wake(), None);
    rig.engine.change(|now| {
        let mut player = (*now.player).clone();
        let mut track = (**player.track.as_ref().unwrap()).clone();
        track.duration = Some(Duration::from_secs(3600));
        player.track = Some(track.into());
        now.player = player.into();
    });
    words(rig, |words| {
        let later = |line: &sung_model::LyricLine| sung_model::LyricLine {
            start: line.start.map(|start| start + Duration::from_millis(300)),
            ..line.clone()
        };
        words.lines = words.lines.iter().map(later).collect();
    });
}

/// Opens what can be done with the words, from the pane.
fn menu(rig: &mut Rig) {
    rig.click("lyrics more");
    rig.wait(0.6);
}

/// Gives the file that the desktop's dialog asks for.
fn give(rig: &mut Rig, file: &str) {
    let asked = rig.runtime().file_dialog().map(|(kind, _)| kind);
    assert_eq!(asked, Some(FileDialogKind::Open));
    let file = Some(PathBuf::from(file));
    rig.runtime().resolve_file_dialog(file).unwrap();
    rig.wait(0.1);
}

/// What a line of the menu is called.
fn label(rig: &mut Rig, line: &str) -> String {
    rig.find(line).label.unwrap_or_default()
}

#[test]
fn a_song_takes_its_words_from_a_file_and_gives_them_back() {
    let mut rig = Rig::named("lyrics", WIDE);
    let track = track(&rig);
    let used = Command::UseLyrics {
        track: Arc::clone(&track),
        file: PathBuf::from("/music/words.lrc"),
    };
    menu(&mut rig);
    assert!(!rig.has("words original"), "they are the original");
    assert!(!rig.has("words again"), "there are some");
    rig.click("words file");
    rig.wait(0.1);
    give(&mut rig, "/music/words.lrc");
    assert_eq!(rig.asked(), std::slice::from_ref(&used));
    // Words that were only moved can go back as well.
    for (source, shift) in [(LyricsSource::File, 0), (LyricsSource::Lrclib, -200)] {
        words(&rig, |words| (words.source, words.shift) = (source, shift));
        rig.wait(0.5);
        menu(&mut rig);
        rig.click("words original");
        assert_eq!(rig.asked(), [Command::ForgetLyrics(track.id.clone())]);
        rig.wait(0.5);
    }
    // Without any there is a page that says so, with both ways on it and in the menu.
    for none in [Loadable::Ready(None), Loadable::Failed(Problem::Offline)] {
        rig.engine.change(|now| now.lyrics = none.into());
        rig.wait(0.5);
        rig.click("lyrics again");
        assert_eq!(rig.asked(), [Command::RetryLyrics]);
        rig.click("lyrics file");
        rig.wait(0.1);
        give(&mut rig, "/music/words.lrc");
        assert_eq!(rig.asked(), std::slice::from_ref(&used));
        menu(&mut rig);
        assert!(!rig.has("words find") && !rig.has("words timing"));
        rig.click("words again");
        assert_eq!(rig.asked(), [Command::RetryLyrics]);
        rig.wait(0.5);
    }
}

#[test]
fn words_are_moved_in_time_by_ear() {
    for (screen, name) in [(WIDE, "lyrics-timing"), (NARROW, "lyrics-timing")] {
        let mut rig = Rig::named(name, screen);
        let id = track(&rig).id.clone();
        assert!(rig.says("1.5 s later"));
        rig.key(Key::Right);
        assert_eq!(rig.asked(), [Command::ShiftLyrics(id.clone(), 1_600)]);
        assert!(
            rig.says("1.6 s later"),
            "it shows before the engine says so"
        );
        words(&rig, |words| words.shift = 1_600);
        rig.key(Key::Home);
        assert_eq!(rig.asked(), [Command::ShiftLyrics(id.clone(), -10_000)]);
        words(&rig, |words| words.shift = -10_000);
        rig.wait(0.1);
        assert!(rig.says("10 s earlier"));
        rig.click("reset");
        assert_eq!(rig.asked(), [Command::ShiftLyrics(id, 0)]);
        // The words of another song are not to be moved by a hand that is on this one.
        rig.engine.change(|now| {
            let mut player = (*now.player).clone();
            let other = Track {
                id: sung_testkit::track(20).id.clone(),
                ..(**player.track.as_ref().unwrap()).clone()
            };
            player.track = Some(other.into());
            now.player = player.into();
        });
        rig.wait(0.5);
        assert!(!rig.has("dialog"));
    }
}

#[test]
fn words_without_times_cannot_be_moved() {
    let mut rig = Rig::named("lyrics-plain", WIDE);
    menu(&mut rig);
    assert!(rig.find("words timing").disabled);
    assert!(!label(&mut rig, "words timing").contains("later"));
}

#[test]
fn a_line_is_found_and_played_from() {
    let mut rig = Rig::named("lyrics", WIDE);
    menu(&mut rig);
    rig.click("words find");
    rig.wait(0.5);
    // All of them, without the pauses.
    let listed = |rig: &mut Rig| -> Vec<String> {
        let mut keys = rig.keys();
        keys.retain(|key| key.starts_with("found ") && !key.contains(['/', 'l']));
        keys
    };
    rig.wait(1.0);
    assert!(listed(&mut rig).len() > 4);
    assert!(!rig.has("found 4"), "nothing is sung there");
    let high = rig.find("dialog").rect;
    rig.typed("RADIO");
    let found = ["found 7", "found 18", "found 24", "found 25"];
    assert_eq!(listed(&mut rig), found);
    rig.typed("xyz");
    assert_eq!(listed(&mut rig), [""; 0]);
    assert!(rig.says("No line has these words"));
    rig.wait(1.0);
    assert_eq!(rig.find("dialog").rect, high, "the field moves away");
    rig.key(Key::Enter);
    assert_eq!(rig.asked(), [], "there is nothing to go to");
    for _ in 0..3 {
        rig.key(Key::Backspace);
    }
    rig.asked();
    rig.key(Key::Enter);
    // Lines are nine seconds apart and begin at twelve.
    assert_eq!(rig.asked(), [Command::Seek(Duration::from_secs(75))]);
    rig.wait(0.5);
    assert!(!rig.has("dialog"));
}

#[test]
fn a_line_without_a_time_is_shown() {
    let mut rig = Rig::new(State::PlainLyrics, WIDE);
    let (x, y) = rig.place("player");
    rig.runtime().secondary_down(x, y);
    rig.runtime().secondary_up(x, y);
    rig.wait(0.6);
    // The words are not in sight yet.
    rig.runtime().wheel(x, y - 100.0, -600.0);
    rig.wait(0.5);
    rig.click("menu lyrics");
    rig.wait(0.6);
    rig.click("words find");
    rig.wait(0.5);
    rig.typed("until the morning");
    rig.click("found 23");
    rig.wait(1.0);
    assert_eq!(rig.asked(), []);
    rig.place("lyric 23");
}

#[test]
fn words_are_as_large_as_the_slider_says() {
    const NAME: &str = "set Text size";
    let tall = TALL;
    let mut rig = Rig::named("settings", tall);
    assert!(rig.says("100%"));
    let [x, y, w, h] = rig.find(NAME).rect;
    let y = y + h * 0.5;
    rig.runtime().pointer_down(x + w * 0.4, y);
    for part in 1..=5_u8 {
        rig.runtime()
            .pointer_move(x + w * (0.4 + 0.12 * f32::from(part)), y);
        rig.wait(0.05);
    }
    assert_eq!(rig.asked(), [], "it is not chosen yet");
    rig.runtime().pointer_up(x + w, y);
    rig.wait(0.05);
    assert_eq!(rig.asked(), [Command::Set(Setting::LyricsSize(32))]);
    let height = |set: fn(&mut Settings), full: bool| {
        let mut rig = with(WIDE, set);
        if full {
            rig.key(Key::Function(11));
            rig.wait(1.0);
        }
        let place = if full { "page lyric 24/" } else { "lyric 24/" };
        let mut all = rig.elements();
        all.retain(|el| el.path.contains(place) && el.text.is_some());
        all[0].rect[3]
    };
    for (full, usual, large) in [(false, 28.0, 36.0), (true, 36.0, 46.0)] {
        let is = (
            height(|_| {}, full),
            height(|now| now.lyrics_size = 32, full),
        );
        assert_eq!(is, (usual, large), "full {full}");
    }
}

#[test]
fn lines_that_were_sung_go_and_come_back_for_who_reads() {
    let mut rig = with(WIDE, |now| now.lyrics_hide_sung = true);
    at(&mut rig, 85.0, 0.0);
    rig.wait(1.0);
    let mut plain = with(WIDE, |_| {});
    at(&mut plain, 85.0, 0.0);
    plain.wait(1.0);
    // The song is in the ninth line.
    for (line, there) in [("lyric 6", false), ("lyric 7", false), ("lyric 8", true)] {
        let (el, usual) = (rig.find(line), plain.find(line));
        assert_eq!(el.focusable, there, "{line}");
        assert_eq!(el.opacity > 0.99, there, "{line}");
        assert!(there || el.opacity < 0.01, "{line}");
        assert_eq!(el.rect, usual.rect, "{line} is not where it was");
    }
    let (x, y) = rig.place("lyric 8");
    let mut event = WheelEvent::default();
    (event.x, event.y, event.dy) = (x, y, 60.0);
    rig.runtime().pointer_move(x, y);
    rig.runtime().wheel_event(event);
    rig.wait(0.5);
    assert!(rig.find("lyric 7").opacity > 0.99 && rig.offers("lyric 7"));
    // What else wakes after a turn of the wheel is over by then.
    rig.wait(1.5);
    let wake = rig.runtime().next_wake();
    assert!(
        wake.is_some_and(|wake| wake > Duration::from_secs(1) && wake < Duration::from_secs(4)),
        "nothing would hide them again: {wake:?}"
    );
    std::thread::park_timeout(Duration::from_secs(4));
    rig.wait(5.0);
    assert!(rig.find("lyric 7").opacity < 0.01);
    assert_eq!(rig.runtime().next_wake(), None);
}

/// How much of a line is in sight.
fn in_sight(rig: &mut Rig, line: &str) -> f32 {
    let line = rig.find(line);
    line.visible[3] / line.rect[3]
}

#[test]
fn the_line_the_keyboard_is_on_stays_in_sight() {
    for (full, page) in [(false, ""), (true, "page ")] {
        let scene = if full {
            "lyrics-by-word-full"
        } else {
            "lyrics-by-word"
        };
        let mut rig = Rig::named(scene, WIDE);
        let line = |at: usize| format!("{page}lyric {at}");
        let go = |rig: &mut Rig, to: usize| {
            let mut start = None;
            words(rig, |words| start = words.lines[to].start);
            at(rig, start.unwrap().as_secs_f64() + 0.1, 0.0);
            rig.wait(1.5);
        };
        go(&mut rig, 1);
        for _ in 0..80 {
            if rig.focus() == Some(line(0)) {
                break;
            }
            rig.key(Key::Tab);
        }
        assert_eq!(rig.focus(), Some(line(0)), "{scene}");
        rig.wait(0.5);
        let was = rig.find(&line(0)).rect;
        go(&mut rig, 9);
        assert_eq!(rig.find(&line(0)).rect, was, "{scene}");
        assert!(in_sight(&mut rig, &line(0)) > 0.99, "{scene}");
        // Who plays from it hears the music there and goes along with it.
        rig.key(Key::Enter);
        go(&mut rig, 0);
        go(&mut rig, 9);
        assert_eq!(rig.focus(), Some(line(0)), "{scene}");
        assert!(in_sight(&mut rig, &line(9)) > 0.99, "{scene}");
        assert!(in_sight(&mut rig, &line(0)) < 0.01, "{scene}");
        // The next line they go to is theirs again.
        rig.key(Key::Down);
        rig.wait(0.5);
        let on = rig.focus().unwrap();
        assert_ne!(on, line(0), "{scene}");
        go(&mut rig, 1);
        assert!(in_sight(&mut rig, &on) > 0.99, "{scene}: {on}");
    }
}

#[test]
fn a_long_pause_is_counted_down() {
    let mut rig = Rig::named("lyrics", WIDE);
    for (seconds, says, silent) in [
        // Before the first words, in the fifth line, which is a pause, and while something is sung.
        (3.0, Some("9"), true),
        (50.5, Some("7"), true),
        (56.0, Some("1"), true),
        (85.0, None, false),
    ] {
        at(&mut rig, seconds, 0.0);
        rig.wait(0.5);
        if let Some(says) = says {
            assert!(rig.says(says), "{seconds}");
        }
        let numbers = rig.elements();
        let counts = numbers.iter().filter(|el| {
            let words = el.text.as_deref().unwrap_or_default();
            el.path.contains("side") && words.parse::<u8>().is_ok()
        });
        assert_eq!(counts.count(), usize::from(silent), "{seconds}");
        // That pause has a line of its own.
        assert!(!rig.has("lyric 4 pause") && !rig.has("lyric 3 pause"));
    }
    // It goes on by itself, and nothing moves when it does. The next words come at 57.3.
    unsteady(&mut rig);
    at(&mut rig, 50.0, 0.0);
    rig.wait(1.5);
    assert!(rig.says("8"));
    let line = rig.find("lyric 5").rect;
    at(&mut rig, 50.0, 1.0);
    let wake = rig.runtime().next_wake().unwrap();
    assert!(wake <= Duration::from_millis(320), "{wake:?}");
    std::thread::park_timeout(Duration::from_millis(350));
    rig.wait(0.5);
    assert!(rig.says("7"));
    assert_eq!(rig.find("lyric 5").rect, line);
}

/// Words that say when a line ends may leave a pause without a line of its own.
#[test]
fn a_pause_that_is_not_written_down_has_its_place() {
    let mut rig = Rig::named("lyrics", WIDE);
    words(&rig, |words| {
        words.lines = words
            .lines
            .iter()
            .filter(|line| !line.text.is_empty())
            .cloned()
            .collect();
    });
    // The fourth line ends at 47, the next begins at 57.
    at(&mut rig, 46.0, 0.0);
    rig.wait(1.0);
    let place = rig.find("lyric 3 pause").rect;
    assert!(!rig.has("lyric 2 pause"), "a second is a breath");
    let next = rig.find("lyric 4").rect;
    at(&mut rig, 49.5, 0.0);
    rig.wait(1.0);
    assert!(rig.says("8"));
    assert_eq!(rig.find("lyric 3 pause").rect, place);
    assert_eq!(rig.find("lyric 4").rect, next);
}

/// A song at twice the speed is twice as soon at the next line.
#[test]
fn lines_come_in_time_at_every_speed() {
    let mut rig = Rig::named("lyrics", WIDE);
    // The light that runs through them has times of its own.
    rig.engine.change(|now| {
        let looks = &mut Arc::make_mut(&mut now.settings).finds.looks;
        looks.light_up = sung_model::LightUp::Lines;
    });
    rig.wait(1.0);
    unsteady(&mut rig);
    for (rate, line, second) in [(1.0, 200, 900), (2.0, 100, 450)] {
        for (at_second, wait) in [(93.1, line), (95.1, second)] {
            at(&mut rig, at_second, rate);
            let wake = rig.runtime().next_wake().unwrap();
            let most = Duration::from_millis(wait + 20);
            assert!(wake <= most, "{rate} at {at_second}: {wake:?}");
            // Half of it may have gone by on a slow machine, but nothing else wakes.
            assert!(wake * 2 > most, "{rate} at {at_second}: {wake:?}");
        }
    }
}

#[test]
fn a_poster_gives_each_word_a_look_of_its_own() {
    let poster = |now: &mut Settings| now.lyrics_poster = true;
    let mut rig = with(WIDE, poster);
    at(&mut rig, 85.0, 0.0);
    rig.wait(1.0);
    let said = rig.find("lyric 8").label;
    assert_eq!(said.as_deref(), Some("Say my name between the stations"));
    let widths = |rig: &mut Rig, line: &str| -> Vec<(String, f32)> {
        let inside = format!("{line}/");
        let mut all = rig.elements();
        all.retain(|el| el.path.contains(&inside) && el.text.is_some());
        let word = |el: rune::ElementInfo| (el.text.unwrap_or_default(), el.rect[2]);
        all.into_iter().map(word).collect()
    };
    let words = widths(&mut rig, "lyric 8");
    let read: Vec<&str> = words.iter().map(|(word, _)| &**word).collect();
    assert_eq!(read.join(" "), "Say my name between the stations");
    // Two lines with the same words are set alike, and one word is not as wide everywhere.
    assert_eq!(widths(&mut rig, "lyric 5"), widths(&mut rig, "lyric 16"));
    let the = |line: &str, rig: &mut Rig| {
        let words = widths(rig, line);
        words.into_iter().find(|(word, _)| word == "the").unwrap().1
    };
    let widest = ["lyric 2", "lyric 5", "lyric 8", "lyric 9"].map(|line| the(line, &mut rig));
    let (least, most) = widest
        .iter()
        .fold((f32::MAX, 0.0_f32), |(a, b), w| (a.min(*w), b.max(*w)));
    assert!(most > least * 1.2, "{widest:?}");
    // The song goes on and no line moves by its look.
    let gap = |rig: &mut Rig| rig.find("lyric 9").rect[1] - rig.find("lyric 7").rect[1];
    let before = gap(&mut rig);
    at(&mut rig, 95.0, 0.0);
    rig.wait(1.0);
    assert!((gap(&mut rig) - before).abs() < 0.1);
}
