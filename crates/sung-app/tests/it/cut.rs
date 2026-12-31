//! What the app itself says is never cut short: nobody can read the rest anywhere.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sung_app::Engine;
use sung_model::{CollectionKind, Fact, Loadable, PageBody};

use crate::rig::{Rig, Screen};
use crate::scenes::SCENES;
use sung_testkit::State;

/// The names of songs, people, lists, curves and fonts, which may be as long as they like.
fn names(rig: &Rig) -> BTreeSet<String> {
    let now = rig.engine.now();
    let mut names = BTreeSet::from(["/home/someone".to_owned()]);
    for nth in 0..24 {
        let track = sung_testkit::track(nth);
        names.insert(track.artist_line());
        names.insert(track.title.to_string());
        names.extend(track.album.iter().map(|album| album.title.to_string()));
        // What a search finds need not be in the library.
        for kind in [CollectionKind::Playlist, CollectionKind::Album] {
            names.insert(sung_testkit::collection(kind, nth).title.to_string());
        }
    }
    let lists = now.library.playlists.iter();
    names.extend(lists.map(|list| list.title.to_string()));
    let own = now.settings.sound.own.iter();
    names.extend(own.map(|own| own.name.to_string()));
    let fonts = rig.engine.fonts().unwrap_or_default();
    names.extend(fonts.iter().map(|font| font.to_string()));
    let sessions = now.library.sessions.iter();
    names.extend(sessions.map(|session| session.name.to_string()));
    let new = now.follows.episodes.iter().chain(&*now.follows.releases);
    names.extend(new.map(|group| group.title.to_string()));
    for answer in now.facts.values() {
        if let Loadable::Ready(Fact::Words(others)) = &**answer {
            names.extend(others.iter().map(|other| other.artist.to_string()));
        }
    }
    for page in now.pages.values() {
        if let Loadable::Ready(PageBody::Playlist(list)) = &**page
            && let Some(show) = &list.show
        {
            names.extend(list.tracks.iter().map(|track| track.title.to_string()));
            names.insert(begin(&show.about));
            names.extend(show.notes.iter().map(|note| begin(&note.text)));
        }
        if let Loadable::Ready(PageBody::Artist(artist)) = &**page {
            names.insert(begin(&artist.extra.about));
        }
    }
    names.retain(|name| !name.is_empty());
    names
}

/// The tests share the scenes out among them.
const PARTS: usize = 4;

/// How a text begins. A press shows the rest of it.
fn begin(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().take(5).collect();
    words.join(" ")
}

fn check(part: usize) {
    let mut faults = BTreeSet::new();
    for scene in SCENES.iter().skip(part).step_by(PARTS) {
        let mut rig = Rig::scene(scene, Screen::new(360.0, 640.0));
        let names = names(&rig);
        for el in rig.elements() {
            let words = el.text.filter(|_| el.text_cut).unwrap_or_default();
            if !words.is_empty() && !names.iter().any(|name| words.contains(name.as_str())) {
                faults.insert(format!("{}: {words}", scene.name));
            }
        }
    }
    assert!(faults.is_empty(), "{faults:#?}");
}

#[test]
fn no_words_of_the_app_are_cut_0() {
    check(0);
}

#[test]
fn no_words_of_the_app_are_cut_1() {
    check(1);
}

#[test]
fn no_words_of_the_app_are_cut_2() {
    check(2);
}

#[test]
fn no_words_of_the_app_are_cut_3() {
    check(3);
}

/// A recording may go on for hours, and both of its times stand whole beside the slider.
#[test]
fn the_times_of_a_long_recording_are_whole() {
    // One after the other: together they are too much for the stack of a test.
    let places: [fn() -> Rig; 4] = [
        || Rig::new(State::Playing, Screen::new(1280.0, 720.0)),
        || Rig::new(State::Playing, Screen::new(760.0, 720.0)),
        || Rig::named("playing", Screen::new(1280.0, 720.0)),
        || Rig::mini(State::Playing, false),
    ];
    for (hours, at, all) in [(3, "2:59:58", "3:00:00"), (48, "47:59:58", "48:00:00")] {
        for (nth, place) in places.iter().enumerate() {
            let mut rig = place();
            rig.engine.change(|now| {
                // The widest letters there are.
                Arc::make_mut(&mut now.settings).stage.bold_text = true;
                let player = Arc::make_mut(&mut now.player);
                let long = Duration::from_secs(hours * 3600);
                Arc::make_mut(player.track.as_mut().unwrap()).duration = Some(long);
                player.status = sung_model::Status::Paused;
                player.clock = sung_model::Clock {
                    at: long.saturating_sub(Duration::from_secs(2)),
                    taken: Instant::now(),
                    rate: 0.0,
                };
            });
            rig.rest(1.0);
            let elements = rig.elements();
            for time in [at, all] {
                let shown = |el: &&rune::ElementInfo| el.text.as_deref() == Some(time);
                let el = elements.iter().find(shown);
                let el = el.unwrap_or_else(|| panic!("{nth} does not show {time}"));
                let (needs, has) = (el.text_size.unwrap()[0], el.rect[2]);
                assert!(needs <= has, "{nth}: {time} needs {needs} and has {has}");
            }
        }
    }
}
