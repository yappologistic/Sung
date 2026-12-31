//! Words that light up one after another, how lines look, marked lines, and the other words there
//! are for a song.

use std::time::Duration;

use rune::{Key, Mods};
use sung_model::{Command, Fact, Find, LightUp, LineSpace, Loadable, Question, Setting, Settings};
use sung_testkit::State;

use crate::lyrics::at;
use crate::rig::{FRAME, NARROW, Rig, TALL, WIDE};
use crate::scenes::{SCENES, Scene};

/// A scene with these settings.
fn with(name: &str, set: fn(&mut Settings)) -> Rig {
    let scene = SCENES.iter().find(|scene| scene.name == name).unwrap();
    Rig::scene(&Scene { set, ..*scene }, WIDE)
}

/// The inks of the words of a poster's line.
fn inks(rig: &mut Rig, line: &str) -> Vec<rune::Color> {
    let inside = format!("{line}/");
    let mut all = rig.elements();
    all.retain(|el| el.path.contains(&inside) && el.text.is_some());
    all.into_iter().filter_map(|el| el.text_color).collect()
}

/// How many lines are marked.
fn marked(rig: &mut Rig) -> usize {
    let fill = rig.runtime().state.theme().secondary_container;
    let mut all = rig.elements();
    all.retain(|el| el.role == "listitem" && el.fill == fill);
    all.len()
}

#[test]
fn the_words_of_a_poster_light_up_in_turn() {
    let mut rig = with("lyrics-by-word", |now| now.lyrics_poster = true);
    // "Say my name between the stations" begins at 84 s, a word every 600 ms.
    for (seconds, lit) in [(84.1, 1), (84.7, 2), (86.0, 4), (87.5, 6), (91.0, 6)] {
        at(&mut rig, seconds, 0.0);
        rig.wait(1.0);
        let inks = inks(&mut rig, "lyric 8");
        assert_eq!(inks.len(), 6);
        let is = inks.iter().take_while(|ink| **ink == inks[0]).count();
        assert_eq!(is, lit, "at {seconds}");
        assert!(inks[lit..].iter().all(|ink| *ink != inks[0]));
    }
    // Whoever does not want that sees whole lines.
    let mut rig = with("lyrics-by-word", |now| {
        now.lyrics_poster = true;
        now.finds.looks.light_up = LightUp::Lines;
    });
    at(&mut rig, 84.1, 0.0);
    rig.wait(1.0);
    let inks = inks(&mut rig, "lyric 8");
    assert!(inks.iter().all(|ink| *ink == inks[0]));
}

/// The window wakes for the next word, and not at all for one that nobody wants lit.
#[test]
fn a_word_comes_in_time() {
    let mut rig = with("lyrics-by-word", |_| {});
    at(&mut rig, 84.1, 0.0);
    rig.wait(1.5);
    at(&mut rig, 84.1, 1.0);
    let wake = rig.runtime().next_wake().unwrap();
    assert!(wake <= Duration::from_millis(520), "{wake:?}");
    // The clock of the bar wakes it as well, so the next line is asked and not the time.
    let mut rig = with("lyrics", |_| {});
    at(&mut rig, 84.1, 0.0);
    rig.wait(1.5);
    let line = rig.find("lyric 8").rect;
    at(&mut rig, 84.7, 0.0);
    rig.wait(0.5);
    assert_eq!(rig.find("lyric 8").rect, line);
}

