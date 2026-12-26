//! Home: the shelves of the person's own, and moods.

use std::sync::Arc;

use rune::{Key, Mods};
use sung_model::{
    CollectionKind, Command, Edit, Loadable, PageBody, PageRequest, SearchFilter, Setting,
    Settings, Shelf, Source, StartPage,
};
use sung_testkit::State;

use crate::rig::{FRAME, NARROW, Rig, Screen, WIDE};
use crate::scenes::Scene;

const TALL: Screen = Screen::new(1200.0, 2400.0);

/// The keys of the shelves from the top.
fn shelves(rig: &mut Rig) -> Vec<String> {
    let mut found: Vec<(f32, String)> = Vec::new();
    for el in rig.elements() {
        let Some(key) = el.key.clone() else { continue };
        if let Some(name) = key
            .strip_prefix("home ")
            .and_then(|key| key.strip_suffix(" strip"))
        {
            found.push((el.rect[1], name.to_owned()));
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, name)| name).collect()
}

/// Pinned first, mixes last, and what the engine found between them. Without an answer the own
/// ones are there all the same.
#[test]
fn own_shelves_stand_around_what_was_found() {
    let mut rig = Rig::new(State::Playing, TALL);
    let all = shelves(&mut rig);
    assert_eq!(all.first().map(String::as_str), Some("Pinned"));
    assert_eq!(all.last().map(String::as_str), Some("Your mixes"));
    assert!(all.len() > 3, "{all:?}");
    let mut rig = Rig::new(State::Offline, TALL);
    assert_eq!(shelves(&mut rig), ["Pinned", "Your mixes"]);
    assert!(!rig.has("mood Focus"), "they are looked for online");
}

/// What is pinned does not move or blink when the rest arrives, and neither does its cover.
#[test]
fn what_is_pinned_keeps_still_while_the_rest_arrives() {
    let mut rig = Rig::new(State::Playing, TALL);
    let page = rig.engine.now().pages[&PageRequest::Home].clone();
    rig.engine.change(|now| {
        Arc::make_mut(&mut now.pages).remove(&PageRequest::Home);
    });
    rig.wait(1.0);
    assert_eq!(shelves(&mut rig), ["Pinned"]);
    let card = |rig: &mut Rig| {
        let el = rig.find("home Pinned Album album2");
        let [x, y, w, h] = el.rect;
        let covers: Vec<_> = rig
            .elements()
            .into_iter()
            .filter(|el| (x..x + w).contains(&el.rect[0]) && (y..y + h).contains(&el.rect[1]))
            .filter_map(|el| {
                let picture = el.key.filter(|key| key.starts_with("picture "))?;
                Some((picture, el.opacity, el.exiting))
            })
            .collect();
        (el.rect, el.exiting, covers)
    };
    let begin = std::time::Instant::now();
    while !matches!(&card(&mut rig).2[..], [(_, 1.0, false)]) {
        assert!(begin.elapsed().as_secs() < 10, "{:?}", card(&mut rig));
        rig.wait(FRAME);
    }
    let before = card(&mut rig);
    rig.engine.change(|now| {
        Arc::make_mut(&mut now.pages).insert(PageRequest::Home, page);
    });
    for _ in 0..40 {
        rig.wait(FRAME);
        assert_eq!(card(&mut rig), before);
    }
    assert!(shelves(&mut rig).len() > 3);
}

/// Has the engine find other shelves for Home.
fn find_others(rig: &Rig, change: impl FnOnce(&mut Vec<Shelf>)) {
    rig.engine.change(|now| {
        let pages = Arc::make_mut(&mut now.pages);
        let page = pages.get(&PageRequest::Home).cloned();
        let Some(Loadable::Ready(PageBody::Home(shelves))) = page.as_deref() else {
            panic!("Home is there");
        };
        let mut shelves = shelves.to_vec();
        change(&mut shelves);
        let page = Loadable::Ready(PageBody::Home(shelves.into()));
        pages.insert(PageRequest::Home, page.into());
    });
}

