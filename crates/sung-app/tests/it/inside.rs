//! A look inside an album or a playlist, where its cover stands.

use std::collections::HashMap;
use std::sync::Arc;

use rune::Key;
use sung_model::{CollectionKind, Command, Loadable, PageBody, PageRequest, Problem, Setting};
use sung_testkit::{State, collection};

use crate::rig::{FRAME, NARROW, Rig, Screen, WIDE};

const PANEL: &str = "inside";
const COVER: &str = "inside cover";

fn space(rig: &mut Rig) {
    rig.key(Key::Text(" ".into()));
}

/// The albums of the library, with the keyboard on this one.
fn albums(state: State, screen: Screen, n: usize) -> (Rig, String) {
    let mut rig = Rig::new(state, screen);
    rig.ctrl(Key::Command('3'));
    rig.rest(0.6);
    rig.click("library tabs/2");
    rig.rest(0.6);
    let key = format!("albums Album album{n}");
    hold(&mut rig, &key);
    (rig, key)
}

/// Brings the keyboard to a cover as a person would: Tab to the first of them, then along.
fn hold(rig: &mut Rig, key: &str) {
    let (scope, _) = key.rsplit_once(' ').unwrap();
    for _ in 0..80 {
        let on = rig.focus().unwrap_or_default();
        if on == key {
            return;
        }
        if !on.starts_with(scope) {
            rig.key(Key::Tab);
            continue;
        }
        // A grid is walked down, a shelf along.
        rig.key(Key::Down);
        if rig.focus() == Some(on) {
            rig.key(Key::Right);
        }
    }
    panic!(
        "the keyboard does not get to {key}, it is on {:?}",
        rig.focus()
    );
}

/// Where everything on the page is but the cover that is looked into, to the last bit.
fn page(rig: &mut Rig) -> HashMap<String, [u32; 4]> {
    let mut all = rig.elements();
    all.retain(|el| el.path.split('/').any(|part| part == "main"));
    all.into_iter()
        .filter(|el| el.key.as_deref().is_some_and(|key| key.contains("lbum")))
        .map(|el| (el.path, el.rect.map(f32::to_bits)))
        .collect()
}

fn collection_of(kind: CollectionKind, n: usize) -> PageRequest {
    PageRequest::Collection(collection(kind, n).id)
}

/// The pages that were asked for and let go of since the last time.
fn pages(rig: &Rig) -> Vec<Command> {
    let mut asked = rig.engine.asked().clone();
    rig.engine.forget();
    asked.retain(|command| matches!(command, Command::Open(_) | Command::Close(_)));
    asked
}

#[test]
fn space_opens_a_cover_where_it_stands_and_closes_it_again() {
    for screen in [WIDE, NARROW] {
        for close in [Key::Text(" ".into()), Key::Escape] {
            let (mut rig, key) = albums(State::Playing, screen, 3);
            let before = page(&mut rig);
            rig.asked();
            space(&mut rig);
            rig.wait(0.7);
            assert!(rig.has(PANEL), "{screen:?}");
            assert_eq!(rig.focus().as_deref(), Some(COVER));
            assert_eq!(page(&mut rig), before, "the page stays where it is");
            rig.key(close);
            rig.wait(0.7);
            assert!(!rig.has(PANEL), "{screen:?}");
            assert_eq!(rig.focus(), Some(key));
            assert_eq!(page(&mut rig), before);
            assert_eq!(rig.asked(), [], "nothing plays or pauses");
        }
    }
}

/// Where the keyboard is on no cover, Space does what it did.
#[test]
fn elsewhere_space_plays_and_pauses() {
    let mut rig = Rig::new(State::Playing, WIDE);
    space(&mut rig);
    rig.wait(0.1);
    assert_eq!(rig.asked(), [Command::Toggle]);
    assert!(!rig.has(PANEL));
}

