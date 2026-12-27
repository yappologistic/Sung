//! The columns of a wide list.

use std::collections::BTreeMap;

use rune::Key;
use sung_model::{Column, Columns, Command, Fact, Layout, Loadable, Question, Setting, SortBy};
use sung_testkit::State;

use crate::arranging::titles;
use crate::rig::{FRAME, NARROW, Rig, Screen, WIDE};

const VERY_WIDE: Screen = Screen::new(1700.0, 900.0);

/// Does what was asked of the engine with the settings, as the engine does.
fn answer(rig: &mut Rig) -> Vec<Command> {
    let asked = rig.asked();
    for command in &asked {
        if let Command::Set(setting) = command {
            rig.engine.change(|now| {
                let mut settings = (*now.settings).clone();
                settings.apply(setting.clone());
                now.settings = settings.into();
            });
        }
    }
    rig.wait(FRAME);
    asked
}

/// What the engine was asked to remember of the liked songs.
fn kept(asked: &[Command]) -> Vec<Layout> {
    let layouts = asked.iter().filter_map(|command| match command {
        Command::Set(Setting::Layout(name, layout)) if &**name == "Liked" => Some(*layout),
        _ => None,
    });
    layouts.collect()
}

/// Where the names of the columns begin and end.
fn heads(rig: &mut Rig) -> Vec<[f32; 2]> {
    let all = rig.elements().into_iter();
    let named = all.filter_map(|el| {
        let at: usize = el.key.as_deref()?.strip_prefix("column ")?.parse().ok()?;
        Some((at, [el.rect[0], el.rect[2]]))
    });
    named.collect::<BTreeMap<_, _>>().into_values().collect()
}

/// Where the edges stand.
fn edges(rig: &mut Rig) -> BTreeMap<String, f32> {
    let all = rig.elements().into_iter();
    let named = all.filter_map(|el| Some((el.key?.strip_prefix("edge ")?.to_owned(), el.rect[0])));
    named.collect()
}

fn rows(rig: &mut Rig) -> Vec<String> {
    let mut rows: Vec<(f32, String)> = Vec::new();
    for el in rig.elements() {
        if el.role == "listitem" && el.key.is_some_and(|key| key.starts_with("song ")) {
            rows.push((el.rect[1], el.label.unwrap_or_default()));
        }
    }
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    rows.into_iter().map(|(_, label)| label).collect()
}

#[test]
fn columns_are_chosen_one_after_another_and_stay() {
    let mut rig = Rig::named("songs", WIDE);
    assert_eq!(heads(&mut rig).len(), 3);
    // Nothing is asked for what is not shown.
    let table = Command::Ask(Question::Table);
    assert!(!rig.asked().contains(&table));
    rig.click("columns");
    rig.wait(0.5);
    for line in [
        "menu column genre",
        "menu column plays",
        "menu column album",
    ] {
        rig.click(line);
        rig.wait(0.5);
        assert!(rig.has(line), "the choice stays open");
    }
    assert_eq!(rig.is_on("menu column genre"), Some(true));
    let asked = answer(&mut rig);
    assert!(asked.contains(&table));
    let last = kept(&asked).last().unwrap().columns;
    let shown: Vec<_> = last.shown().collect();
    let wanted = [Column::Title, Column::Artist, Column::Genre, Column::Plays];
    assert_eq!(shown, wanted);
    assert_eq!(heads(&mut rig).len(), 4);
    let rows = rows(&mut rig);
    assert!(rows[1].contains(", Jazz, 38 plays"), "{rows:?}");
    // What nobody knows is not said.
    assert!(
        !rows[4].contains(", ,") && !rows[4].ends_with(", "),
        "{rows:?}"
    );
    rig.click("menu usual columns");
    let mut asked = answer(&mut rig);
    assert_eq!(kept(&asked).last().unwrap().columns, Columns::default());
    assert_eq!(heads(&mut rig).len(), 3);
    asked.extend(rig.asked());
    assert!(asked.contains(&Command::Unask(Question::Table)));
    rig.key(Key::Escape);
    rig.wait(0.5);
    assert!(!rig.has("menu column genre"));
    // Where there are no columns there is nothing to choose.
    assert!(!Rig::named("songs", NARROW).has("columns"));
}

/// What was played most is on top at first, and what was never played is at the end.
#[test]
fn a_press_on_a_name_sorts_by_what_the_library_knows() {
    let mut rig = Rig::named("columns", VERY_WIDE);
    let own = titles(&mut rig);
    let plays = |rig: &mut Rig| -> Vec<u32> {
        let known = |row: &String| {
            let said = row.split(", ").find_map(|part| part.strip_suffix(" plays"));
            said.map_or(0, |count| count.parse().unwrap())
        };
        rows(rig).iter().map(known).collect()
    };
    // By plays already, as the scene has it: from the most.
    let most = plays(&mut rig);
    assert!(
        most[0] > most[3] && most.is_sorted_by(|a, b| a >= b),
        "{most:?}"
    );
    rig.click("column 5");
    rig.wait(0.8);
    let least = plays(&mut rig);
    assert!(least.is_sorted() && least[0] == 0, "{least:?}");
    assert_ne!(titles(&mut rig), own);
    let asked = answer(&mut rig);
    let sort = kept(&asked).last().unwrap().sort;
    assert_eq!((sort.by, sort.down), (SortBy::Plays, false));
    // The menu knows it too, and says that it is the other way round.
    rig.click("sort list");
    rig.wait(0.5);
    assert_eq!(rig.is_on("menu sort plays"), Some(true));
    assert!(rig.says("Reversed"));
    assert!(rig.has("menu sort last heard") && !rig.has("menu sort source"));
}