/// Everything of the page that is in sight, and where.
fn sight(rig: &mut Rig) -> Vec<(String, [f32; 4])> {
    let seen = |el: rune::ElementInfo| {
        // How far the list goes beneath the window is not seen.
        let key = el
            .key
            .filter(|key| key.starts_with("home ") && key != "home shelves")?;
        (el.rect[1] < WIDE.size.1).then_some((key, el.rect))
    };
    rig.elements().into_iter().filter_map(seen).collect()
}

/// The site names other things each time it is asked, and it is asked at every start. What
/// somebody looks at stays, and what is new comes beneath it. Once they were elsewhere, the page is
/// the new one.
#[test]
fn a_new_home_leaves_what_is_in_sight_alone() {
    let mut rig = Rig::new(State::Playing, WIDE);
    let (before, all) = (sight(&mut rig), shelves(&mut rig));
    assert!(before.len() > 8, "{before:?}");
    let mut cards = Vec::new();
    find_others(&rig, |shelves| {
        for shelf in &mut *shelves {
            let id = &shelf.items[0].id;
            cards.push((
                shelf.title.to_string(),
                format!("shelf {:?} {}", id.kind, id.id),
            ));
            shelf.title = format!("New {}", shelf.title).into();
        }
    });
    for _ in 0..30 {
        rig.wait(FRAME);
        assert_eq!(sight(&mut rig), before);
    }
    // One that stands opens as it is shown.
    let old = all.iter().find(|name| *name != "Pinned").unwrap();
    rig.click(&format!("home {old} all"));
    rig.wait(0.8);
    let (_, card) = cards.iter().find(|(title, _)| title == old).unwrap();
    assert!(rig.has(card), "{card} in {:?}", rig.keys());
    rig.click("back");
    rig.wait(0.8);
    assert_eq!(sight(&mut rig), before);
    // Another answer does not add to what stands.
    find_others(&rig, |shelves| shelves.truncate(1));
    rig.wait(1.0);
    assert_eq!(sight(&mut rig), before);
    rig.click("rail Library");
    rig.wait(0.8);
    rig.click("rail Home");
    rig.wait(1.0);
    let now = shelves(&mut rig);
    assert!(!now.contains(old), "{now:?}");
    assert!(now.iter().any(|name| name.starts_with("New ")), "{now:?}");
}

/// Below what is in sight the new page is there at once.
#[test]
fn a_new_home_is_there_beneath_what_is_in_sight() {
    let mut rig = Rig::new(State::Playing, TALL);
    let before = shelves(&mut rig);
    find_others(&rig, |shelves| {
        let mut new = shelves[0].clone();
        new.title = "New".into();
        shelves.insert(0, new);
    });
    rig.wait(1.0);
    let now = shelves(&mut rig);
    let (stood, came) = now.split_at(before.len());
    assert_eq!(stood, before, "all of them were in sight");
    assert_eq!(came, ["New"]);
}

/// Only what the site chose stands. What is the person's own is never behind what they did.
#[test]
fn what_is_unpinned_goes_while_others_stand() {
    let mut rig = Rig::new(State::Playing, WIDE);
    find_others(&rig, Vec::clear);
    rig.wait(0.5);
    assert!(shelves(&mut rig).len() > 2, "they stand");
    assert!(rig.has("home Pinned"));
    rig.engine
        .change(|now| Arc::make_mut(&mut now.library).pins = Arc::default());
    rig.wait(1.0);
    assert!(!rig.has("home Pinned"));
}

/// Whoever hides a shelf sees it go, also one that stood.
#[test]
fn a_shelf_that_stands_can_be_hidden() {
    let mut rig = Rig::new(State::Playing, WIDE);
    find_others(&rig, Vec::clear);
    rig.wait(0.5);
    let old = shelves(&mut rig).swap_remove(1);
    let hide = Command::Set(Setting::HomeHidden((&*old).into(), true));
    obey(&rig, vec![hide]);
    rig.wait(1.0);
    assert!(!shelves(&mut rig).contains(&old));
}

