//! Lists sorted and narrowed.

use rune::{Key, Mods};
use sung_model::{Command, Edit, Layout, Origin, Setting, Sort, SortBy, Track};

use crate::choosing::count;
use crate::rig::{FRAME, NARROW, Rig, WIDE};
use crate::tops::scroll;

/// The titles of the first eight songs, from the top.
pub(crate) fn titles(rig: &mut Rig) -> Vec<String> {
    let mut rows: Vec<(f32, String)> = Vec::new();
    for el in rig.elements() {
        let row = el
            .key
            .as_deref()
            .is_some_and(|key| key.starts_with("song "))
            && el.role == "listitem"
            && el.opacity > 0.5
            && !el.exiting;
        if let (true, Some(label)) = (row, el.label) {
            rows.push((el.rect[1], label.split(',').next().unwrap().to_owned()));
        }
    }
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    rows.truncate(8);
    rows.into_iter().map(|(_, title)| title).collect()
}

fn is_open(rig: &mut Rig) -> bool {
    rig.keys().iter().any(|key| key == "find")
}

fn pick(rig: &mut Rig, line: &str) {
    rig.click("sort list");
    rig.wait(0.5);
    rig.click(line);
    rig.wait(0.8);
}

#[test]
fn the_menu_sorts_and_turns_round() {
    for screen in [WIDE, NARROW] {
        let mut rig = Rig::named("songs", screen);
        let own = titles(&mut rig);
        let button = rig.find("sort list").rect;
        pick(&mut rig, "menu sort title");
        // The page stays, and does not follow the song that was on top.
        assert_eq!(rig.find("sort list").rect, button);
        let up = titles(&mut rig);
        let mut sorted = up.clone();
        sorted.sort_by_key(|title| sung_model::fold(title));
        assert_eq!(up, sorted);
        assert_ne!(up, own);
        pick(&mut rig, "menu sort title");
        let down = titles(&mut rig);
        assert!(sung_model::fold(&down[0]) > sung_model::fold(&up[0]));
        pick(&mut rig, "menu sort own");
        assert_eq!(titles(&mut rig), own);
    }
}

#[test]
fn the_names_of_the_columns_sort_too() {
    let mut rig = Rig::named("songs", WIDE);
    let own = titles(&mut rig);
    rig.click("column 0");
    rig.wait(0.8);
    let up = titles(&mut rig);
    assert_ne!(up, own);
    rig.click("column 0");
    rig.wait(0.8);
    assert_ne!(titles(&mut rig), up);
}

/// What is played is what is seen, and what is removed is the song that was pressed.
#[test]
fn a_row_means_its_song_however_it_is_arranged() {
    let mut rig = Rig::named("playlist", WIDE);
    pick(&mut rig, "menu sort title");
    let seen = titles(&mut rig);
    let rows: Vec<String> = rig
        .keys()
        .into_iter()
        .filter(|key| key.starts_with("song ") && !key.contains('/'))
        .collect();
    rig.asked();
    let second = rig
        .elements()
        .into_iter()
        .filter(|el| {
            el.key
                .as_deref()
                .is_some_and(|key| rows.iter().any(|row| row == key))
        })
        .min_by(|a, b| a.rect[1].total_cmp(&b.rect[1]))
        .unwrap();
    let (key, title) = (second.key.unwrap(), second.label.unwrap());
    rig.click(&key);
    let asked = rig.asked();
    let [
        Command::Play {
            tracks,
            start,
            origin: Origin::Collection,
        },
    ] = &asked[..]
    else {
        panic!("{asked:?}");
    };
    assert_eq!(*start, 0);
    assert!(title.starts_with(&*tracks[0].title));
    let played: Vec<&str> = tracks.iter().take(5).map(|track| &*track.title).collect();
    assert_eq!(played, seen[..5]);

    // It cannot be moved to a place it only seems to have, but it can be taken out.
    while !rig.focus().is_some_and(|on| on.starts_with("song ")) {
        rig.key(Key::Tab);
    }
    rig.key(Key::Home);
    let alt = Mods {
        alt: true,
        ..Mods::default()
    };
    rig.chord(Key::Down, alt);
    assert_eq!(rig.asked(), []);
    assert!(rig.focus().is_some_and(|on| on.starts_with("song ")));
    rig.key(Key::Delete);
    let asked = rig.asked();
    let [Command::Edit(Edit::RemoveFromPlaylist { track, .. })] = &asked[..] else {
        panic!("{asked:?}");
    };
    assert_eq!(*track, tracks[0].id);
}

/// Whatever is left of a list, the field stays under the eyes of who types in it.
#[test]
fn the_field_stays_where_it_is_typed_in() {
    for (scene, screen, by) in [("playlist", WIDE, 200.0), ("playlist", NARROW, 260.0)] {
        let mut rig = Rig::named(scene, screen);
        rig.click("find in list");
        rig.wait(0.5);
        scroll(&mut rig, "main", by);
        for letters in ["s", "o", "n"] {
            let before = rig.find("find").rect[1];
            rig.typed(letters);
            for _ in 0..30 {
                rig.wait(FRAME);
                let y = rig.find("find").rect[1];
                assert!(y >= before - 0.5, "it goes from {before} to {y}");
            }
        }
    }
}

