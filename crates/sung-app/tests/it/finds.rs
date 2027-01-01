//! Podcasts, and following whoever is worth it.

use std::sync::Arc;

use rune::Key;
use sung_model::{Collection, Command, Find, PageBody, PageRequest, SearchFilter, Setting};
use sung_testkit::State;

use crate::rig::{NARROW, Rig, Screen, WIDE};
use crate::scenes::{SCENES, Scene};

const SHOW: &str = "home New episodes OnlinePlaylist MPSPPLshow0";
const TALL: Screen = Screen::new(1200.0, 1600.0);

/// At the page of a podcast that is followed.
fn podcast(screen: Screen) -> Rig {
    let mut rig = Rig::new(State::Following, screen);
    rig.click(SHOW);
    rig.wait(0.8);
    rig.asked();
    rig
}

/// Whether something with these words can be heard by whoever does not see.
fn told(rig: &mut Rig, words: &str) -> bool {
    let tree = rig.runtime().accessibility_tree();
    tree.nodes
        .iter()
        .any(|(_, node)| node.label().is_some_and(|label| label == words))
}

/// All that is written.
fn all_words(rig: &mut Rig) -> String {
    let all = rig.elements();
    all.into_iter().filter_map(|el| el.text).collect()
}

/// The pages opened since the last time.
fn opened(rig: &Rig) -> Vec<PageRequest> {
    let asked = rig.engine.asked().clone();
    rig.engine.forget();
    let opened = asked.into_iter().filter_map(|command| match command {
        Command::Open(page) => Some(page),
        _ => None,
    });
    opened.collect()
}

#[test]
fn an_episode_says_when_it_came_and_what_was_heard() {
    let mut rig = podcast(TALL);
    for words in [
        "The lamp that never went out, 5h ago · 47 min left",
        "Fog, bells and other instruments, 3d ago · 1 h 4 min",
        "Who paints the sea wall?, Dec 12 · Heard",
    ] {
        assert!(told(&mut rig, words), "{words}");
    }
}

#[test]
fn a_press_on_an_episode_plays_it_and_those_after_it() {
    let mut rig = podcast(TALL);
    rig.click("episode 1 episode1");
    let asked = rig.asked();
    let [Command::PlayFrom { tracks, start, .. }] = &asked[..] else {
        panic!("{asked:?}");
    };
    assert_eq!((tracks.len(), *start), (18, 1));
}

#[test]
fn all_that_is_said_about_an_episode_can_be_read() {
    for screen in [WIDE, NARROW] {
        let mut rig = podcast(screen);
        rig.click("episode 0 episode0/about");
        rig.wait(0.5);
        assert!(all_words(&mut rig).contains("12:40 The stairs"));
        assert_eq!(rig.focus().as_deref(), Some("close about"));
        assert_eq!(rig.asked(), [], "it is only read, not played");
        rig.key(Key::Escape);
        rig.wait(0.5);
        assert!(!rig.has("close about"));
    }
}

/// The kinds of a search: podcasts are one of them, and can be read in a narrow window too.
#[test]
fn podcasts_are_a_kind_of_result() {
    for screen in [WIDE, NARROW] {
        let mut rig = Rig::new(State::Playing, screen);
        rig.ctrl(Key::Command('k'));
        rig.wait(0.5);
        rig.typed("glass");
        rig.click("search kinds/6");
        rig.wait(1.0);
        let wanted = PageRequest::Search {
            query: "glass".into(),
            filter: SearchFilter::Podcasts,
        };
        assert!(opened(&rig).contains(&wanted));
        assert!(rig.says("Slow Harbours") && rig.says("The lamp that never went out"));
        assert!(!rig.says("--:--"), "a length that nobody knows");
        let all = rig.elements();
        let kinds = all.iter().filter(|el| el.path.contains("search choice"));
        let kinds: Vec<_> = kinds.filter(|el| el.text.is_some()).collect();
        assert!(kinds.len() >= 7, "{kinds:?}");
        assert!(kinds.iter().all(|el| !el.text_cut), "{screen:?}");
    }
}