/// All of a shelf of one's own opens like any other.
#[test]
fn an_own_shelf_opens_whole() {
    let mut rig = Rig::new(State::Offline, TALL);
    rig.click("home Your mixes all");
    rig.wait(0.8);
    assert!(rig.has("shelf Playlist mix:rediscover"), "{:?}", rig.keys());
}

#[test]
fn a_group_is_pinned_and_unpinned_from_its_menu() {
    for (kind, n, pins) in [
        (CollectionKind::Album, 4, true),
        (CollectionKind::Album, 2, false),
    ] {
        let mut rig = Rig::new(State::Playing, WIDE);
        let group = sung_testkit::collection(kind, n);
        let (x, y) = rig.place(&format!("tile Album {}", group.id.id));
        rig.runtime().secondary_down(x, y);
        rig.runtime().secondary_up(x, y);
        rig.wait(0.6);
        rig.asked();
        rig.click("menu pin");
        rig.wait(FRAME);
        let asked = rig.asked();
        let found = asked.iter().any(|asked| {
            matches!(asked, Command::Edit(Edit::Pin(found, on)) if found.id == group.id && *on == pins)
        });
        assert!(found, "{asked:?}");
    }
}

/// A mood looks for songs, and what was looked for stands in the field.
#[test]
fn a_mood_looks_for_songs() {
    for screen in [TALL, Screen::new(NARROW.size.0, 2400.0)] {
        let mut rig = Rig::new(State::Playing, screen);
        rig.asked();
        rig.click("mood Focus");
        rig.wait(0.6);
        let wanted = PageRequest::Search {
            query: "instrumental focus".into(),
            filter: SearchFilter::Songs,
        };
        assert!(rig.engine.asked().contains(&Command::Open(wanted)));
        assert_eq!(
            rig.find("search").text.as_deref(),
            Some("instrumental focus")
        );
    }
}

/// The titles in the dialog from the top.
fn listed(rig: &mut Rig) -> Vec<String> {
    let mut found: Vec<(f32, String)> = Vec::new();
    for el in rig.elements() {
        let key = el.key.unwrap_or_default();
        if let Some(title) = key.strip_prefix("shelf row ") {
            found.push((el.rect[1], title.to_owned()));
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, title)| title).collect()
}

fn titles(asked: &[Command]) -> Vec<String> {
    match asked {
        [Command::Set(Setting::HomeOrder(order))] => {
            order.iter().map(ToString::to_string).collect()
        }
        other => panic!("{other:?}"),
    }
}

/// Does in the engine's place what was asked for.
fn obey(rig: &Rig, asked: Vec<Command>) {
    rig.engine.change(|now| {
        let mut settings = (*now.settings).clone();
        for command in asked {
            if let Command::Set(setting) = command {
                settings.apply(setting);
            }
        }
        now.settings = settings.into();
    });
}

