//! Statistics, saved queues, details and files, as a person uses them.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use rune::{FileDialogKind, Key};
use sung_model::{Clearing, Command, Date, Fact, Loadable, Question, Session, Span};
use sung_testkit::{State, track};

use crate::rig::{NARROW, Rig, TALL, WIDE};

/// What the question of statistics is about.
fn asks(commands: &[Command]) -> Vec<String> {
    let said = commands.iter().filter_map(|command| match command {
        Command::Ask(question) => Some(format!("ask {question:?}")),
        Command::Unask(question) => Some(format!("leave {question:?}")),
        _ => None,
    });
    let mut said: Vec<String> = said.collect();
    said.sort();
    said
}

fn labels(rig: &mut Rig, role: &str) -> Vec<String> {
    let all = rig.elements().into_iter();
    all.filter(|e| e.role == role && !e.exiting)
        .filter_map(|e| e.label)
        .collect()
}

fn told(rig: &mut Rig) -> String {
    rig.find("days").label.unwrap_or_default()
}

/// Goes on with Tab until the control has the keyboard.
fn tab_to(rig: &mut Rig, key: &str) {
    for _ in 0..80 {
        if rig.focus().as_deref() == Some(key) {
            return;
        }
        rig.key(Key::Tab);
    }
    panic!("no way to {key} with Tab");
}

#[test]
fn statistics_are_asked_for_while_they_are_shown() {
    let mut rig = Rig::named("library", WIDE);
    rig.asked();
    rig.click("list more");
    rig.wait(0.4);
    rig.click("menu statistics");
    rig.wait(0.6);
    assert_eq!(asks(&rig.asked()), ["ask Calendar", "ask Statistics(Week)"]);
    rig.click("span/3");
    rig.wait(0.1);
    assert_eq!(
        asks(&rig.asked()),
        ["ask Statistics(All)", "leave Statistics(Week)"]
    );
    rig.click("back");
    rig.wait(0.1);
    assert_eq!(
        asks(&rig.asked()),
        ["leave Calendar", "leave Statistics(All)"]
    );
}

#[test]
fn a_day_is_picked_with_the_keys_and_with_the_pointer() {
    let day = |day| Date {
        year: 2026,
        month: 12,
        day,
    };
    for screen in [WIDE, NARROW] {
        let mut rig = Rig::named("statistics", screen);
        rig.asked();
        let rest = told(&mut rig);
        assert!(rest.contains("28 days in a row"), "{rest}");
        // The last square is the last day, a Thursday.
        let [x, y, w, h] = rig.find("days").rect;
        let pitch = (h + 3.0) / 7.0;
        let at = (x + w - pitch * 0.5, y + pitch * 3.5);
        rig.runtime().pointer_move(at.0, at.1);
        rig.wait(0.05);
        assert!(
            told(&mut rig).contains("Thu 24 Dec 2026"),
            "{}",
            told(&mut rig)
        );
        rig.runtime().pointer_down(at.0, at.1);
        rig.runtime().pointer_up(at.0, at.1);
        rig.wait(0.05);
        let picked = asks(&rig.asked());
        let asked = format!("ask {:?}", Question::Statistics(Span::Day(day(24))));
        assert!(picked.contains(&asked), "{picked:?}");
        // A week back, and a day.
        for (key, to) in [
            (Key::Left, 17),
            (Key::Up, 16),
            (Key::Right, 23),
            (Key::End, 24),
        ] {
            tab_to(&mut rig, "days");
            rig.key(key);
            rig.wait(0.05);
            let asked = format!("ask {:?}", Question::Statistics(Span::Day(day(to))));
            let picked = asks(&rig.asked());
            assert!(picked.contains(&asked), "{picked:?}");
        }
        rig.key(Key::Escape);
        rig.wait(0.05);
        assert!(asks(&rig.asked()).contains(&"ask Statistics(Week)".to_owned()));
    }
}

