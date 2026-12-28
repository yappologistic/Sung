//! The search page beside what it finds online: matches of one's own, and what was looked for.

use rune::Key;
use sung_model::{
    CollectionId, CollectionKind, Command, Loadable, More, PageBody, PageRequest, SearchFilter,
    SearchResults, Source,
};
use sung_testkit::State;

use crate::rig::{FRAME, MINI_KEYS, NARROW, Rig, Screen, WIDE};
use crate::telling::told;

pub(crate) fn searching(state: State, screen: Screen, words: &str) -> Rig {
    let mut rig = Rig::new(state, screen);
    rig.ctrl(Key::Command('k'));
    rig.wait(0.6);
    rig.typed(words);
    rig.wait(1.0);
    rig
}

/// One's own matches stand over what was found online.
#[test]
fn own_matches_come_first() {
    for screen in [WIDE, NARROW] {
        let mut rig = searching(State::Playing, screen, "glass");
        let own = rig.find("own youtube:song0").rect;
        let tile = rig.find("tile Playlist playlist1").rect;
        let top = rig.find("top result").rect;
        assert!(tile[1] + tile[3] <= own[1], "{tile:?} {own:?}");
        assert!(own[1] + own[3] <= top[1], "{own:?} {top:?}");
    }
}

/// The name of the best match can be read in the narrowest window, and what plays it keeps its own.
#[test]
fn the_best_match_keeps_its_name() {
    let mut rig = searching(State::Playing, Screen::new(360.0, 640.0), "glass");
    let all = rig.elements();
    let mut words = all
        .iter()
        .filter(|el| el.path.contains("top result") && el.text.is_some());
    assert!(words.clone().count() >= 2);
    assert!(words.all(|el| !el.text_cut), "a part of it is cut");
    let play = rig.find("play top result");
    assert_eq!(play.label.as_deref(), Some("Play"));
}

/// They are there while the answer from the network is still awaited, and go with the words.
#[test]
fn own_matches_do_not_wait_for_the_network() {
    let mut rig = searching(State::Offline, WIDE, "glass");
    let own = PageRequest::Own {
        query: "glass".into(),
    };
    let page = sung_testkit::snapshot(State::Playing).pages[&own].clone();
    rig.engine.change(|now| {
        let pages = std::sync::Arc::make_mut(&mut now.pages);
        pages.clear();
        pages.insert(own.clone(), page);
    });
    rig.wait(0.3);
    assert!(rig.has("own youtube:song0"));
    rig.click("clear search");
    rig.wait(0.5);
    assert!(!rig.has("own youtube:song0"));
    assert!(rig.engine.asked().contains(&Command::Close(own)));
}

/// A search for one kind, or in another place, is for that alone.
#[test]
fn own_matches_belong_to_everything_online() {
    let mut rig = searching(State::Playing, WIDE, "glass");
    rig.click("search kinds/1");
    rig.wait(0.5);
    assert!(!rig.has("own youtube:song0"));
}

#[test]
fn one_search_is_forgotten_by_itself() {
    for screen in [WIDE, NARROW] {
        let mut rig = Rig::named("search", screen);
        rig.asked();
        rig.click("forget 1");
        rig.wait(FRAME);
        assert_eq!(rig.asked(), [Command::ForgetSearch("rill".into())]);
        assert!(rig.has("recent 1"), "it was not opened");
    }
}

/// Only the online catalogue has videos. Elsewhere there is no such kind, and one that was
/// chosen before does not stay chosen.
#[test]
fn videos_are_looked_for_online_only() {
    let mut rig = Rig::new(State::Files, WIDE);
    rig.ctrl(Key::Command('k'));
    rig.wait(0.6);
    rig.typed("glass");
    rig.click("search kinds/5");
    rig.wait(0.6);
    let videos = PageRequest::Search {
        query: "glass".into(),
        filter: SearchFilter::Videos,
    };
    assert!(rig.engine.asked().contains(&Command::Open(videos)));
    let place = "search in Local";
    rig.click(place);
    rig.wait(0.6);
    assert!(!rig.has("search kinds/5"));
    let everything = PageRequest::Find {
        source: Source::Local,
        query: "glass".into(),
        filter: SearchFilter::All,
    };
    assert!(rig.engine.asked().contains(&Command::Open(everything)));
}