#[test]
fn a_shelf_is_put_elsewhere_with_its_grip_and_with_the_keys() {
    for screen in [WIDE, NARROW] {
        let mut rig = Rig::named("arrange", screen);
        let before = listed(&mut rig);
        assert_eq!(before[0], "Pinned");
        assert!(before.len() >= 4, "{before:?}");
        // Two rows down and a little.
        let (x, y) = rig.place("shelf Pinned/grip");
        let row = rig.find("shelf row Pinned").rect;
        rig.runtime().pointer_move(x, y);
        rig.runtime().pointer_down(x, y);
        for part in 1..=12_u8 {
            let by = f32::from(part) * 10.0;
            rig.runtime().pointer_move(x, y + by);
            rig.wait(FRAME);
            let at = rig.find("shelf row Pinned").rect[1] - row[1];
            assert!((at - by).abs() < 1.5, "the pointer is at {by}, it at {at}");
        }
        assert_eq!(rig.asked(), [], "it is not put down yet");
        rig.runtime().pointer_up(x, y + 120.0);
        rig.wait(FRAME);
        let mut wanted = before;
        wanted[..3].rotate_left(1);
        let asked = rig.asked();
        assert_eq!(titles(&asked), wanted);
        rig.wait(1.0);
        assert_eq!(listed(&mut rig), wanted, "before the engine says so");
        let lies = rig.find("shelf row Pinned").rect;
        obey(&rig, asked);
        rig.wait(1.0);
        assert_eq!(rig.find("shelf row Pinned").rect, lies);
        // Without a pointer.
        rig.key(Key::Tab);
        for _ in 0..20 {
            if rig.focus().as_deref() == Some(&*format!("shelf {}", wanted[0])) {
                break;
            }
            rig.key(Key::Tab);
        }
        let alt = Mods {
            alt: true,
            ..Mods::default()
        };
        rig.chord(Key::Up, alt);
        assert_eq!(rig.asked(), [], "it is the first");
        rig.chord(Key::Down, alt);
        wanted.swap(0, 1);
        let asked = rig.asked();
        assert_eq!(titles(&asked), wanted);
        obey(&rig, asked);
        rig.wait(0.5);
        assert_eq!(listed(&mut rig), wanted);
        // It takes the keyboard with it.
        assert_eq!(rig.focus(), Some(format!("shelf {}", wanted[1])));
        rig.click("done");
        rig.ctrl(Key::Command('1'));
        rig.wait(0.5);
    }
}

/// Taken by the grip and given back with Escape, or dropped where it was, nothing is asked.
#[test]
fn a_shelf_that_is_put_back_changes_nothing() {
    let mut rig = Rig::named("arrange", WIDE);
    let before = listed(&mut rig);
    let (x, y) = rig.place("shelf Pinned/grip");
    rig.runtime().pointer_move(x, y);
    rig.runtime().pointer_down(x, y);
    for by in [30.0, 90.0, 40.0, 10.0] {
        rig.runtime().pointer_move(x, y + by);
        rig.wait(0.1);
    }
    rig.runtime().pointer_up(x, y + 10.0);
    rig.wait(1.0);
    assert_eq!(rig.asked(), []);
    assert_eq!(listed(&mut rig), before);
}

#[test]
fn home_shows_what_is_wanted_in_the_order_it_was_put_in() {
    let mut rig = Rig::named("arrange", TALL);
    let all = listed(&mut rig);
    rig.click("shelf Your mixes");
    let asked = rig.asked();
    assert_eq!(
        asked,
        [Command::Set(Setting::HomeHidden("Your mixes".into(), true))]
    );
    obey(&rig, asked);
    rig.wait(0.5);
    // It stays in the dialog, or nobody could show it again.
    assert_eq!(listed(&mut rig), all);
    for (title, hide) in [("Your mixes", false), ("Pinned", true)] {
        rig.click(&format!("shelf {title}"));
        let asked = Command::Set(Setting::HomeHidden(title.into(), hide));
        assert_eq!(rig.asked(), [asked]);
    }
    let order: Vec<Arc<str>> = all.iter().rev().map(|title| (&**title).into()).collect();
    obey(&rig, vec![Command::Set(Setting::HomeOrder(order))]);
    rig.key(Key::Escape);
    rig.wait(0.5);
    rig.click("back");
    rig.wait(1.0);
    let mut wanted = all;
    wanted.reverse();
    wanted.retain(|title| title != "Your mixes");
    assert_eq!(shelves(&mut rig), wanted);
    // All of it can be taken back.
    let mut rig = Rig::named("arrange", TALL);
    assert!(!rig.offers("reset"), "there is nothing to take back");
    obey(
        &rig,
        vec![Command::Set(Setting::HomeHidden("Pinned".into(), true))],
    );
    rig.wait(0.2);
    rig.click("reset");
    assert_eq!(rig.asked(), [Command::Set(Setting::HomeReset)]);
}