/// An artist has no songs of their own to list. The page opens, as it did.
#[test]
fn an_artist_is_not_looked_into() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.ctrl(Key::Command('3'));
    rig.rest(0.6);
    rig.click("library tabs/3");
    rig.rest(0.6);
    hold(&mut rig, "artists Artist artist1");
    space(&mut rig);
    rig.wait(0.7);
    assert!(!rig.has(PANEL));
    assert_eq!(rig.focus().as_deref(), Some("back"));
}

/// The panel grows out of the cover and goes back into it, and its picture is where the cover was at
/// both ends.
#[test]
fn it_grows_out_of_the_cover_and_goes_back_into_it() {
    let (mut rig, key) = albums(State::Playing, WIDE, 3);
    let from = {
        let all = rig.elements();
        let is_its = |path: &str| path.ends_with("/cover") && path.contains(&key);
        let cover = all.iter().find(|el| is_its(&el.path));
        cover.unwrap().rect
    };
    let apart = |rig: &mut Rig| {
        let (panel, cover) = (rig.find(PANEL).rect, rig.find(COVER).rect);
        let [x, y, wide, _] = cover;
        let far = (x - from[0]).abs().max((y - from[1]).abs());
        (far.max((wide - from[2]).abs()), panel[2])
    };
    space(&mut rig);
    let (first, _) = apart(&mut rig);
    assert!(first < 1.0, "{first}");
    // The picture of the page is in it until its own is there: it never shows an empty place.
    let shines = |rig: &mut Rig| {
        let all = rig.elements();
        let is_its = |path: &str| path.contains(COVER) && path.contains("/picture");
        let around = |picture: &str| {
            let around = all.iter().filter(|el| picture.starts_with(&el.path));
            around.map(|el| el.opacity).fold(1.0, f32::min)
        };
        let pictures = all.iter().filter(|el| is_its(&el.path));
        pictures.map(|el| around(&el.path)).fold(0.0, f32::max)
    };
    assert!(shines(&mut rig) > 0.99, "{}", shines(&mut rig));
    let mut last = 0.0;
    for _ in 0..12 {
        rig.wait(FRAME);
        assert!(shines(&mut rig) > 0.99, "{}", shines(&mut rig));
        let (_, wide) = apart(&mut rig);
        assert!(wide >= last, "it only grows: {last} and then {wide}");
        last = wide;
    }
    rig.wait(0.6);
    let (_, whole) = apart(&mut rig);
    assert!(whole > 3.0 * from[2], "{whole}");
    rig.key(Key::Escape);
    let mut last = whole;
    let mut near = f32::INFINITY;
    for _ in 0..60 {
        if !rig.has(PANEL) {
            break;
        }
        let (far, wide) = apart(&mut rig);
        assert!(
            wide <= last + 0.5,
            "it only shrinks: {last} and then {wide}"
        );
        // It is one piece on the way: the picture never leaves the panel.
        assert!(rig.find(PANEL).opacity > 0.99);
        (last, near) = (wide, far);
        rig.wait(FRAME);
    }
    assert!(near < 4.0, "it goes where the cover was: {near}");
    assert!(!rig.has(PANEL));
}

#[test]
fn with_reduced_motion_it_fades() {
    let (mut rig, _) = albums(State::Playing, WIDE, 3);
    rig.engine.change(|now| {
        let mut settings = (*now.settings).clone();
        settings.reduce_motion = true;
        now.settings = settings.into();
    });
    rig.rest(0.5);
    space(&mut rig);
    rig.wait(FRAME);
    let first = rig.find(PANEL);
    assert!((0.0..0.9).contains(&first.opacity), "{}", first.opacity);
    rig.wait(0.6);
    let last = rig.find(PANEL);
    assert_eq!(first.rect, last.rect);
    assert!(last.opacity > 0.99);
    rig.key(Key::Escape);
    let all = rig.runtime().elements();
    let leaving = all.iter().find(|el| el.key.as_deref() == Some(PANEL));
    assert_eq!(leaving.unwrap().rect, last.rect);
    rig.wait(0.6);
    assert!(!rig.has(PANEL));
}