/// In a window too narrow for all kinds the one that was chosen is always there.
#[test]
fn the_kind_that_was_chosen_stays_in_the_narrowest_window() {
    let mut rig = Rig::new(State::Playing, Screen::new(360.0, 640.0));
    rig.ctrl(Key::Command('k'));
    rig.wait(0.5);
    assert!(rig.says("Videos") && !rig.says("Podcasts") && !rig.has("search kinds/6"));
    rig.engine.forget();
    // As after a wider window was made narrow.
    let mut rig = Rig::new(State::Playing, NARROW);
    rig.ctrl(Key::Command('k'));
    rig.wait(0.5);
    rig.click("search kinds/6");
    rig.runtime().set_viewport((360.0, 640.0), 1.0);
    rig.engine.change(|_| {});
    rig.wait(0.5);
    assert!(rig.says("Podcasts") && !rig.says("Videos"));
    assert_eq!(rig.is_on("search kinds/5"), Some(true));
}

/// The button follows and stops, says which, and is there for artists and podcasts only.
#[test]
fn follow_is_a_switch_on_the_page() {
    let mut rig = podcast(TALL);
    let show = rig.engine.now().follows.groups[0].clone();
    assert_eq!(rig.is_on("follow"), Some(true));
    rig.click("follow");
    assert_eq!(rig.asked(), [Command::Follow(show.clone(), false)]);
    rig.engine
        .change(|now| Arc::make_mut(&mut now.follows).groups = Arc::default());
    rig.wait(0.5);
    assert_eq!(rig.is_on("follow"), Some(false));
    rig.click("follow");
    assert_eq!(rig.asked(), [Command::Follow(show, true)]);

    let mut rig = Rig::named("artist", TALL);
    assert_eq!(
        rig.is_on("follow"),
        Some(false),
        "an artist can be followed"
    );
    for scene in ["album", "playlist"] {
        assert!(!Rig::named(scene, TALL).has("follow"), "{scene}");
    }
}

/// The new things of those who are followed stand on Home, and nothing stands there without them.
#[test]
fn home_shows_what_is_new() {
    let shelves = ["New episodes", "New from your artists"];
    let mut rig = Rig::new(State::Following, TALL);
    rig.wait(0.5);
    assert!(shelves.iter().all(|name| rig.says(name)));
    let mut rig = Rig::new(State::Playing, TALL);
    rig.wait(0.5);
    assert!(!shelves.iter().any(|name| rig.says(name)));
}

/// Of an artist's albums and the podcasts, each card leads where it says.
#[test]
fn a_new_episode_leads_to_its_podcast() {
    let mut rig = Rig::new(State::Following, TALL);
    rig.click(SHOW);
    rig.wait(0.5);
    let now = rig.engine.now().clone();
    let show: &Collection = &now.follows.groups[0];
    let page = PageRequest::Collection(show.id.clone());
    assert!(opened(&rig).contains(&page));
    let Some(sung_model::Loadable::Ready(PageBody::Playlist(list))) = now.page(&page) else {
        panic!()
    };
    assert!(list.show.is_some());
    assert!(rig.has("about show"));
}

#[test]
fn how_often_a_song_was_played_is_shown_when_that_is_wished() {
    for (scene, row) in [
        ("album", "song youtube:song0"),
        ("artist", "song youtube:song0"),
    ] {
        let mut rig = Rig::named(scene, WIDE);
        assert!(!rig.says("2.4B plays"), "{scene}");
        rig.asked();
        rig.click("page more");
        rig.wait(0.6);
        rig.click("menu plays");
        let choice = Setting::Finds(Find::Plays(true));
        assert_eq!(rig.asked(), [Command::Set(choice)], "{scene}");
        rig.engine.change(|now| {
            let mut settings = (*now.settings).clone();
            settings.finds.plays = true;
            now.settings = settings.into();
        });
        rig.wait(0.5);
        assert!(rig.has(row) && rig.says("2.4B plays"), "{scene}");
        let mut rig = Rig::scene(
            &Scene {
                set: |settings| settings.finds.plays = true,
                ..*SCENES.iter().find(|has| has.name == scene).unwrap()
            },
            NARROW,
        );
        rig.wait(0.5);
        let short = rig.elements().into_iter().filter_map(|el| el.text);
        assert!(
            short.into_iter().any(|text| text.contains("2.4B")),
            "{scene}"
        );
    }
}