/// The list follows when a song was played, though nothing about the list has changed.
#[test]
fn what_becomes_known_sorts_again() {
    let mut rig = Rig::named("columns", VERY_WIDE);
    let before = titles(&mut rig);
    rig.engine.change(|now| {
        let mut facts = (*now.facts).clone();
        let known = Loadable::Ready(Fact::Table(std::sync::Arc::default()));
        facts.insert(Question::Table, known.into());
        now.facts = facts.into();
    });
    rig.wait(0.5);
    let after = titles(&mut rig);
    assert_ne!(after, before);
    // Of a title with a comma only what is before it is looked at.
    let title = |n: usize| {
        let title = sung_testkit::track(n).title.to_string();
        title.split(", ").next().map(str::to_owned)
    };
    let own: Vec<_> = (0..8).filter_map(title).collect();
    assert_eq!(
        after, own,
        "without anything known they are in their own order"
    );
}

#[test]
fn an_edge_goes_with_the_pointer_and_the_columns_after_the_next_stay() {
    let mut rig = Rig::named("columns", VERY_WIDE);
    rig.asked();
    let (start, places) = (heads(&mut rig), edges(&mut rig));
    let (x, y) = rig.place("edge Title");
    rig.runtime().pointer_move(x, y);
    rig.runtime().pointer_down(x, y);
    for by in [60.0, -35.0, 80.0] {
        rig.runtime().pointer_move(x + by, y);
        rig.wait(FRAME);
        let now = edges(&mut rig);
        assert!(
            (now["Title"] - places["Title"] - by).abs() < 1.0,
            "{by}: {now:?}"
        );
        for other in ["Artist", "Album", "Year", "Genre", "Plays"] {
            assert!(
                (now[other] - places[other]).abs() < 1.0,
                "{other} {by}: {now:?}"
            );
        }
    }
    assert!(
        kept(&rig.asked()).is_empty(),
        "nothing is written while it is held"
    );
    // As far as it goes the next column can still be read.
    rig.runtime().pointer_move(x + 2_000.0, y);
    rig.wait(FRAME);
    let far = heads(&mut rig);
    let edge = edges(&mut rig);
    assert!(
        (edge["Artist"] - far[1][0] - 80.0).abs() < 1.0,
        "{far:?} {edge:?}"
    );
    rig.runtime().pointer_move(x + 80.0, y);
    rig.wait(FRAME);
    rig.runtime().pointer_up(x + 80.0, y);
    rig.wait(FRAME);
    let asked = answer(&mut rig);
    assert_eq!(kept(&asked).len(), 1);
    rig.wait(0.5);
    let now = heads(&mut rig);
    assert!(
        (now[1][0] - start[1][0] - 80.0).abs() < 1.5,
        "{start:?} {now:?}"
    );
    // The order it is sorted in stays with it.
    assert_eq!(kept(&asked)[0].sort.by, SortBy::Plays);
}

#[test]
fn the_keyboard_moves_an_edge_too() {
    let mut rig = Rig::named("columns", VERY_WIDE);
    rig.asked();
    let mut at = String::new();
    for _ in 0..60 {
        rig.key(Key::Tab);
        rig.wait(FRAME);
        at = rig.focus().unwrap_or_default();
        if at == "edge Artist" {
            break;
        }
    }
    assert_eq!(at, "edge Artist");
    let before = edges(&mut rig);
    for _ in 0..5 {
        rig.key(Key::Right);
        answer(&mut rig);
    }
    rig.wait(0.5);
    let after = edges(&mut rig);
    assert!(
        (after["Artist"] - before["Artist"] - 40.0).abs() < 2.0,
        "{before:?} {after:?}"
    );
    assert_eq!(rig.find("edge Artist").role, "separator");
}

/// All the songs of the person's files are a list like the others.
#[test]
fn the_songs_of_files_are_sorted_and_have_columns() {
    let mut rig = Rig::named("files", WIDE);
    let own = titles(&mut rig);
    rig.click("sort list");
    rig.wait(0.5);
    rig.click("menu sort title");
    rig.wait(0.8);
    let sorted = titles(&mut rig);
    assert_ne!(sorted, own);
    assert!(sorted.is_sorted_by_key(|title| sung_model::fold(title)));
    rig.click("columns");
    rig.wait(0.5);
    rig.click("menu column source");
    rig.wait(0.5);
    let asked = rig.asked();
    let layout = asked.iter().rev().find_map(|command| match command {
        Command::Set(Setting::Layout(name, layout)) => Some((&**name, layout)),
        _ => None,
    });
    let (name, layout) = layout.unwrap();
    assert_eq!(
        (name, layout.columns.has(Column::Source)),
        ("Local Songs", true)
    );
    assert!(rows(&mut rig)[0].contains(", This computer"));
}

#[test]
fn genres_are_offered_while_there_are_any() {
    assert!(!Rig::named("songs", WIDE).has("library tabs/4"));
    for screen in [WIDE, NARROW] {
        let mut rig = Rig::named("genres", screen);
        assert_eq!(rig.is_on("library tabs/4"), Some(true));
        assert!(rig.says("Dream pop"));
        rig.engine.change(|now| {
            let mut sources = (*now.sources).clone();
            sources.files.genres = false;
            now.sources = sources.into();
        });
        rig.wait(0.8);
        assert!(!rig.has("library tabs/4"));
        assert_eq!(rig.is_on("library tabs/0"), Some(true));
    }
}

#[test]
fn a_state_without_files_has_no_genres() {
    assert!(!Rig::new(State::Playing, WIDE).has("library tabs/4"));
}