/// While the next answer is on its way the last one stays, so nothing jumps.
#[test]
fn the_page_does_not_go_blank_between_two_answers() {
    let mut rig = Rig::named("statistics", WIDE);
    rig.engine.change(|now| {
        let mut facts = (*now.facts).clone();
        facts.insert(
            Question::Statistics(Span::Month),
            Arc::new(Loadable::Loading),
        );
        now.facts = facts.into();
    });
    let before = labels(&mut rig, "listitem").len();
    assert!(before > 10);
    rig.click("span/1");
    rig.wait(0.1);
    assert_eq!(labels(&mut rig, "listitem").len(), before);
}

#[test]
fn a_song_that_was_heard_plays_with_the_others() {
    let mut rig = Rig::named("statistics", WIDE);
    rig.asked();
    rig.click(&format!("heard {}", track(1).id.0));
    let asked = rig.asked();
    let [Command::Play { tracks, start, .. }] = asked.as_slice() else {
        panic!("{asked:?}");
    };
    assert_eq!((tracks.len(), *start), (10, 1));
    assert_eq!(tracks[1].id, track(1).id);
}

#[test]
fn statistics_are_cleared_after_a_question() {
    let mut rig = Rig::named("statistics", WIDE);
    rig.asked();
    rig.click("clear statistics");
    rig.wait(0.4);
    // The answer that changes nothing is the one Enter gives.
    rig.key(Key::Enter);
    rig.wait(0.4);
    assert_eq!(rig.asked(), []);
    assert!(!rig.has("yes"), "Enter did not cancel");
    rig.click("clear statistics");
    rig.wait(0.4);
    rig.click("yes");
    assert_eq!(rig.asked(), [Command::Clear(Clearing::Statistics)]);
}

#[test]
fn a_queue_is_put_away_and_gone_on_with() {
    let mut rig = Rig::named("queue", WIDE);
    rig.click("queue more");
    rig.wait(0.4);
    rig.click("menu save queue");
    rig.wait(0.4);
    rig.typed("  Friday  ");
    rig.key(Key::Enter);
    assert_eq!(
        rig.asked().last(),
        Some(&Command::SaveSession("Friday".into()))
    );

    let mut rig = Rig::named("sessions", WIDE);
    rig.asked();
    rig.click("session 2");
    rig.wait(0.4);
    assert_eq!(rig.asked(), [], "it asks first");
    rig.click("yes");
    assert_eq!(rig.asked(), [Command::OpenSession(2)]);
    rig.wait(0.4);
    for (line, last) in [
        ("menu replace", Command::UpdateSession(1)),
        ("menu delete", Command::DeleteSession(1)),
    ] {
        rig.click("session 1/more");
        rig.wait(0.4);
        rig.click(line);
        rig.wait(0.4);
        rig.click("yes");
        assert_eq!(rig.asked(), [last]);
        rig.wait(0.4);
    }
    rig.click("session 1/more");
    rig.wait(0.4);
    rig.click("menu rename");
    rig.wait(0.4);
    rig.typed(&"é".repeat(200));
    rig.key(Key::Enter);
    let name = "é".repeat(Session::NAME);
    assert_eq!(rig.asked(), [Command::RenameSession(1, name.into())]);
}

/// There is nothing to lose without a queue, so nothing is asked, and nothing to put away.
#[test]
fn without_a_queue_a_saved_one_plays_at_once() {
    let mut rig = Rig::named("sessions", WIDE);
    rig.engine.change(|now| now.queue = Arc::default());
    rig.wait(0.1);
    rig.asked();
    assert!(rig.find("save queue").disabled);
    rig.click("session 3");
    assert_eq!(rig.asked(), [Command::OpenSession(3)]);
}