#[test]
fn lines_far_from_the_song_are_fainter_until_somebody_reads() {
    let fade = |now: &mut Settings| now.finds.looks.fade = true;
    let mut rig = with("lyrics", fade);
    at(&mut rig, 85.0, 0.0);
    rig.wait(1.0);
    let seen = [8, 7, 9, 6, 5, 11].map(|line| faintest(&mut rig, line));
    let [now, before, after, two, three, far] = seen;
    assert!(now > 0.99 && before > 0.99 && after > 0.99, "{seen:?}");
    assert!(
        two < 0.97 && three < two && far <= three && far > 0.79,
        "{seen:?}"
    );
    let (x, y) = rig.place("lyric 8");
    let mut event = rune::WheelEvent::default();
    (event.x, event.y, event.dy) = (x, y, 60.0);
    rig.runtime().wheel_event(event);
    rig.wait(0.6);
    assert!(faintest(&mut rig, 6) > 0.99, "it is read");
    // High contrast has nothing faint.
    let mut rig = with("lyrics", |now| {
        now.finds.looks.fade = true;
        now.high_contrast = true;
    });
    at(&mut rig, 85.0, 0.0);
    rig.wait(1.0);
    assert!(faintest(&mut rig, 5) > 0.99);
    // Small letters would be too faint.
    let mut rig = with("lyrics", |now| {
        now.finds.looks.fade = true;
        now.lyrics_size = 20;
    });
    at(&mut rig, 85.0, 0.0);
    rig.wait(1.0);
    assert!(faintest(&mut rig, 5) > 0.99);
}

/// How much is seen of the faintest words of a line.
fn faintest(rig: &mut Rig, line: usize) -> f32 {
    let inside = format!("lyric {line}/");
    let mut all = rig.elements();
    all.retain(|el| el.path.contains(&inside) && el.text.is_some());
    all.iter().map(|el| el.opacity).fold(1.0, f32::min)
}

/// What a line says from top to bottom: the words, and how large they are set.
fn said(rig: &mut Rig, line: usize) -> Vec<(String, f32)> {
    let inside = format!("lyric {line}/");
    let mut all = rig.elements();
    all.retain(|el| el.path.contains(&inside));
    all.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
    let said = all
        .into_iter()
        .filter_map(|el| Some((el.text?, el.text_style?.size)));
    said.collect()
}

#[test]
fn a_second_voice_stands_smaller_under_the_first() {
    let voices = |now: &mut Settings| now.finds.looks.voices = true;
    let mut rig = with("lyrics-voices", voices);
    at(&mut rig, 85.0, 0.0);
    rig.wait(1.0);
    let line = said(&mut rig, 8);
    let words: Vec<&str> = line.iter().map(|(words, _)| &**words).collect();
    assert_eq!(
        words,
        ["Say my name between the stations", "(say my name) (oh)"]
    );
    assert!(line[1].1 < line[0].1 * 0.8 && line[1].1 >= 14.0, "{line:?}");
    // One that is alone is a line of its own, and one that never ends is none.
    let alone = said(&mut rig, 9);
    assert_eq!(alone.len(), 1);
    assert!((alone[0].1 - line[1].1).abs() < 0.01);
    let open = said(&mut rig, 11);
    assert_eq!(open.len(), 1);
    assert!((open[0].1 - line[0].1).abs() < 0.01);
    // Both are read as one line, and copied so.
    let label = rig.find("lyric 8").label;
    let whole = "Say my name (say my name) between the stations (oh)";
    assert_eq!(label.as_deref(), Some(whole));
    // Nobody asked for that, so the line is as it is written.
    let mut rig = with("lyrics-voices", |_| {});
    assert_eq!(said(&mut rig, 8)[0].0, whole);
}

/// The words of a poster are looked at, because each has an ink of its own there.
#[test]
fn a_second_voice_is_lit_in_its_time() {
    let mut rig = with("lyrics-voices", |now| {
        now.finds.looks.voices = true;
        now.lyrics_poster = true;
    });
    // Three words, then three behind them, then three again, 600 ms each.
    for (seconds, lit) in [(85.0, 2), (86.5, 3), (88.0, 4), (93.0, 6)] {
        at(&mut rig, seconds, 0.0);
        rig.wait(1.0);
        let inks = inks(&mut rig, "lyric 8");
        // The second voice is one text in the same ink, whose words have spans.
        let main = &inks[..inks.len() - 1];
        assert_eq!(main.len(), 6);
        let is = main.iter().take_while(|ink| **ink == main[0]).count();
        assert_eq!(is, lit, "at {seconds}");
    }
}

