//! The interface in another language: the words are, and nothing else is. Every test here has a process
//! of its own, since a program speaks one language.

use std::collections::{BTreeSet, HashMap};

use sung_language::{Language, entries, follow_system};
use sung_model::{Collection, Command, Setting, Track};
use sung_testkit::State;

use crate::audit::look;
use crate::playlists;
use crate::rig::{NARROW, Rig, Screen, TALL, WIDE};
use crate::scenes::{SCENES, Step};

/// The scenes that show the most words between them.
const SHOWN: [&str; 24] = [
    "home",
    "home-empty",
    "home-failed",
    "discover",
    "search",
    "library",
    "library-empty",
    "folder-menu",
    "columns-all",
    "song-menu-playing",
    "actions",
    "settings",
    "settings-end",
    "sound",
    "sound-shaped",
    "sources",
    "server-form",
    "queue",
    "lyrics-looks",
    "playing",
    "keys",
    "closing",
    "welcome",
    "undo",
];

fn speak(code: &str) {
    follow_system(&[code]);
}

/// Playlists, moods, folders and numbers of plays of the made-up world that are called what something
/// in the interface is called too. They are not translated.
const NAMES: [&str; 5] = ["Loud", "Feel good", "Focus", "Music", "1 play"];

/// What the English words are in Spanish, where those are others.
fn spanish() -> HashMap<String, String> {
    let all = entries(Language::Spanish.catalogue().unwrap()).unwrap();
    let mut words = HashMap::new();
    let mut same = NAMES.map(str::to_owned).to_vec();
    for entry in all.into_iter().filter(|entry| !entry.text.is_empty()) {
        let said = entry.said[0].clone();
        if entry.text == said {
            same.push(said);
        } else {
            words.insert(entry.text, said);
        }
    }
    words.retain(|text, _| !same.contains(text));
    words
}

/// Everything that can be read, and everything that a screen reader says, with where it is.
fn words(rig: &mut Rig) -> BTreeSet<(String, String)> {
    let texts = rig.elements().into_iter().filter(|el| !el.exiting);
    let mut all: BTreeSet<(String, String)> = texts
        .filter_map(|el| Some((el.text.as_deref()?.to_owned(), el.path.clone())))
        .collect();
    let tree = rig.runtime().accessibility_tree();
    for (_, node) in &tree.nodes {
        let said = [
            node.label(),
            node.description(),
            node.placeholder(),
            node.value(),
        ];
        let at = format!("{:?} {:?}", node.role(), node.author_id());
        all.extend(
            said.into_iter()
                .flatten()
                .map(|said| (said.to_owned(), at.clone())),
        );
    }
    all
}

/// The texts that end in dots because there is no more room, by where they are.
fn cut(rig: &mut Rig) -> BTreeSet<(String, String)> {
    let texts = rig.elements().into_iter();
    let cut = texts.filter(|el| el.text_cut && !el.exiting);
    cut.filter_map(|el| Some((el.path.clone(), el.text?)))
        .collect()
}

/// The scenes that are looked at: those above, or the ones that `SCENE` names.
fn shown() -> Vec<&'static crate::scenes::Scene> {
    #[expect(
        clippy::disallowed_methods,
        reason = "`SCENE=menu` looks at the scenes with that in their name, for whoever translates"
    )]
    let only = std::env::var("SCENE").ok();
    let is_shown = |name: &str| match &only {
        Some(part) => name.contains(&**part),
        None => SHOWN.contains(&name),
    };
    SCENES.iter().filter(|scene| is_shown(scene.name)).collect()
}

/// What is wrong with the scenes in Spanish on such a screen: English words, and what the audit finds
/// in every language.
fn faults(screen: Screen) -> Vec<String> {
    let spanish = spanish();
    let mut faults = BTreeSet::new();
    for scene in shown() {
        speak("en");
        let mut rig = Rig::scene(scene, screen);
        let size = rig.runtime().viewport();
        let keys = rig.keys();
        let english = words(&mut rig);
        let usual: BTreeSet<String> = look(&mut rig, size).into_iter().collect();
        let known = cut(&mut rig);
        speak("es");
        let mut rig = Rig::scene(scene, screen);
        // A long name is cut in every language, and more of it beside longer words, as after a dot.
        let texts: BTreeSet<_> = english.iter().map(|(text, _)| text).collect();
        for (at, text) in cut(&mut rig) {
            if !text.contains('·')
                && !texts.contains(&text)
                && !known.iter().any(|(place, _)| *place == at)
            {
                faults.insert(format!("{}: “{text}” is cut, {at}", scene.name));
            }
        }
        // What is found by typing depends on the words.
        let types = scene.steps.iter().any(|step| matches!(step, Step::Type(_)));
        let others = if types { Vec::new() } else { rig.keys() };
        for key in others.iter().filter(|key| !keys.contains(key)) {
            faults.insert(format!("{}: the key {key}", scene.name));
        }
        for (text, at) in words(&mut rig) {
            if let Some(said) = spanish.get(&text) {
                faults.insert(format!("{}: “{text}”, not “{said}”, {at}", scene.name));
            }
        }
        for fault in look(&mut rig, size) {
            if !usual.contains(&fault) {
                faults.insert(format!("{}: {fault}", scene.name));
            }
        }
    }
    faults.into_iter().collect()
}