#[test]
fn an_arrow_goes_to_the_cover_beside_it_and_the_panel_goes_along() {
    for screen in [WIDE, NARROW] {
        let (mut rig, _) = albums(State::Playing, screen, 2);
        space(&mut rig);
        rig.wait(0.7);
        pages(&rig);
        rig.key(Key::Right);
        rig.key(Key::Right);
        rig.key(Key::Left);
        rig.wait(0.1);
        // Nobody has looked at any of them for long.
        assert_eq!(
            pages(&rig),
            [Command::Close(collection_of(CollectionKind::Album, 2))]
        );
        rig.wait(0.7);
        let third = collection_of(CollectionKind::Album, 3);
        assert_eq!(pages(&rig), [Command::Open(third.clone())]);
        let title = collection(CollectionKind::Album, 3).title;
        let labelled = rig.runtime().accessibility_tree();
        let names: Vec<_> = labelled
            .nodes
            .iter()
            .filter(|(_, node)| node.author_id() == Some(PANEL))
            .filter_map(|(_, node)| node.label())
            .collect();
        assert_eq!(names, [format!("Inside {title}")]);
        rig.key(Key::Escape);
        rig.wait(0.7);
        assert_eq!(rig.focus().as_deref(), Some("albums Album album3"));
        // What it showed is let go of with it.
        assert_eq!(pages(&rig), [Command::Close(third)]);
    }
}

#[test]
fn at_the_first_cover_there_is_nothing_before_it() {
    let (mut rig, key) = albums(State::Playing, WIDE, 0);
    space(&mut rig);
    rig.wait(0.7);
    rig.key(Key::Left);
    rig.wait(0.7);
    assert!(rig.has(PANEL));
    rig.key(Key::Escape);
    rig.wait(0.7);
    assert_eq!(rig.focus(), Some(key));
}

/// The songs play as those on the page of the album do, and the one that is on is marked.
#[test]
fn a_song_plays_from_it() {
    for screen in [WIDE, NARROW] {
        let (mut rig, _) = albums(State::Playing, screen, 3);
        space(&mut rig);
        rig.wait(0.7);
        rig.asked();
        rig.click("panel song youtube:song1");
        rig.wait(0.2);
        let from_panel = rig.asked();
        assert!(rig.has(PANEL), "it stays open");
        rig.key(Key::Escape);
        rig.wait(0.7);
        // The page of the album asks for the same.
        rig.key(Key::Enter);
        rig.wait(0.7);
        rig.asked();
        rig.click("song youtube:song1");
        rig.wait(0.2);
        let from_page = rig.asked();
        assert_ne!(from_page, []);
        assert_eq!(from_panel, from_page, "{screen:?}");
    }
}

#[test]
fn it_plays_shuffles_and_adds() {
    let id = collection(CollectionKind::Album, 3).id;
    let (mut rig, _) = albums(State::Playing, WIDE, 3);
    space(&mut rig);
    rig.wait(0.7);
    rig.asked();
    for (button, shuffle) in [("inside play", false), ("inside shuffle", true)] {
        rig.click(button);
        rig.wait(0.1);
        let played = rig.asked();
        let is_played = played.iter().any(|command| {
            matches!(command, Command::PlayCollection { id: it, shuffle: how, .. }
                if *it == id && *how == shuffle)
        });
        assert!(is_played, "{button}: {played:?}");
    }
    rig.click("inside add");
    rig.wait(0.6);
    // The playlists to choose from stand over it, and one Escape closes only them.
    assert!(rig.has("dialog"), "{:?}", rig.keys());
    rig.key(Key::Escape);
    rig.wait(0.6);
    assert!(!rig.has("dialog"));
    assert!(rig.has(PANEL));
}