/// A list of results goes on before its end is in sight.
#[test]
fn results_go_on_as_they_are_scrolled() {
    let mut rig = searching(State::Playing, WIDE, "glass");
    rig.click("search kinds/1");
    let request = PageRequest::Search {
        query: "glass".into(),
        filter: SearchFilter::Songs,
    };
    let show = |rig: &Rig, more| {
        let found = SearchResults {
            tracks: (0..40).map(sung_testkit::track).collect(),
            more,
            ..SearchResults::default()
        };
        let page = std::sync::Arc::new(Loadable::Ready(PageBody::Search(found)));
        rig.engine.change(|now| {
            std::sync::Arc::make_mut(&mut now.pages).insert(request.clone(), page);
        });
    };
    show(&rig, More::There);
    rig.wait(0.5);
    rig.asked();
    let (x, y) = rig.place("main");
    rig.runtime().wheel(x, y, -200.0);
    rig.wait(0.4);
    assert_eq!(rig.asked(), [], "not from the top");
    rig.runtime().wheel(x, y, -1200.0);
    rig.wait(0.6);
    assert_eq!(rig.asked(), [Command::More(request.clone())]);
    show(&rig, More::End);
    rig.wait(0.5);
    assert!(!rig.has("more 40"));
}

/// An address is no words to look for: it is played or opened, by a press or by Enter.
/// What another program hands over is not typed anywhere: it is done at once.
#[test]
fn a_link_from_outside_is_played_or_opened() {
    let visit = |rig: &mut Rig, link: &str| {
        rig.runtime().update(|app, tx| app.visit(link, tx));
        rig.wait(0.8);
    };
    for mini in [false, true] {
        let mut rig = Rig::new(State::Playing, WIDE);
        if mini {
            rig.chord(Key::Command('m'), MINI_KEYS);
        }
        rig.asked();
        visit(&mut rig, "https://youtu.be/dQw4w9WgXcQ");
        assert_eq!(rig.asked(), [Command::PlayLink("dQw4w9WgXcQ".into())]);
        assert_eq!(rig.runtime().state.is_mini(), mini, "a song needs no page");

        visit(&mut rig, "https://music.youtube.com/browse/MPREb_abc");
        let open = CollectionId {
            id: "MPREb_abc".into(),
            kind: CollectionKind::Album,
        };
        assert!(!rig.runtime().state.is_mini() && !rig.has("dialog"));
        let asked = rig.engine.asked();
        assert!(asked.contains(&Command::Open(PageRequest::Collection(open))));
    }
    for link in [
        "https://example.com/a",
        "",
        "https://youtu.be/",
        "\u{202e}\0",
    ] {
        let mut rig = Rig::new(State::Playing, WIDE);
        rig.asked();
        visit(&mut rig, link);
        assert_eq!(rig.asked(), [], "{link:?}");
        assert!(
            rig.has("dialog"),
            "{link:?} does nothing, and nobody says so"
        );
    }
}

/// "--queue LINK" starts the program and hands the link to the engine. The window gets it as well.
#[test]
fn a_link_that_was_ordered_is_not_opened_too() {
    let link = "https://youtu.be/dQw4w9WgXcQ";
    let order = Command::PlayFound {
        words: link.into(),
        queue: true,
    };
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.runtime().update(|app, _| app.begun(Some(&order)));
    rig.asked();
    for wanted in [vec![], vec![Command::PlayLink("dQw4w9WgXcQ".into())]] {
        rig.runtime().update(|app, tx| app.visit(link, tx));
        rig.wait(0.1);
        assert_eq!(rig.asked(), wanted, "once, and a later one is another");
    }
}

#[test]
fn an_address_is_opened_and_not_searched_for() {
    for by_key in [true, false] {
        let song = "https://youtu.be/dQw4w9WgXcQ?si=abc";
        let mut rig = searching(State::Playing, WIDE, song);
        rig.asked();
        let searched = rig.engine.asked().iter().any(|asked| {
            matches!(
                asked,
                Command::Open(PageRequest::Search { .. } | PageRequest::Own { .. })
            )
        });
        assert!(!searched);
        if by_key {
            rig.key(Key::Enter);
        } else {
            rig.click("open link");
        }
        rig.wait(0.1);
        assert_eq!(rig.asked(), [Command::PlayLink("dQw4w9WgXcQ".into())]);
    }
    let id = sung_testkit::collection(CollectionKind::Album, 3).id;
    let mut rig = searching(State::Playing, NARROW, "music.youtube.com/browse/MPREb_abc");
    rig.click("open link");
    rig.wait(0.8);
    let open = CollectionId {
        id: "MPREb_abc".into(),
        ..id
    };
    let asked = Command::Open(PageRequest::Collection(open));
    assert!(rig.engine.asked().contains(&asked));
    assert!(!rig.has("open link"), "the page did not open");
}

fn everything(query: &str) -> PageRequest {
    PageRequest::Search {
        query: query.into(),
        filter: SearchFilter::All,
    }
}

/// A page with a best match, and with songs if it is `whole`.
fn page(best: usize, whole: bool) -> SearchResults {
    let songs = if whole { 4 } else { 0 };
    SearchResults {
        top: Some(sung_testkit::collection(CollectionKind::Artist, best)),
        tracks: (40..40 + songs).map(sung_testkit::track).collect(),
        more: if whole { More::End } else { More::Coming },
        ..SearchResults::default()
    }
}