/// Where the words come from is said where they stand: in the middle, or at their beginning.
#[test]
fn the_source_stands_under_the_words() {
    let left: fn(&mut Settings) = |_| {};
    for (set, centred) in [(left, false), (|now| now.finds.looks.centred = true, true)] {
        let mut rig = with("lyrics", set);
        let all = rig.elements();
        let is_list = |el: &&rune::ElementInfo| el.label.as_deref() == Some("Lyrics");
        let list = all.iter().filter(is_list).find(|el| el.role == "list");
        let list = list.expect("no lyrics");
        let mut words = all.iter().filter(|el| el.path.starts_with(&list.path));
        let from = words.find(|el| {
            let words = el.text.as_deref();
            words.is_some_and(|words| words.starts_with("From "))
        });
        let (from, list) = (from.expect("no source").rect, list.rect);
        let off = from[0] + from[2] / 2.0 - (list[0] + list[2] / 2.0);
        assert_eq!(off.abs() < 1.0, centred, "{from:?} in {list:?}");
        assert!(centred || from[0] - list[0] < 20.0, "{from:?} in {list:?}");
    }
}

#[test]
fn a_line_says_its_time_under_the_pointer() {
    let time = |rig: &mut Rig| {
        let all = rig.elements();
        let time = all
            .iter()
            .find(|el| el.path.contains("lyric 8/") && el.text.as_deref() == Some("1:24"));
        time.map(|el| el.opacity)
    };
    let mut rig = with("lyrics", |now| now.finds.looks.times = true);
    at(&mut rig, 85.0, 0.0);
    rig.wait(1.0);
    assert!(time(&mut rig).unwrap() < 0.01);
    let (x, y) = rig.place("lyric 8");
    rig.runtime().pointer_move(x, y);
    rig.wait(1.0);
    assert!(time(&mut rig).unwrap() > 0.99);
    assert_eq!(time(&mut with("lyrics", |_| {})), None);
}

#[test]
fn lines_stand_in_the_middle_and_apart_when_that_is_wished() {
    let centre = |rig: &mut Rig| {
        let mut all = rig.elements();
        all.retain(|el| el.path.contains("lyric 22/") && el.text.is_some());
        let [x, _, w, _] = all[0].rect;
        (all[0].text_size.map(|[text, _]| text < w), x + w * 0.5)
    };
    let apart = |rig: &mut Rig| rig.find("lyric 23").rect[1] - rig.find("lyric 22").rect[1];
    let mut usual = with("lyrics", |_| {});
    let gaps = [LineSpace::Wide, LineSpace::Wider].map(|_| apart(&mut usual));
    let mut wide = with("lyrics", |now| now.finds.looks.space = LineSpace::Wide);
    let mut wider = with("lyrics", |now| now.finds.looks.space = LineSpace::Wider);
    assert!((apart(&mut wide) - gaps[0] - 12.0).abs() < 0.6);
    assert!((apart(&mut wider) - gaps[1] - 24.0).abs() < 0.6);
    // A line has the same place, and its words are in the middle of it.
    let mut centred = with("lyrics", |now| now.finds.looks.centred = true);
    let place = centred.find("lyric 22").rect;
    assert_eq!(
        centre(&mut centred).1.round(),
        (place[0] + place[2] * 0.5).round()
    );
}

#[test]
fn latin_letters_stand_under_the_others() {
    let mut rig = Rig::named("lyrics-letters", WIDE);
    let mut below = |line: &str, words: &str| {
        let inside = format!("{line}/");
        let mut all = rig.elements();
        all.retain(|el| el.path.contains(&inside) && el.text.is_some());
        let latin = all.iter().find(|el| el.text.as_deref() == Some(words));
        let place = rig.find(line).rect;
        latin.is_some_and(|latin| {
            let under = latin.rect[1] - all[0].rect[1] - all[0].rect[3];
            under.abs() < 1.0 && latin.rect[1] + latin.rect[3] <= place[1] + place[3]
        })
    };
    assert!(below("lyric 5", "badaui noraereul deureoyo"));
    assert!(below("lyric 6", "Tikhiy svet v moyem okne"));
    assert!(
        !below("lyric 9", "yoru no umi"),
        "nobody can tell without a dictionary"
    );
}