/// The way back from a page that was opened from the panel is to the cover.
#[test]
fn it_leads_to_the_whole_page_and_to_the_artist() {
    for link in ["inside page", COVER, "by 0"] {
        let (mut rig, key) = albums(State::Playing, WIDE, 3);
        space(&mut rig);
        rig.wait(0.7);
        rig.click(link);
        rig.wait(0.8);
        assert!(!rig.has(PANEL), "{link}");
        assert!(rig.offers("back"), "{link}");
        rig.click("back");
        rig.wait(0.8);
        assert!(!rig.has(PANEL), "{link}");
        assert!(rig.has(&key), "{link}");
    }
}

#[test]
fn what_cannot_be_loaded_says_so_and_is_tried_again() {
    let (mut rig, _) = albums(State::Offline, WIDE, 3);
    space(&mut rig);
    rig.wait(0.7);
    assert!(rig.has(PANEL));
    let request = collection_of(CollectionKind::Album, 3);
    rig.engine.forget();
    rig.click("try again");
    rig.wait(0.1);
    assert_eq!(rig.asked(), [Command::Retry(request)]);
    // There is nothing to play or to add.
    for button in ["inside play", "inside shuffle", "inside add"] {
        assert!(!rig.offers(button), "{button}");
    }
}

#[test]
fn it_waits_and_then_the_songs_are_there() {
    let (mut rig, _) = albums(State::Playing, WIDE, 3);
    let request = collection_of(CollectionKind::Album, 3);
    let whole = rig.engine.now().page(&request).cloned();
    let show = |rig: &Rig, page: Loadable<PageBody>| {
        rig.engine.change(|now| {
            let mut pages = (*now.pages).clone();
            pages.insert(request.clone(), Arc::new(page));
            now.pages = Arc::new(pages);
        });
    };
    show(&rig, Loadable::Loading);
    space(&mut rig);
    rig.wait(0.7);
    assert!(rig.has("inside waiting"));
    assert!(rig.offers("inside play"), "it can be played already");
    assert!(!rig.offers("inside add"));
    let panel = rig.find(PANEL).rect;
    show(&rig, whole.unwrap());
    rig.wait(0.5);
    assert!(rig.has("inside songs"));
    assert!(rig.offers("inside add"));
    assert_eq!(rig.find(PANEL).rect, panel, "nothing jumps");
    // An album without songs says that.
    let Some(Loadable::Ready(PageBody::Album(album))) = rig.engine.now().page(&request).cloned()
    else {
        panic!("no album");
    };
    let mut album = album;
    album.tracks = Arc::default();
    show(&rig, Loadable::Ready(PageBody::Album(album)));
    rig.wait(0.5);
    assert!(rig.says("No songs yet"));
    assert!(!rig.offers("inside play"));
    show(&rig, Loadable::Failed(Problem::Offline));
    rig.wait(0.5);
    assert!(rig.has("inside failed"));
}

/// The keyboard goes round in it: it does not get to the page while it is open.
#[test]
fn the_keyboard_stays_in_it() {
    for screen in [WIDE, NARROW] {
        let (mut rig, _) = albums(State::Playing, screen, 3);
        space(&mut rig);
        rig.wait(0.7);
        rig.key(Key::Down);
        let on = rig.focus().unwrap();
        assert!(on.starts_with("panel song"), "{on}");
        for _ in 0..40 {
            rig.key(Key::Tab);
            let all = rig.elements();
            let on = all.iter().find(|el| el.focused).unwrap();
            assert!(on.path.split('/').any(|part| part == PANEL), "{}", on.path);
        }
    }
}

