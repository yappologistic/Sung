//! What a person does with a playlist of their own.

use std::sync::Arc;

use rune::{Key, Mods};
use sung_model::{
    Art, CollectionId, CollectionKind, Command, Edit, Loadable, PageBody, PageRequest, Playlist,
    Rules, Track,
};
use sung_testkit::State;

use crate::arranging::titles;
use crate::density::compact;
use crate::rig::{FRAME, NARROW, Rig, Screen, WIDE};

/// The rows of songs and where they are, from the top.
fn rows(rig: &mut Rig) -> Vec<(String, [f32; 4])> {
    let mut rows: Vec<(String, [f32; 4])> = Vec::new();
    for el in rig.elements() {
        let Some(key) = el.key.clone() else { continue };
        if key.starts_with("song ") && el.role == "listitem" && !el.exiting {
            rows.push((key, el.rect));
        }
    }
    rows.sort_by(|a, b| a.1[1].total_cmp(&b.1[1]));
    rows
}

/// Whose page is open.
fn playlist(rig: &Rig) -> (PageRequest, Playlist) {
    let now = rig.engine.now();
    // Others have the same id somewhere else.
    let is_open = |request: &PageRequest| {
        matches!(request, PageRequest::Collection(id)
            if id.kind == CollectionKind::Playlist && &*id.id == "playlist0")
    };
    now.pages
        .iter()
        .find_map(|(request, page)| match &**page {
            Loadable::Ready(PageBody::Playlist(list)) if is_open(request) => {
                Some((request.clone(), list.clone()))
            }
            _ => None,
        })
        .unwrap()
}

pub(crate) fn songs(rig: &Rig) -> Arc<[Arc<Track>]> {
    playlist(rig).1.tracks
}

/// The engine says that the playlist holds these songs now.
pub(crate) fn change(rig: &Rig, tracks: Arc<[Arc<Track>]>) {
    let (request, list) = playlist(rig);
    let page = PageBody::Playlist(Playlist { tracks, ..list });
    rig.engine.change(|now| {
        Arc::make_mut(&mut now.pages).insert(request, Arc::new(Loadable::Ready(page)));
    });
}

/// Somebody who looks at the beginning of a list sees what comes there.
#[test]
fn a_song_that_comes_first_is_seen() {
    let mut rig = Rig::named("playlist", WIDE);
    let before = rows(&mut rig);
    let new = sung_testkit::track(90);
    let tracks: Vec<_> = std::iter::once(new)
        .chain(songs(&rig).iter().cloned())
        .collect();
    change(&rig, tracks.into());
    rig.wait(1.0);
    let after = rows(&mut rig);
    assert_eq!(after[0].1, before[0].1);
    assert_eq!(after[1].1, before[1].1);
}

/// Takes hold of the grip of a row and moves it down by so much, a frame at a time.
fn hold(rig: &mut Rig, row: &str, by: f32) -> (f32, f32) {
    let (x, y) = rig.place(&format!("{row}/grip"));
    rig.runtime().pointer_move(x, y);
    rig.wait(0.1);
    rig.runtime().pointer_down(x, y);
    for step in 1..=8_u8 {
        rig.runtime()
            .pointer_move(x, y + by * f32::from(step) / 8.0);
        rig.wait(FRAME);
    }
    (x, y + by)
}

/// The only change that was asked for: which places go where.
fn moved(rig: &Rig) -> (Vec<usize>, usize) {
    let asked = rig.asked();
    let [Command::Edit(Edit::MoveRows { rows, to, .. })] = &asked[..] else {
        panic!("{asked:?}");
    };
    (rows.iter().map(|(place, _)| *place).collect(), *to)
}

