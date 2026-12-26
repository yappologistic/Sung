//! The first steps.

use rune::Key;
use sung_model::{Colour, Command, Fact, Loadable, Question, Setting, StartPage};
use sung_testkit::State;

use crate::rig::{Rig, WIDE};

fn heading(rig: &mut Rig) -> String {
    let all = rig.elements();
    let one = all.into_iter().find(|e| {
        !e.exiting
            && e.role == "heading"
            && e.text.as_deref().is_some_and(|text| text.ends_with('?'))
    });
    one.and_then(|e| e.text).unwrap_or_default()
}

#[test]
fn it_goes_on_and_back_and_ends() {
    let mut rig = Rig::new(State::New, WIDE);
    rig.asked();
    assert_eq!(heading(&mut rig), "Where is your music?");
    // The first Escape has nowhere to go, and does not end it.
    rig.key(Key::Escape);
    rig.click("welcome on");
    rig.wait(0.6);
    assert_eq!(heading(&mut rig), "How should Sung look?");
    rig.click("colour 00629d");
    let blue = Command::Set(Setting::Colour(Colour::Own(0x00_629d)));
    assert_eq!(rig.asked(), [blue]);
    rig.key(Key::Escape);
    rig.wait(0.6);
    assert_eq!(heading(&mut rig), "Where is your music?");
    rig.click("welcome on");
    rig.wait(0.6);
    // Nothing was set up, so there is no question what to open.
    rig.click("welcome on");
    assert_eq!(rig.asked(), [Command::Set(Setting::Welcomed(true))]);
    rig.engine.change(|now| {
        let mut settings = (*now.settings).clone();
        settings.welcomed = true;
        now.settings = settings.into();
    });
    rig.wait(1.0);
    assert!(!rig.has("welcome"));
    assert!(!rig.has("import offer"), "it was offered once already");
}

/// The keys of the window behind it do nothing, and its controls cannot be reached.
#[test]
fn nothing_behind_it_answers() {
    let mut rig = Rig::named("welcome-start", WIDE);
    let mut met = Vec::new();
    for _ in 0..12 {
        rig.key(Key::Tab);
        met.extend(rig.focus());
    }
    assert!(met.iter().any(|name| name == "welcome on"), "{met:?}");
    let ours = |name: &String| name.starts_with("welcome") || name.starts_with("set Start page");
    assert!(met.iter().all(ours), "{met:?}");
    rig.asked();
    for letter in ['l', 'k', 'm', ','] {
        rig.ctrl(Key::Command(letter));
    }
    assert_eq!(rig.asked(), []);
    assert!(!rig.runtime().state.is_mini());
    rig.wait(0.5);
    assert_eq!(heading(&mut rig), "Where should Sung open?");
}

#[test]
fn it_opens_on_what_there_is() {
    let mut rig = Rig::named("welcome-start", WIDE);
    rig.asked();
    // Home, the server, and the songs that are liked. There are no files.
    assert!(rig.has("set Start page/2") && !rig.has("set Start page/3"));
    rig.click("set Start page/1");
    assert_eq!(
        rig.asked(),
        [Command::Set(Setting::Start(StartPage::Server))]
    );
}

#[test]
fn what_is_missing_is_told_until_it_is_there() {
    let mut rig = Rig::new(State::Bare, WIDE);
    let asked = rig.engine.asked().clone();
    assert!(asked.contains(&Command::Ask(Question::Needs)), "{asked:?}");
    let text = |rig: &mut Rig, words: &str| {
        let all = rig.elements();
        all.iter().any(|e| e.text.as_deref() == Some(words))
    };
    let install = "Install ffmpeg, python, ytmusicapi and yt-dlp";
    assert!(text(&mut rig, install));
    // It would not be true.
    let free = "Songs on the web need no setup. Just search.";
    assert!(!text(&mut rig, free));

    rig.engine.forget();
    rig.click("look again");
    let again = [
        Command::Unask(Question::Needs),
        Command::Ask(Question::Needs),
    ];
    assert_eq!(*rig.engine.asked(), again);
    let answer = |rig: &mut Rig, answer: Loadable<Fact>| {
        rig.engine.change(|now| {
            let mut facts = (*now.facts).clone();
            facts.insert(Question::Needs, answer.into());
            now.facts = facts.into();
        });
        rig.wait(0.5);
    };
    // What was known stays until there is news.
    answer(&mut rig, Loadable::Loading);
    assert!(text(&mut rig, install) && text(&mut rig, "Looking"));
    answer(&mut rig, Loadable::Ready(Fact::Needs([].into())));
    assert!(!text(&mut rig, install));
    assert!(text(&mut rig, free));

    // Nobody looks for it once the first time is over.
    rig.engine.change(|now| {
        let mut settings = (*now.settings).clone();
        settings.welcomed = true;
        now.settings = settings.into();
    });
    rig.engine.forget();
    rig.wait(0.5);
    let asked = rig.engine.asked().clone();
    assert!(
        asked.contains(&Command::Unask(Question::Needs)),
        "{asked:?}"
    );
}
