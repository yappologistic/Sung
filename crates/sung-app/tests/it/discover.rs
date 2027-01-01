//! Discover: when it is asked for, and what a press on it does.

use std::sync::Arc;

use rune::Key;
use sung_model::{
    Command, EVERYWHERE, Explore, Explored, Find, Loadable, PageBody, PageRequest, Problem, Setting,
};
use sung_testkit::State;

use crate::rig::{NARROW, Rig, Screen, WIDE};

const TALL: Screen = Screen::new(1200.0, 2400.0);

fn front() -> PageRequest {
    PageRequest::Explore(Explore::Front)
}

fn charts(country: &str) -> PageRequest {
    PageRequest::Explore(Explore::Charts(country.into()))
}

/// The pages opened and closed since the last time.
fn moved(rig: &Rig) -> (Vec<PageRequest>, Vec<PageRequest>) {
    let asked = rig.engine.asked().clone();
    rig.engine.forget();
    let (mut opened, mut closed) = (Vec::new(), Vec::new());
    for command in asked {
        match command {
            Command::Open(PageRequest::Explore(what)) => opened.push(PageRequest::Explore(what)),
            Command::Close(PageRequest::Explore(what)) => closed.push(PageRequest::Explore(what)),
            _ => {}
        }
    }
    (opened, closed)
}

/// At Discover, in a window high enough for all of it.
fn discover(screen: Screen) -> Rig {
    let mut rig = Rig::new(State::Playing, screen);
    rig.ctrl(Key::Command('4'));
    rig.wait(0.8);
    rig
}

/// Nothing of it is loaded before somebody goes there or after they have left.
#[test]
fn it_is_asked_for_only_while_it_is_shown() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.wait(1.0);
    assert_eq!(moved(&rig), (vec![], vec![]));
    rig.ctrl(Key::Command('4'));
    rig.wait(0.5);
    let (opened, _) = moved(&rig);
    assert_eq!(opened.len(), 2, "{opened:?}");
    assert!(opened.contains(&front()) && opened.contains(&charts(EVERYWHERE)));
    rig.ctrl(Key::Command('1'));
    rig.wait(0.5);
    let (opened, closed) = moved(&rig);
    assert_eq!((opened.len(), closed.len()), (0, 2));
}

#[test]
fn another_country_is_a_setting_and_its_charts_are_asked_for() {
    let mut rig = discover(TALL);
    moved(&rig);
    rig.click("charts country");
    rig.wait(0.5);
    assert_eq!(rig.is_on("country ZZ"), Some(true));
    rig.click("country AR");
    rig.wait(0.5);
    let choice = Setting::Finds(Find::Country("AR".into()));
    assert_eq!(rig.asked(), [Command::Set(choice.clone())]);
    rig.engine.change(|now| {
        let mut settings = (*now.settings).clone();
        settings.apply(choice);
        now.settings = settings.into();
    });
    rig.wait(0.5);
    let (opened, closed) = moved(&rig);
    assert_eq!(
        (opened, closed),
        (vec![charts("AR")], vec![charts(EVERYWHERE)])
    );
    assert!(rig.says("Argentina"));
}

#[test]
fn a_song_of_the_chart_plays_the_chart_from_there() {
    let mut rig = discover(TALL);
    rig.asked();
    rig.click("chart song youtube:song2");
    let asked = rig.asked();
    let [Command::PlayFrom { tracks, start, .. }] = &asked[..] else {
        panic!("{asked:?}");
    };
    assert_eq!(
        (tracks.len(), *start),
        (16, 2),
        "all of them, not those shown"
    );
}

#[test]
fn a_video_plays_and_the_others_follow() {
    let mut rig = discover(TALL);
    rig.asked();
    rig.click("new video youtube:song1");
    let asked = rig.asked();
    let [Command::PlayFrom { tracks, start, .. }] = &asked[..] else {
        panic!("{asked:?}");
    };
    assert_eq!((tracks.len(), *start), (12, 1));
}

/// A tile leads to its page, and back to where it was, with the keyboard alone.
#[test]
fn a_mood_opens_its_page_and_back_returns_to_it() {
    let mut rig = discover(TALL);
    for _ in 0..60 {
        if rig.focus().is_some_and(|at| at.starts_with("mood ")) {
            break;
        }
        rig.key(Key::Tab);
    }
    // One tile down in the field, and not to its next column.
    rig.key(Key::Down);
    assert_eq!(rig.focus().as_deref(), Some("mood mood1"));
    moved(&rig);
    rig.key(Key::Enter);
    rig.wait(0.5);
    let mood = PageRequest::Explore(Explore::Mood("mood1".into()));
    assert!(moved(&rig).0.contains(&mood));
    assert!(rig.says("Feel good"));
    rig.key(Key::Escape);
    rig.wait(0.5);
    assert_eq!(rig.focus().as_deref(), Some("mood mood1"));
}

/// Whether an artist rises is told in words as well.
#[test]
fn ranks_are_told() {
    let mut rig = discover(TALL);
    let tree = rig.runtime().accessibility_tree();
    let told = |words: &str| {
        tree.nodes
            .iter()
            .any(|(_, node)| node.label() == Some(words))
    };
    for words in ["Number 1, rising", "Number 2", "Number 3, falling"] {
        assert!(told(words), "{words}");
    }
}

/// One half may fail or be empty while the other is there.
#[test]
fn the_parts_stand_by_themselves() {
    let mut rig = discover(TALL);
    rig.engine.change(|now| {
        let page = Arc::new(Loadable::Failed(Problem::Offline));
        Arc::make_mut(&mut now.pages).insert(charts(EVERYWHERE), page);
    });
    rig.wait(0.5);
    assert!(rig.has("mood mood0") && rig.has("try again"));
    rig.asked();
    rig.click("try again");
    assert_eq!(rig.asked(), [Command::Retry(charts(EVERYWHERE))]);
    rig.engine.change(|now| {
        let nothing = Explored::Charts(Arc::default());
        let page = Arc::new(Loadable::Ready(PageBody::Explored(nothing)));
        Arc::make_mut(&mut now.pages).insert(charts(EVERYWHERE), page);
    });
    rig.wait(0.5);
    assert!(rig.says("No charts for this country today"));
    assert!(rig.has("mood mood0") && rig.has("new video youtube:song0"));
}

/// The way back to the cover that was pressed, along its row and down the page.
#[test]
fn a_cover_is_found_again_where_it_was_left() {
    for screen in [WIDE, NARROW] {
        let mut rig = discover(screen);
        rig.click("new album Album album1");
        rig.wait(0.8);
        assert!(!rig.has("moods strip"));
        rig.click("back");
        rig.wait(0.8);
        assert!(rig.has("new album Album album1"), "{screen:?}");
    }
}

/// A page that asks for more large covers than are kept would load them for as long as it is open,
/// and be built each time one comes.
#[test]
fn it_comes_to_rest_and_scrolls_without_being_built() {
    for key in ['1', '4'] {
        let mut rig = Rig::new(State::Large, WIDE);
        rig.ctrl(Key::Command(key));
        rig.wait(2.0);
        let before = rig.runtime().present_view_commits();
        rig.wait(1.0);
        assert_eq!(
            rig.runtime().present_view_commits(),
            before,
            "{key} at rest"
        );
        rig.runtime().pointer_move(600.0, 400.0);
        rig.runtime().wheel(600.0, 400.0, -700.0);
        rig.wait(0.8);
        let built = rig.runtime().present_view_commits() - before;
        assert!(built < 25, "{key}: built {built} times in 48 frames");
    }
}