#[test]
fn lines_are_marked_and_copied() {
    let clipboard = rune::clipboard::memory();
    let mut rig = Rig::named("lyrics", WIDE);
    rig.runtime().use_clipboard(&clipboard);
    let copied = || {
        clipboard
            .text()
            .map_or_else(String::new, |text| text.to_string())
    };
    let shift = Mods {
        shift: true,
        ..Mods::default()
    };
    at(&mut rig, 85.0, 0.0);
    rig.wait(1.0);
    // Nothing is marked, so Ctrl+C has nothing to take.
    rig.ctrl(Key::Command('c'));
    assert_eq!(copied(), "");
    rig.click_with("lyric 9", shift);
    rig.click_with("lyric 7", shift);
    assert_eq!(rig.asked(), [], "the song stays where it is");
    rig.wait(0.5);
    rig.ctrl(Key::Command('c'));
    let three = "Low tide radio, low tide radio\nSay my name between the stations\n\
                 And I will find you in the static";
    assert_eq!(copied(), three);
    // Another line moves the end of the marks. They stay where they began.
    rig.click_with("lyric 10", shift);
    rig.wait(0.5);
    assert_eq!(marked(&mut rig), 2);
    // The marks go first, then the pane.
    rig.key(Key::Escape);
    rig.wait(0.5);
    assert!(rig.has("lyric 9"));
    assert_eq!(marked(&mut rig), 0);
    rig.key(Key::Escape);
    rig.wait(1.0);
    assert!(!rig.has("lyric 9"));
}

/// Marks in a pane that was closed are nothing the next Escape is about.
#[test]
fn marks_out_of_sight_hold_nothing_up() {
    let mut rig = Rig::named("lyrics", WIDE);
    let shift = Mods {
        shift: true,
        ..Mods::default()
    };
    at(&mut rig, 85.0, 0.0);
    rig.wait(1.0);
    rig.click_with("lyric 9", shift);
    // The queue takes the place of the words.
    rig.ctrl(Key::Command('l'));
    rig.wait(1.0);
    assert!(rig.has("queue") && !rig.has("lyric 9"));
    rig.key(Key::Escape);
    rig.wait(1.0);
    assert!(!rig.has("queue"));
}

/// Without a keyboard, from the menu of a line, also where nobody knows when it is sung.
#[test]
fn a_line_has_a_menu_of_its_own() {
    let clipboard = rune::clipboard::memory();
    for scene in ["lyrics", "lyrics-plain"] {
        let mut rig = Rig::named(scene, WIDE);
        rig.runtime().use_clipboard(&clipboard);
        let menu = |rig: &mut Rig, line: &str, choice: &str| {
            let (x, y) = rig.place(line);
            rig.runtime().secondary_down(x, y);
            rig.runtime().secondary_up(x, y);
            rig.wait(0.6);
            let said = rig.find(choice).label;
            rig.click(choice);
            rig.wait(0.6);
            said.unwrap_or_default()
        };
        assert_eq!(menu(&mut rig, "lyric 6", "line copy"), "Copy this line");
        assert_eq!(menu(&mut rig, "lyric 6", "line mark"), "Mark from here");
        assert_eq!(menu(&mut rig, "lyric 8", "line mark"), "Mark up to here");
        assert_eq!(menu(&mut rig, "lyric 7", "line copy"), "Copy 3 lines");
        let copied = clipboard.text().map(|text| text.to_string()).unwrap();
        assert_eq!(copied.lines().count(), 3);
        assert!(copied.starts_with("Every window"));
        menu(&mut rig, "lyric 7", "line copy all");
        let copied = clipboard.text().map(|text| text.to_string()).unwrap();
        assert_eq!(copied.lines().count(), 26);
        menu(&mut rig, "lyric 7", "line unmark");
        assert_eq!(marked(&mut rig), 0);
        assert_eq!(rig.asked(), []);
    }
}

#[test]
fn marks_do_not_outlive_their_words() {
    let mut rig = Rig::named("lyrics-marked", WIDE);
    assert_eq!(marked(&mut rig), 2);
    rig.engine.change(|now| {
        now.lyrics = Loadable::Ready(Some(sung_testkit::lyrics(false))).into();
    });
    rig.wait(FRAME);
    assert_eq!(marked(&mut rig), 0);
}