/// The menu of a group and the glass on its cover open it too, each where it is.
#[test]
fn the_pointer_opens_it_from_the_menu_and_from_the_cover() {
    for screen in [WIDE, NARROW] {
        let (mut rig, key) = albums(State::Playing, screen, 2);
        let (x, y) = rig.place(&key);
        rig.runtime().pointer_move(x, y);
        rig.wait(0.5);
        let (look, play) = (format!("{key} look"), format!("{key} play"));
        let cover = rig.find(&key).rect;
        let [left, _, wide, _] = rig.find(&look).rect;
        let [right, _, _, _] = rig.find(&play).rect;
        assert!(left >= cover[0] + 8.0, "there is room for both");
        // What lies between them opens the page, as all of the cover did.
        let middle = cover[0] + cover[2] * 0.5;
        assert!(left + wide < middle && middle < right, "the middle is free");
        rig.click(&look);
        rig.wait(0.7);
        assert!(rig.has(PANEL));
        // A press beside it closes it and does nothing else.
        rig.asked();
        let panel = rig.find(PANEL).rect;
        let (x, y) = (panel[0] + panel[2] * 0.5, panel[1] - 20.0);
        rig.runtime().pointer_move(x, y);
        rig.runtime().pointer_down(x, y);
        rig.runtime().pointer_up(x, y);
        rig.wait(0.7);
        assert!(!rig.has(PANEL));
        assert!(!rig.offers("back"), "no page was opened");
        assert_eq!(rig.asked(), []);

        let (x, y) = rig.place(&key);
        rig.runtime().secondary_down(x, y);
        rig.runtime().secondary_up(x, y);
        rig.wait(0.5);
        rig.click("menu inside");
        rig.wait(0.7);
        assert!(rig.has(PANEL));
        assert!(!rig.has("menu"));
        rig.key(Key::Escape);
        rig.wait(0.7);
        assert_eq!(rig.focus(), Some(key));
    }
}

#[test]
fn a_page_that_goes_takes_it_along() {
    let (mut rig, _) = albums(State::Playing, WIDE, 3);
    // The last one is the place it stands at.
    for away in ['1', '2', '3'] {
        rig.ctrl(Key::Command('3'));
        rig.rest(0.7);
        hold(&mut rig, "albums Album album3");
        space(&mut rig);
        rig.wait(0.7);
        assert!(rig.has(PANEL));
        rig.ctrl(Key::Command(away));
        rig.wait(0.7);
        assert!(!rig.has(PANEL), "{away}");
    }
}

/// The keys of the music work while it is open.
#[test]
fn the_music_keeps_its_keys() {
    let (mut rig, _) = albums(State::Playing, WIDE, 3);
    space(&mut rig);
    rig.wait(0.7);
    rig.asked();
    rig.ctrl(Key::Right);
    rig.typed("m");
    let asked = rig.asked();
    assert_eq!(asked, [Command::Next, Command::Mute(true)]);
    rig.ctrl(Key::Command('u'));
    rig.wait(0.6);
    assert!(rig.has(PANEL));
}

/// Numbers that look random and are the same in every run.
struct Dice(u32);

impl Dice {
    fn roll(&mut self, below: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) % below
    }
}