/// Somebody who wants no shelves is not somebody who never played anything.
#[test]
fn home_without_shelves_keeps_its_moods() {
    let mut rig = Rig::new(State::Playing, TALL);
    let hide = |title: &String| Command::Set(Setting::HomeHidden((&**title).into(), true));
    let all = shelves(&mut rig);
    obey(&rig, all.iter().map(hide).collect());
    rig.engine.change(|now| {
        let mut library = (*now.library).clone();
        library.recent = Arc::default();
        now.library = library.into();
    });
    rig.wait(1.0);
    assert_eq!(shelves(&mut rig), [""; 0]);
    assert!(rig.has("mood Focus") && !rig.has("first steps"));
}

#[test]
fn it_opens_where_it_was_told_to() {
    let page = |state: State, start: StartPage| {
        let scene = Scene {
            name: "",
            state,
            set: |_| {},
            steps: &[],
        };
        let set: fn(&mut Settings) = match start {
            StartPage::Home => |now| now.start = StartPage::Home,
            StartPage::Files => |now| now.start = StartPage::Files,
            StartPage::Server => |now| now.start = StartPage::Server,
            StartPage::Liked => |now| now.start = StartPage::Liked,
        };
        let mut rig = Rig::scene(&Scene { set, ..scene }, WIDE);
        let title = rig.find("page title").text.unwrap_or_default();
        let back = rig.offers("back");
        if back {
            rig.click("back");
            rig.wait(0.8);
            assert_eq!(rig.find("page title").text.as_deref(), Some("Library"));
        }
        (title, back)
    };
    let told = |title: &str, back: bool| (title.to_owned(), back);
    assert_eq!(
        page(State::Files, StartPage::Home),
        told("Jump back in", false)
    );
    assert_eq!(
        page(State::Files, StartPage::Files),
        told("This computer", true)
    );
    assert!(page(State::Server, StartPage::Server).1);
    // A server has not answered yet when the window opens.
    assert!(page(State::ServerConnecting, StartPage::Server).1);
    // That page has its name beside its cover.
    let mut rig = Rig::scene(
        &Scene {
            name: "",
            state: State::Playing,
            set: |now| now.start = StartPage::Liked,
            steps: &[],
        },
        WIDE,
    );
    assert!(rig.says("Liked songs") && rig.offers("back"));
    // What is not there cannot be opened.
    for (state, start, title) in [
        (State::Playing, StartPage::Server, "Jump back in"),
        (State::Empty, StartPage::Liked, "Home"),
    ] {
        assert_eq!(page(state, start), told(title, false));
    }
}

/// A page that is opened while its server connects is there when the server is.
#[test]
fn a_start_on_a_server_waits_for_it() {
    let scene = Scene {
        name: "",
        state: State::ServerConnecting,
        set: |now| now.start = StartPage::Server,
        steps: &[],
    };
    let mut rig = Rig::scene(&scene, WIDE);
    let wanted = |command: &Command| {
        matches!(command, Command::Open(PageRequest::Browse { source, .. })
            if matches!(source, Source::Subsonic | Source::Jellyfin))
    };
    let filled = |key: &String| key.starts_with("Subsonic list ");
    assert!(!rig.keys().iter().any(filled), "it had answered already");
    let there = sung_testkit::snapshot(State::Server);
    rig.engine.change(|now| {
        now.sources = there.sources;
        now.pages = there.pages;
    });
    rig.wait(1.0);
    assert!(rig.engine.asked().iter().any(wanted));
    assert!(rig.keys().iter().any(filled), "{:?}", rig.keys());
    // It can be chosen while it connects.
    let mut rig = Rig::new(State::ServerConnecting, TALL);
    rig.ctrl(Key::Command(','));
    rig.wait(0.8);
    rig.asked();
    rig.click("set Start page/1");
    let start = Setting::Start(StartPage::Server);
    assert_eq!(rig.asked(), [Command::Set(start)]);
}