/// The others make way for a song that is carried, and the engine is asked once.
#[test]
fn a_song_is_carried_to_another_place() {
    for (screen, close) in [(WIDE, false), (NARROW, false), (WIDE, true), (NARROW, true)] {
        let mut rig = Rig::named("playlist", screen);
        compact(&mut rig, close);
        let (before, names) = (rows(&mut rig), titles(&mut rig));
        let (first, high) = (before[0].0.clone(), before[1].1[1] - before[0].1[1]);
        rig.asked();
        let (x, y) = hold(&mut rig, &first, 2.0 * high);
        assert_eq!(rig.asked(), [], "not before it is let go");
        rig.wait(0.6);
        let held = rows(&mut rig);
        assert_eq!(held[0].0, before[1].0, "the others make way");
        assert_eq!(held[2].0, first);
        rig.runtime().pointer_up(x, y);
        rig.wait(FRAME);
        assert_eq!(moved(&rig), (vec![0], 2));
        rig.wait(0.1);
        assert_eq!(titles(&mut rig)[2], names[0], "it stays where it was put");
    }
}

/// Taken back, nothing happens.
#[test]
fn a_song_put_back_is_not_moved() {
    let mut rig = Rig::named("playlist", WIDE);
    let before = rows(&mut rig);
    rig.asked();
    let (x, y) = hold(&mut rig, &before[1].0, 10.0);
    rig.runtime().pointer_up(x, y);
    rig.wait(0.8);
    assert_eq!(rig.asked(), []);
    assert_eq!(rows(&mut rig), before);
}