/// From any grid, whatever is pressed: one panel at most, and once it is closed the keyboard is on
/// a cover that is there and the page is where it was, unless the panel went to a cover that was
/// out of sight.
fn any_order(scope: &str, screen: Screen, seeds: std::ops::Range<u32>, open: impl Fn(&mut Rig)) {
    let mut opened = 0;
    for seed in seeds {
        let mut rig = Rig::new(State::Playing, screen);
        open(&mut rig);
        let mut dice = Dice(seed);
        let whole = |el: &rune::ElementInfo| {
            let lost = el.rect.iter().zip(el.visible).map(|(of, seen)| of - seen);
            lost.map(f32::abs).fold(0.0, f32::max) < 0.01
        };
        let covers: Vec<String> = {
            let foot = rig.find("player").rect[1];
            let mut all = rig.elements();
            all.retain(|el| {
                let [_, y, _, high] = el.rect;
                el.focusable && whole(el) && y > 80.0 && y + high < foot - 8.0
            });
            let keys = all.into_iter().filter_map(|el| el.key);
            keys.filter(|key| key.starts_with(scope) && !key.contains("Artist"))
                .collect()
        };
        assert!(!covers.is_empty(), "{scope}: {:?}", rig.keys());
        let start = dice.roll(u32::try_from(covers.len()).unwrap()) as usize;
        hold(&mut rig, &covers[start]);
        rig.wait(0.5);
        let before = page(&mut rig);
        let mut was_away = false;
        let mut note = |rig: &mut Rig| {
            let on = rig.focus().unwrap_or_default();
            if on.starts_with(scope) {
                was_away |= !covers.contains(&on);
            }
        };
        let mut steps = Vec::new();
        for _ in 0..14 {
            let key = match dice.roll(8) {
                0..=1 => Key::Text(" ".into()),
                2..=4 => Key::Right,
                5 => Key::Left,
                6 => Key::Down,
                _ => Key::Escape,
            };
            steps.push(format!("{key:?}"));
            let is_open = rig.has(PANEL);
            // Beside the panel the arrows belong to the page.
            if is_open || key == Key::Text(" ".into()) {
                rig.key(key);
                opened += usize::from(!is_open && rig.has(PANEL));
            }
            rig.wait([FRAME, 0.05, 0.3, 0.7][dice.roll(4) as usize]);
            let all = rig.elements();
            let panels = all.iter().filter(|el| el.key.as_deref() == Some(PANEL));
            assert!(panels.count() <= 1, "{steps:?}");
            if !rig.has(PANEL) {
                note(&mut rig);
            }
        }
        for _ in 0..3 {
            if rig.has(PANEL) {
                rig.key(Key::Escape);
                rig.wait(0.7);
            }
        }
        note(&mut rig);
        let said = format!("{scope}, seed {seed}, {steps:?}");
        assert!(!rig.has(PANEL), "{said}");
        let on = rig.focus().unwrap_or_default();
        assert!(on.starts_with(scope), "{said}: the keyboard is on {on:?}");
        let cover = rig.find(&on);
        assert!(cover.visible[2] > 0.0 && cover.visible[3] > 0.0, "{said}");
        if !was_away && covers.contains(&on) {
            let after = page(&mut rig);
            let moved = before
                .iter()
                .find(|(path, rect)| after.get(*path).is_some_and(|now| now != *rect));
            // It may have been to one that was out of sight and back.
            if let Some((path, rect)) = moved {
                assert!(
                    steps.iter().filter(|key| *key == "Right").count() > covers.len() - start - 1
                        || steps.iter().any(|key| key == "Left") && start == 0,
                    "{said}: {path} was at {:?}",
                    rect.map(f32::from_bits)
                );
            }
        }
    }
    assert!(opened > 10, "{scope}: it was opened {opened} times");
}

fn to_albums(rig: &mut Rig) {
    rig.ctrl(Key::Command('3'));
    rig.rest(0.6);
    rig.click("library tabs/2");
    rig.rest(0.6);
}

#[test]
fn whatever_is_pressed_a_wide_grid_is_as_it_was() {
    any_order("albums Album", WIDE, 0..14, to_albums);
}

#[test]
fn whatever_is_pressed_a_narrow_grid_is_as_it_was() {
    any_order("albums Album", NARROW, 20..34, to_albums);
}

#[test]
fn whatever_is_pressed_the_tiles_of_home_are_as_they_were() {
    any_order("tile Album", WIDE, 40..54, |_| {});
}

#[test]
fn whatever_is_pressed_a_shelf_is_as_it_was() {
    any_order("home Mixes OnlinePlaylist", WIDE, 60..70, |rig| {
        rig.reach("home Mixes OnlinePlaylist mix3");
    });
}

#[test]
fn whatever_is_pressed_a_list_of_rows_is_as_it_was() {
    any_order("albums Album", WIDE, 80..90, |rig| {
        rig.engine.change(|now| {
            let mut settings = (*now.settings).clone();
            let layout = sung_model::Layout {
                grid: Some(false),
                ..sung_model::Layout::default()
            };
            settings.apply(Setting::Layout("albums".into(), layout));
            now.settings = settings.into();
        });
        to_albums(rig);
    });
}