pub(crate) fn answer(rig: &Rig, query: &str, found: SearchResults) {
    let page = |found| std::sync::Arc::new(Loadable::Ready(PageBody::Search(found)));
    let own = PageRequest::Own {
        query: query.into(),
    };
    rig.engine.change(|now| {
        let pages = std::sync::Arc::make_mut(&mut now.pages);
        pages.insert(own, page(SearchResults::default()));
        pages.insert(everything(query), page(found));
    });
}

/// A search for everything online begins with the letter. Any other waits for a pause, because
/// it cannot say anything before that.
#[test]
fn letters_are_searched_for_at_once() {
    for (kind, is_quick) in [(0, true), (1, false)] {
        let mut rig = searching(State::Playing, WIDE, "a");
        rig.click(&format!("search kinds/{kind}"));
        rig.wait(0.5);
        // Back to the field, whose words are typed over.
        rig.ctrl(Key::Command('k'));
        rig.wait(0.5);
        rig.asked();
        rig.typed("b");
        rig.wait(3.0 * FRAME);
        let is_asked = |rig: &Rig| {
            let asked = rig.engine.asked();
            let search = |asked: &Command| matches!(asked, Command::Open(PageRequest::Search { query, .. }) if query.ends_with('b'));
            asked.iter().any(search)
        };
        assert_eq!(is_asked(&rig), is_quick);
        rig.wait(0.4);
        assert!(is_asked(&rig));
    }
}

/// The best match is there before the rest, and that is not "nothing found".
#[test]
fn a_page_with_only_the_best_match_is_a_page() {
    for screen in [WIDE, NARROW] {
        let mut rig = searching(State::Playing, screen, "a");
        answer(&rig, "a", page(3, false));
        rig.wait(0.5);
        let before = rig.find("top result").rect;
        // It has no number of results yet.
        assert_eq!(told(&mut rig), [""; 0]);
        // It does not move when the songs come.
        answer(&rig, "a", page(3, true));
        rig.wait(0.5);
        assert_eq!(rig.find("top result").rect, before);
        assert!(rig.has("result youtube:song40"));
        assert_eq!(told(&mut rig), ["4 results"]);
    }
}

/// Another letter does not empty a page that is about the same thing.
#[test]
fn a_whole_page_stays_until_another_is_whole_or_about_something_else() {
    let mut rig = searching(State::Playing, WIDE, "a");
    answer(&rig, "a", page(3, true));
    rig.wait(0.5);
    rig.typed("b");
    rig.wait(0.1);
    answer(&rig, "ab", page(3, false));
    rig.wait(0.5);
    assert!(rig.has("result youtube:song40"));
    assert_eq!(told(&mut rig), [""; 0]);
    answer(&rig, "ab", page(3, true));
    rig.wait(0.5);
    assert_eq!(told(&mut rig), ["4 results"]);
    rig.typed("c");
    rig.wait(0.1);
    answer(&rig, "abc", page(5, false));
    rig.wait(0.5);
    assert!(rig.has("top result") && !rig.has("result youtube:song40"));
}

/// The connections are opened while the field comes, and only where they are asked over.
#[test]
fn a_search_is_expected_where_the_field_comes() {
    for (source, times) in [(Source::YouTube, 1), (Source::Local, 0)] {
        let mut rig = Rig::new(State::Files, WIDE);
        rig.ctrl(Key::Command('2'));
        rig.wait(0.5);
        if source == Source::Local {
            rig.click("search in Local");
            rig.wait(0.5);
        }
        rig.ctrl(Key::Command('1'));
        rig.wait(0.5);
        rig.engine.forget();
        rig.ctrl(Key::Command('k'));
        rig.wait(0.5);
        let asked = rig.engine.asked();
        let expected = asked
            .iter()
            .filter(|asked| **asked == Command::ExpectSearch);
        assert_eq!(expected.count(), times, "{source:?}");
    }
}

/// Words that may be meant are offered while others are on screen, and a press searches for them.
#[test]
fn a_likely_word_is_taken_with_a_press() {
    for screen in [WIDE, NARROW] {
        let mut rig = searching(State::Playing, screen, "a");
        answer(&rig, "a", page(3, true));
        rig.wait(0.5);
        assert!(!rig.has("offers"));
        let top = rig.find("top result");
        rig.ctrl(Key::Command('a'));
        rig.typed("ab");
        rig.wait(0.5);
        let words = SearchResults {
            words: ["abbey", "about us"].map(Into::into).into(),
            more: More::Coming,
            ..SearchResults::default()
        };
        answer(&rig, "ab", words);
        rig.wait(0.5);
        assert!(rig.says("abbey") && rig.says("about us"));
        assert_eq!(rig.find("top result").label, top.label, "the old ones stay");
        rig.click("offer 1");
        rig.wait(0.1);
        let asked = Command::Open(everything("about us"));
        assert!(rig.engine.asked().contains(&asked));
    }
}