#[test]
fn words_narrow_the_list_and_stay_with_it() {
    let mut rig = Rig::named("songs", WIDE);
    let all = titles(&mut rig);
    rig.click("find in list");
    rig.wait(0.5);
    assert_eq!(
        rig.focus().as_deref(),
        Some("find"),
        "to be typed in at once"
    );
    scroll(&mut rig, "main", 40.0);
    rig.wait(0.5);
    let field = rig.find("find").rect;
    rig.typed("a");
    rig.wait(0.8);
    assert_eq!(rig.find("find").rect, field, "the page stays");
    rig.key(Key::Backspace);
    rig.typed("rill");
    rig.wait(0.8);
    let found = titles(&mut rig);
    assert!(!found.is_empty() && found != all);
    // Away and back again.
    rig.click("library tabs/2");
    rig.wait(0.8);
    assert!(!is_open(&mut rig));
    rig.click("library tabs/1");
    rig.wait(0.8);
    assert_eq!(titles(&mut rig), found);
    // Nothing is something to say.
    rig.click("find");
    rig.typed(" zzz");
    rig.wait(0.8);
    assert_eq!(titles(&mut rig), Vec::<String>::new());
    let says = rig.elements().into_iter().filter_map(|el| el.text);
    assert!(
        says.into_iter()
            .any(|text| text.contains("No songs with these words"))
    );
    rig.key(Key::Escape);
    rig.wait(0.8);
    assert_eq!(titles(&mut rig), all);
    assert!(!is_open(&mut rig));
}

/// Songs chosen and then narrowed away are not removed unseen.
#[test]
fn what_is_not_shown_is_not_chosen() {
    let mut rig = Rig::named("songs", WIDE);
    rig.chord(
        Key::Command('a'),
        Mods {
            ctrl: true,
            ..Mods::default()
        },
    );
    rig.wait(0.5);
    rig.click("find in list");
    rig.wait(0.5);
    rig.typed("rill");
    rig.wait(0.8);
    let shown = titles(&mut rig);
    let says = count(&mut rig).expect("some are chosen");
    rig.asked();
    rig.click("chosen queue");
    let asked = rig.asked();
    let [Command::Enqueue(tracks)] = &asked[..] else {
        panic!("{asked:?}");
    };
    assert_eq!(says, format!("{} songs", tracks.len()));
    let queued: Vec<&str> = tracks.iter().take(8).map(|track| &*track.title).collect();
    assert_eq!(queued, shown);
    let rill = |track: &Track| track.artist_line().contains("Rill");
    assert!(tracks.iter().all(|track| rill(track)));
}

/// How a list was sorted is there again when Sung is opened again, and nothing else of it.
#[test]
fn the_order_of_a_list_is_remembered() {
    let sorted = |by, down| Layout {
        sort: Sort { by, down },
        ..Layout::default()
    };
    let mut rig = Rig::named("songs", WIDE);
    let own = titles(&mut rig);
    rig.asked();
    pick(&mut rig, "menu sort title");
    let up = titles(&mut rig);
    let asked = rig.asked();
    let [Command::Set(Setting::Layout(name, layout))] = &asked[..] else {
        panic!("{asked:?}");
    };
    assert_eq!(*layout, sorted(SortBy::Title, false));
    let name = name.clone();
    // The engine has not answered, and then it has.
    for _ in 0..2 {
        assert_eq!(titles(&mut rig), up);
        remember(&mut rig, &name, sorted(SortBy::Title, false));
    }
    // Another start. The words a list was narrowed to are gone, which nobody would look for.
    let mut rig = Rig::named("songs", WIDE);
    assert_eq!(titles(&mut rig), own);
    remember(&mut rig, &name, sorted(SortBy::Title, false));
    assert_eq!(titles(&mut rig), up);
    pick(&mut rig, "menu sort title");
    let down = Command::Set(Setting::Layout(name.clone(), sorted(SortBy::Title, true)));
    assert!(rig.asked().contains(&down));
    assert_ne!(titles(&mut rig), up);
    // Back to its own order, it takes no place among those that are remembered.
    pick(&mut rig, "menu sort own");
    let gone = Command::Set(Setting::Layout(name, Layout::default()));
    assert!(rig.asked().contains(&gone));
    assert_eq!(titles(&mut rig), own);
}

fn remember(rig: &mut Rig, name: &std::sync::Arc<str>, layout: Layout) {
    rig.engine.change(|now| {
        let mut settings = (*now.settings).clone();
        settings.apply(Setting::Layout(name.clone(), layout));
        now.settings = settings.into();
    });
    rig.wait(0.8);
}