#[test]
fn other_words_are_looked_at_and_taken() {
    for screen in [WIDE, NARROW] {
        let mut rig = Rig::named("lyrics-others", screen);
        let track = sung_testkit::track(0);
        assert!(rig.find("other 0").text.is_none() && rig.has("others take"));
        assert!(rig.says("3:48 · word by word · The Tin Lanterns · Salt Maps"));
        assert!(rig.says("Salt on the window, salt on the wire"));
        rig.asked();
        rig.click("other 2");
        rig.wait(0.5);
        assert_eq!(rig.asked(), [], "it is only looked at");
        assert!(rig.says("3:46 · without times · The Tin Lanterns"));
        rig.click("others take");
        rig.wait(0.5);
        let asked = rig.asked();
        let Some(Command::TakeLyrics(song, text)) = asked.first() else {
            panic!("{asked:?}");
        };
        assert_eq!(
            (&song.id, &**text),
            (&track.id, "the text of Low Tide Radio, 226")
        );
        assert!(!rig.has("dialog"));
    }
}

#[test]
fn without_other_words_that_is_said() {
    let mut rig = Rig::named("lyrics-others", WIDE);
    let question = Question::Words(sung_testkit::track(0).id.clone());
    let mut answer = |answer: Loadable<Fact>| {
        rig.engine.change(|now| {
            let mut facts = (*now.facts).clone();
            facts.insert(question.clone(), answer.into());
            now.facts = facts.into();
        });
        rig.wait(0.5);
        assert!(!rig.has("others take") && rig.has("cancel"));
        let said = "lrclib.net has no other lyrics for this song.";
        (rig.says(said), rig.says("You are offline"))
    };
    assert_eq!(answer(Loadable::Loading), (false, false));
    assert_eq!(
        answer(Loadable::Ready(Fact::Words([].into()))),
        (true, false)
    );
    answer(Loadable::Failed(sung_model::Problem::Offline));
}

#[test]
fn a_song_can_be_without_words_and_have_them_again() {
    let mut rig = Rig::named("lyrics", WIDE);
    let track = sung_testkit::track(0);
    rig.click("lyrics more");
    rig.wait(0.6);
    rig.click("words none");
    assert_eq!(rig.asked(), [Command::TakeLyrics(track.clone(), "".into())]);
    let mut rig = Rig::named("lyrics-silenced", WIDE);
    assert!(rig.says("You chose no lyrics for this song"));
    rig.click("lyrics original");
    assert_eq!(rig.asked(), [Command::ForgetLyrics(track.id.clone())]);
    rig.click("lyrics more");
    rig.wait(0.6);
    for gone in [
        "words find",
        "words timing",
        "words copy",
        "words again",
        "words none",
    ] {
        assert!(!rig.has(gone), "{gone}");
    }
    rig.click("words original");
    assert_eq!(rig.asked(), [Command::ForgetLyrics(track.id.clone())]);
}

/// Nobody is asked who is not to be: other words are online ones.
#[test]
fn other_words_are_offered_only_when_words_may_be_looked_for() {
    let mut rig = with("lyrics", |now| now.online_lyrics = false);
    rig.click("lyrics more");
    rig.wait(0.6);
    assert!(!rig.has("words others") && rig.has("words file"));
}

#[test]
fn every_look_is_chosen_in_settings() {
    let mut rig = Rig::new(State::Playing, TALL);
    rig.ctrl(Key::Command(','));
    rig.wait(1.0);
    rig.asked();
    for (name, choice) in [
        ("set Light up/2", Find::LightUp(LightUp::Lines)),
        ("set Centre the lines", Find::Centred(true)),
        ("set Fade lines that are far", Find::Fade(true)),
        ("set Times beside the pointer", Find::Times(true)),
        ("set Latin letters underneath", Find::Latin(true)),
        ("set Lines follow one another", Find::Follow(true)),
        ("set Light on the sung line", Find::Light(true)),
        ("set The sung word rises", Find::Rise(true)),
        ("set Space between lines/2", Find::Space(LineSpace::Wider)),
    ] {
        rig.click(name);
        assert_eq!(
            rig.asked(),
            [Command::Set(Setting::Finds(choice))],
            "{name}"
        );
    }
}