#[test]
fn a_narrow_window_is_whole_in_spanish() {
    assert_eq!(faults(NARROW), [""; 0]);
}

#[test]
fn a_wide_window_is_whole_in_spanish() {
    assert_eq!(faults(WIDE), [""; 0]);
}

/// Chooses a language as the engine does when it is asked to.
fn chosen(rig: &Rig, language: Language) {
    rig.engine.change(|now| {
        let mut settings = (*now.settings).clone();
        settings.apply(Setting::Language(language));
        now.settings = settings.into();
    });
}

#[test]
fn a_language_that_is_chosen_is_spoken_at_once() {
    let mut rig = Rig::named("settings", TALL);
    assert!(rig.says("Appearance") && rig.says("Home"));
    assert_eq!(rig.is_on("set Language/0"), Some(true), "the system's");
    rig.click("set Language/2");
    let spanish = Command::Set(Setting::Language(Language::Spanish));
    assert!(rig.asked().contains(&spanish));
    chosen(&rig, Language::Spanish);
    rig.wait(0.5);
    assert!(rig.says("Apariencia") && !rig.says("Appearance"));
    assert!(rig.says("Inicio") && !rig.says("Home"));
    assert!(rig.says("English") && rig.says("Español"), "by their names");
    chosen(&rig, Language::English);
    rig.wait(0.5);
    assert!(rig.says("Appearance") && rig.says("Home") && !rig.says("Inicio"));
}

#[test]
fn the_system_is_followed_until_a_language_is_chosen() {
    speak("es-MX");
    let mut rig = Rig::new(State::Playing, WIDE);
    assert!(rig.says("Inicio"));
    chosen(&rig, Language::English);
    rig.wait(0.5);
    assert!(rig.says("Home"));
}

/// What people and catalogues have called something stays as it is, whatever it is called.
#[test]
fn names_are_not_translated() {
    speak("es");
    let mut rig = Rig::named("playlist", WIDE);
    let mut songs = playlists::songs(&rig).to_vec();
    for (song, title) in songs.iter_mut().zip(["Home", "Library", "1 song"]) {
        let mut artists = song.artists.clone();
        artists[0].name = "Settings".into();
        *song = Track {
            title: title.into(),
            artists,
            ..(**song).clone()
        }
        .into();
    }
    playlists::change(&rig, songs.into());
    rig.engine.change(|now| {
        let mut library = (*now.library).clone();
        let mut lists = library.playlists.to_vec();
        lists[0] = Collection {
            title: "Lyrics".into(),
            ..lists[0].clone()
        };
        library.playlists = lists.into();
        now.library = library.into();
    });
    rig.wait(0.5);
    for name in ["Home", "Library", "1 song", "Settings", "Lyrics"] {
        assert!(rig.says(name), "{name}");
    }
    assert!(rig.says("Inicio") && rig.says("Biblioteca") && rig.says("Ajustes"));
}

/// A setting is found by the words on the screen, and by the English ones of a guide.
#[test]
fn settings_are_found_in_both_languages() {
    speak("es");
    for words in ["fundido", "crossfade"] {
        let mut rig = Rig::named("settings", WIDE);
        rig.click("find setting");
        rig.wait(0.5);
        rig.typed(words);
        rig.wait(0.5);
        assert!(rig.has("set Crossfade") && !rig.has("set Theme"), "{words}");
        let mut rig = Rig::named("actions", WIDE);
        rig.typed(words);
        rig.wait(0.5);
        assert!(rig.has("act set Crossfade"), "{words}");
        assert!(rig.says("Fundido cruzado"));
    }
}