#[test]
fn details_show_what_is_known_and_are_given_up_when_closed() {
    for screen in [WIDE, NARROW] {
        let mut rig = Rig::named("details", screen);
        let facts = labels(&mut rig, "listitem");
        for fact in [
            "Composer, I. Sandvik, M. Oduya",
            "Track, 3, disc 1",
            "Codec, Opus",
            "Bit rate, 141 kbps",
            "Loudness, −9.4 LUFS",
            "Size, 4.0 MB",
        ] {
            assert!(facts.iter().any(|said| said == fact), "{fact} in {facts:?}");
        }
        rig.asked();
        rig.key(Key::Escape);
        rig.wait(0.1);
        let left = asks(&rig.asked());
        assert_eq!(
            left,
            [format!(
                "leave {:?}",
                Question::Details(track(0).id.clone())
            )]
        );
    }
}

#[test]
fn a_song_without_details_still_has_its_own() {
    let mut rig = Rig::named("details", WIDE);
    rig.engine.change(|now| {
        let failed = Loadable::<Fact>::Failed(sung_model::Problem::Offline);
        let mut facts = (*now.facts).clone();
        facts.insert(Question::Details(track(0).id.clone()), Arc::new(failed));
        now.facts = facts.into();
    });
    rig.wait(0.4);
    let facts = labels(&mut rig, "listitem");
    assert!(
        facts.iter().any(|said| said.starts_with("Title, ")),
        "{facts:?}"
    );
    assert!(
        !facts.iter().any(|said| said.starts_with("Codec, ")),
        "{facts:?}"
    );
}

/// Once they are here Settings says since when, and takes them away again.
#[test]
fn cookies_that_were_brought_can_be_removed() {
    let mut rig = Rig::new(State::Listens, TALL);
    let week = Duration::from_hours(24 * 8);
    rig.engine.change(|now| {
        Arc::make_mut(&mut now.sources).cookies = Some(SystemTime::now() - week);
    });
    rig.ctrl(Key::Command(','));
    rig.wait(0.6);
    assert!(rig.says("Added 1 week ago"));
    rig.asked();
    rig.click("settings cookies");
    assert_eq!(rig.asked(), [Command::ForgetCookies]);
}

/// The desktop's dialog is asked for, and what was chosen in it is sent. Without a choice
/// nothing is.
#[test]
fn files_are_chosen_in_the_dialog_of_the_desktop() {
    let file = |name: &str| PathBuf::from("/tmp").join(name);
    let list = sung_testkit::collection(sung_model::CollectionKind::Playlist, 0);
    let cases: [(&str, &[&str], FileDialogKind, Command); 5] = [
        (
            "settings",
            &["export library"],
            FileDialogKind::Save,
            Command::Export(file("a")),
        ),
        (
            "settings",
            &["import library"],
            FileDialogKind::Open,
            Command::Import(file("a")),
        ),
        (
            "settings",
            &["settings cookies"],
            FileDialogKind::Open,
            Command::UseCookies(file("a")),
        ),
        (
            "library",
            &["list more", "menu import playlist"],
            FileDialogKind::Open,
            Command::ImportPlaylist(file("a")),
        ),
        (
            "page-menu",
            &["menu export"],
            FileDialogKind::Save,
            Command::ExportPlaylist {
                id: list.id,
                file: file("a"),
            },
        ),
    ];
    for (scene, clicks, kind, command) in cases {
        for chosen in [None, Some(file("a"))] {
            let mut rig = Rig::named(scene, TALL);
            for click in clicks {
                rig.click(click);
                rig.wait(0.4);
            }
            rig.asked();
            let dialog = rig
                .runtime()
                .file_dialog()
                .map(|(kind, options)| (kind, options.file_name.clone()));
            let Some((asked, name)) = dialog else {
                panic!("{clicks:?} asked for no file");
            };
            assert_eq!(asked, kind, "{clicks:?}");
            assert_eq!(name.is_some(), kind == FileDialogKind::Save, "{name:?}");
            assert!(name.is_none_or(|name| Path::new(&name).components().count() == 1));
            let some = chosen.is_some();
            rig.runtime().resolve_file_dialog(chosen).unwrap();
            rig.wait(0.1);
            let expected: &[Command] = if some {
                std::slice::from_ref(&command)
            } else {
                &[]
            };
            assert_eq!(rig.asked(), expected, "{clicks:?}");
        }
    }
}