/// Held at the lower edge the page scrolls beneath it, and it lands where it is seen.
#[test]
fn the_page_scrolls_for_a_song_at_its_edge() {
    let mut rig = Rig::named("playlist", NARROW);
    let before = rows(&mut rig);
    let first = before[0].0.clone();
    rig.asked();
    let from = rig.place(&format!("{first}/grip")).1;
    let edge = NARROW.size.1 - 8.0;
    let (x, y) = hold(&mut rig, &first, edge - from);
    rig.wait(1.5);
    let at = rig.find(&first).rect;
    let middle = at[1] + at[3] * 0.5;
    assert!((middle - y).abs() < 1.0, "{middle} is not under {y}");
    let above = rows(&mut rig);
    let mut above = above
        .iter()
        .filter(|(key, rect)| *key != first && rect[1] < at[1]);
    let last = above.next_back().unwrap().0.clone();
    rig.runtime().pointer_up(x, y);
    rig.wait(FRAME);
    let (rows, to) = moved(&rig);
    assert_eq!(rows, [0]);
    let tracks = songs(&rig);
    let named = |track: &Arc<Track>| last == format!("song {}", track.id.0);
    assert_eq!(tracks.iter().position(named), Some(to), "after {last}");
    assert!(before.iter().all(|(key, _)| *key != last), "it scrolled");
    // No row jumps while the song comes to rest and the engine says where it is now.
    let mut there = tracks.to_vec();
    let song = there.remove(0);
    there.insert(to, song);
    let mut now = self::rows(&mut rig);
    for frame in 0..50 {
        if frame == 2 {
            change(&rig, there.clone().into());
        }
        rig.wait(FRAME);
        let next = self::rows(&mut rig);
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

/// What the engine does not do goes back, and is seen to.
#[test]
fn a_song_that_the_engine_does_not_move_goes_back() {
    let mut rig = Rig::named("playlist", WIDE);
    let before = rows(&mut rig);
    let first = before[0].0.clone();
    let high = before[1].1[1] - before[0].1[1];
    let (x, y) = hold(&mut rig, &first, 2.0 * high);
    rig.runtime().pointer_up(x, y);
    let mut film = Vec::new();
    for _ in 0..120 {
        rig.wait(FRAME);
        film.push(rig.find(&first).rect[1]);
    }
    assert!((film[119] - before[0].1[1]).abs() < 0.5, "{film:?}");
    let steps = film.windows(2).map(|pair| (pair[1] - pair[0]).abs());
    assert!(steps.fold(0.0, f32::max) < high * 0.6, "{film:?}");
}

/// The engine answers a moment later with the list as it is then. Nothing on the screen may jump
/// for that.
#[test]
fn a_song_that_was_put_down_does_not_jump_when_the_list_changes() {
    let mut rig = Rig::named("playlist", WIDE);
    let before = rows(&mut rig);
    let first = before[0].0.clone();
    let high = before[1].1[1] - before[0].1[1];
    let (x, y) = hold(&mut rig, &first, 1.8 * high);
    rig.runtime().pointer_up(x, y);
    rig.wait(2.0 * FRAME);
    let mut film = vec![rows(&mut rig)];
    let mut tracks = songs(&rig).to_vec();
    let carried = tracks.remove(0);
    tracks.insert(2, carried);
    change(&rig, tracks.into());
    for _ in 0..60 {
        rig.wait(FRAME);
        film.push(rows(&mut rig));
    }
    for (key, _) in &before[..5] {
        let at =
            |rows: &[(String, [f32; 4])]| rows.iter().find(|(name, _)| name == key).unwrap().1[1];
        for pair in film.windows(2) {
            let step = (at(&pair[1]) - at(&pair[0])).abs();
            assert!(
                step < high * 0.15,
                "{key} jumps by {step}: {:?}",
                film.iter().map(|rows| at(rows)).collect::<Vec<_>>()
            );
        }
    }
    assert_eq!(film[60][2].0, first);
    assert!((film[60][2].1[1] - before[2].1[1]).abs() < 0.5);
}

/// One of several that are chosen takes the others along.
#[test]
fn chosen_songs_are_carried_together() {
    let mut rig = Rig::named("playlist", WIDE);
    let before = rows(&mut rig);
    let high = before[1].1[1] - before[0].1[1];
    let ctrl = Mods {
        ctrl: true,
        ..Mods::default()
    };
    rig.click_with(&before[1].0, ctrl);
    rig.click_with(&before[3].0, ctrl);
    rig.wait(0.5);
    rig.asked();
    let (x, y) = hold(&mut rig, &before[1].0, 4.0 * high);
    rig.runtime().pointer_up(x, y);
    rig.wait(FRAME);
    // The first of them goes to the sixth place, of which one before it was theirs.
    assert_eq!(moved(&rig), (vec![1, 3], 4));
}

/// Opens a dialog from the menu of the first playlist.
fn dialog(name: &str, screen: Screen) -> Rig {
    let mut rig = Rig::named(name, screen);
    assert!(rig.has("dialog"), "{name}");
    rig.asked();
    rig
}

fn first() -> CollectionId {
    sung_testkit::collection(CollectionKind::Playlist, 0).id
}

/// A song that is there twice goes unless it is kept, and one whose file is missing stays unless
/// it is marked.
#[test]
fn only_what_is_marked_is_taken_out() {
    for screen in [WIDE, NARROW] {
        let mut rig = dialog("tidy", screen);
        let rows = [4, 9, 17].map(|at| (at, sung_testkit::track(at).id.clone()));
        assert!(rig.says("Remove 2 songs"));
        assert!(rig.says("The file is missing, Aoi Minato"));
        assert!(rig.says("In the playlist already, Ines Fallow"));
        rig.click("untidy 4");
        rig.wait(0.3);
        assert!(rig.says("Remove 1 song"));
        rig.click("untidy 9");
        rig.wait(0.3);
        assert!(rig.says("Remove 2 songs"));
        rig.click("tidy");
        rig.wait(FRAME);
        let [_, missing, twice] = rows;
        let wanted = Edit::RemoveRows {
            id: first(),
            rows: vec![missing, twice],
        };
        assert!(rig.asked().contains(&Command::Edit(wanted)));
        rig.wait(0.6);
        assert!(!rig.has("dialog"));
    }
}

/// With nothing marked there is nothing to remove.
#[test]
fn nothing_marked_removes_nothing() {
    let mut rig = dialog("tidy", WIDE);
    rig.click("untidy 4");
    rig.click("untidy 17");
    rig.wait(0.3);
    rig.click("tidy");
    rig.wait(0.3);
    assert!(rig.has("dialog"));
    let edits = rig
        .asked()
        .into_iter()
        .filter(|asked| matches!(asked, Command::Edit(_)));
    assert_eq!(edits.count(), 0);
}

#[test]
fn a_playlist_goes_back_to_an_earlier_version() {
    let mut rig = dialog("versions", WIDE);
    rig.click("version 2");
    rig.wait(FRAME);
    let wanted = Edit::RestoreVersion {
        id: first(),
        version: 2,
    };
    assert!(rig.asked().contains(&Command::Edit(wanted)));
}

/// A file that is no picture is said to be none, and there is nothing to save.
#[test]
fn a_file_that_is_no_picture_is_refused() {
    let mut rig = Rig::named("page-menu", WIDE);
    rig.click("menu picture");
    rig.wait(0.3);
    let file = std::path::PathBuf::from("/pictures/words.txt");
    rig.runtime().resolve_file_dialog(Some(file)).unwrap();
    for _ in 0..200 {
        rig.wait(0.05);
        if rig.says("This picture cannot be read.") {
            assert!(!rig.has("save cover"));
            return;
        }
        std::thread::park_timeout(std::time::Duration::from_millis(10));
    }
    panic!("it waits for ever");
}

/// Rules are kept as they were typed. Until they make sense they are not kept.
#[test]
fn a_smart_playlist_is_made_of_what_was_typed() {
    for screen in [WIDE, NARROW] {
        let mut rig = dialog("rules-new", screen);
        rig.typed("Old rain");
        rig.click("rule Title");
        rig.typed("rain");
        rig.reach("rule FromYear");
        rig.click("rule FromYear");
        rig.typed("19");
        rig.wait(0.3);
        let alerts = |rig: &mut Rig| {
            rig.elements()
                .iter()
                .filter(|el| el.role == "alert")
                .count()
        };
        // It may still become a year.
        assert!(rig.says("Four digits, as in 1994"));
        assert_eq!(alerts(&mut rig), 0);
        rig.reach("rule Album");
        rig.click("rule Album");
        rig.wait(0.3);
        assert_eq!(alerts(&mut rig), 1);
        rig.click("save rules");
        rig.wait(0.3);
        assert!(rig.has("dialog"), "19 is no year");
        assert!(rig.says("Four digits, as in 1994"));
        rig.reach("rule FromYear");
        rig.click("rule FromYear");
        rig.typed("94");
        rig.reach("rule Longest");
        rig.click("rule Longest");
        rig.typed("3:30");
        rig.wait(0.3);
        assert!(!rig.says("Four digits, as in 1994"));
        rig.click("save rules");
        rig.wait(FRAME);
        let wanted = Edit::SaveSmart {
            id: None,
            title: "Old rain".into(),
            rules: Rules {
                title: "rain".into(),
                from_year: Some(1994),
                longest: Some(210),
                ..Rules::default()
            },
        };
        let asked = rig.asked();
        assert!(asked.contains(&Command::Edit(wanted)), "{asked:?}");
    }
}

/// The form of one that is there has its rules in it, and saving it changes nothing.
#[test]
fn the_rules_of_a_playlist_come_back_as_they_are() {
    let mut rig = dialog("rules", WIDE);
    rig.click("save rules");
    rig.wait(FRAME);
    let smart = rig.engine.now().library.smart[0].clone();
    let wanted = Edit::SaveSmart {
        id: Some(smart.id),
        title: smart.title,
        rules: smart.rules,
    };
    assert!(rig.asked().contains(&Command::Edit(wanted)));
}

/// What fills itself has nothing to clean up, and nothing about a mix can be changed.
#[test]
fn a_menu_offers_what_can_be_done() {
    let own = [
        "rename", "picture", "tidy", "versions", "export", "delete", "rules",
    ];
    for (key, has) in [
        ("list Playlist playlist0", &own[..6]),
        (
            "list Playlist smart:1",
            &["rename", "export", "delete", "rules"],
        ),
        ("home Your mixes Playlist mix:liked", &[]),
    ] {
        let mut rig = Rig::new(State::Playing, Screen::new(1200.0, 2400.0));
        if key.starts_with("list") {
            rig.ctrl(Key::Command('3'));
            rig.wait(0.6);
        }
        let (x, y) = rig.place(key);
        rig.runtime().secondary_down(x, y);
        rig.runtime().secondary_up(x, y);
        rig.wait(0.6);
        assert!(rig.has("menu play"), "{key}");
        let offered = own.iter().filter(|line| rig.has(&format!("menu {line}")));
        let offered: Vec<_> = offered.copied().collect();
        let mut wanted = has.to_vec();
        wanted.sort_by_key(|line| own.iter().position(|other| other == line));
        assert_eq!(offered, wanted, "{key}");
    }
}

/// A picture that a playlist has by itself cannot be taken away.
#[test]
fn only_a_cover_of_ones_own_can_be_removed() {
    for own in [true, false] {
        let mut rig = Rig::named("playlist", WIDE);
        let (request, mut list) = playlist(&rig);
        let covers = list.tracks.iter().filter_map(|track| track.art.as_ref());
        let art = if own {
            Some(sung_testkit::covers::art(9))
        } else {
            Art::of_list(covers)
        };
        list.summary.art = art.clone();
        rig.engine.change(|now| {
            let page = PageBody::Playlist(list);
            Arc::make_mut(&mut now.pages).insert(request, Arc::new(Loadable::Ready(page)));
            let library = Arc::make_mut(&mut now.library);
            let mut all = library.playlists.to_vec();
            all[0].art = art;
            library.playlists = all.into();
        });
        rig.wait(0.3);
        rig.click("page more");
        rig.wait(0.6);
        assert_eq!(rig.has("menu no picture"), own);
    }
}

/// Which row a song is or is on its way to be, from the top.
fn place(rig: &mut Rig, name: &str) -> usize {
    let top = rig.find(name).target[1];
    let rows = rows(rig).into_iter().map(|(name, _)| name);
    let above = |row: &String| rig.find(row).target[1] < top;
    rows.filter(above).count()
}

/// Every key that moves a song counts from where the one before it has put it. Counted from what
/// the engine has said so far, the second would take the song beside it back.
#[test]
fn a_song_goes_as_far_as_the_keys_were_pressed() {
    let mut rig = Rig::named("playlist", WIDE);
    let own = songs(&rig);
    let name = format!("song {}", own[2].id.0);
    rig.hold(&name);
    rig.asked();
    let alt = Mods {
        alt: true,
        ..Mods::default()
    };
    let moves = |asked: Vec<Command>| -> Vec<(usize, usize)> {
        let places = asked.into_iter().map(|command| match command {
            Command::Edit(Edit::MoveInPlaylist { from, to, .. }) => (from, to),
            other => panic!("{other:?}"),
        });
        places.collect()
    };
    for _ in 0..3 {
        rig.chord(Key::Down, alt);
    }
    assert_eq!(moves(rig.asked()), [(2, 3), (3, 4), (4, 5)]);
    let mut now = own.to_vec();
    let song = now.remove(2);
    now.insert(3, Arc::clone(&song));
    change(&rig, now.clone().into());
    rig.wait(FRAME);
    assert_eq!(place(&mut rig, &name), 5, "it goes on to where it was put");
    rig.chord(Key::Up, alt);
    assert_eq!(moves(rig.asked()), [(5, 4)]);
    now.remove(3);
    now.insert(4, song);
    change(&rig, now.into());
    rig.wait(1.0);
    assert_eq!(place(&mut rig, &name), 4);
}

/// A title has at most 120 letters.
#[test]
fn a_title_does_not_grow_for_ever() {
    let mut rig = dialog("rules-new", WIDE);
    rig.typed(&"é".repeat(130));
    rig.wait(0.2);
    rig.click("save rules");
    rig.wait(FRAME);
    let long = rig.asked().into_iter().find_map(|asked| match asked {
        Command::Edit(Edit::SaveSmart { title, .. }) => Some(title.chars().count()),
        _ => None,
    });
    assert_eq!(long, Some(120));
}

/// A list without songs shows the way to some, as an empty Home does.
#[test]
fn a_list_of_ones_own_without_songs_offers_the_search() {
    let mut rig = Rig::named("playlist", WIDE);
    assert!(!rig.has("find music"));
    change(&rig, Arc::default());
    rig.wait(0.5);
    assert!(rig.says("No songs yet"));
    rig.click("find music");
    rig.wait(1.0);
    assert!(rig.has("search field"), "{:?}", rig.keys());
    let mut rig = Rig::named("songs-none", WIDE);
    assert!(rig.says("No liked songs yet"));
    rig.click("find music");
    rig.wait(1.0);
    assert!(rig.has("search field"));
}

/// Nobody can put songs into a list that another person keeps.
#[test]
fn an_empty_list_of_somebody_else_offers_nothing() {
    let mut rig = Rig::named("playlist", WIDE);
    let (request, list) = playlist(&rig);
    let page = PageBody::Playlist(Playlist {
        tracks: Arc::default(),
        editable: false,
        ..list
    });
    rig.engine.change(|now| {
        Arc::make_mut(&mut now.pages).insert(request, Arc::new(Loadable::Ready(page)));
    });
    rig.wait(0.5);
    assert!(rig.says("No songs yet"));
    assert!(!rig.has("find music"));
}

#[test]
fn a_song_is_not_moved_by_a_drag_that_is_taken_back() {
    let mut rig = Rig::named("playlist", WIDE);
    let before = rows(&mut rig);
    let high = before[1].1[1] - before[0].1[1];
    rig.asked();
    let (x, y) = hold(&mut rig, &before[0].0, 2.0 * high);
    rig.key(Key::Escape);
    rig.runtime().pointer_up(x, y);
    rig.wait(0.8);
    assert_eq!(rig.asked(), []);
    assert_eq!(rows(&mut rig), before);
}

/// The places are others then, and it is the song under the pointer that is moved.
#[test]
fn a_song_that_is_held_stays_the_one_when_the_list_changes() {
    let mut rig = Rig::named("playlist", WIDE);
    let before = rows(&mut rig);
    let high = before[1].1[1] - before[0].1[1];
    let held = songs(&rig)[0].id.clone();
    let (x, y) = hold(&mut rig, &before[0].0, 2.0 * high);
    let mut tracks = songs(&rig).to_vec();
    tracks.insert(0, sung_testkit::track(90));
    change(&rig, tracks.into());
    rig.wait(0.1);
    rig.asked();
    rig.runtime().pointer_up(x, y);
    rig.wait(FRAME);
    let asked = rig.asked();
    let [Command::Edit(Edit::MoveRows { rows, .. })] = &*asked else {
        panic!("{asked:?}")
    };
    assert_eq!(*rows, [(1, held)]);
}

/// Until the engine has answered, the rows are not where it has them.
#[test]
fn a_song_is_not_carried_on_from_an_order_the_engine_has_not_heard_of() {
    let mut rig = Rig::named("playlist", WIDE);
    let before = rows(&mut rig);
    let high = before[1].1[1] - before[0].1[1];
    rig.asked();
    let (x, y) = hold(&mut rig, &before[0].0, 2.0 * high);
    rig.runtime().pointer_up(x, y);
    rig.wait(FRAME);
    assert_eq!(moved(&rig), (vec![0], 2));
    let (x, y) = hold(&mut rig, &before[1].0, high);
    rig.runtime().pointer_up(x, y);
    rig.wait(FRAME);
    assert_eq!(rig.asked(), []);
}
