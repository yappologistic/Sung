//! What a person does not want to hear by itself, and the stars they give.

use std::sync::Arc;

use rune::Key;
use sung_model::{Command, DeskChoice, Edit, NotForMe, Rules, Setting, SmartOrder, Unwanted};
use sung_testkit::{State, track};

use crate::rig::{FRAME, NARROW, Rig, Screen, TALL, WIDE};

/// Opens the menu of the song that plays.
fn song_menu(rig: &mut Rig) {
    rig.key(Key::Function(11));
    rig.wait(1.0);
    rig.click("playing more");
    rig.wait(0.6);
    rig.asked();
}

/// The settings of the library, all of them in sight.
fn settings() -> Rig {
    let mut rig = Rig::new(State::Playing, TALL);
    rig.ctrl(Key::Command(','));
    rig.wait(1.0);
    rig.asked();
    rig
}

#[test]
fn a_song_is_left_out_from_its_menu_and_let_in_again() {
    let song = Unwanted::Song(track(0));
    for screen in [WIDE, NARROW] {
        let mut rig = Rig::new(State::Playing, screen);
        song_menu(&mut rig);
        rig.reach("menu unwanted");
        assert_eq!(
            rig.find("menu unwanted").label.as_deref(),
            Some("Not for me")
        );
        rig.click("menu unwanted");
        let out = Command::Edit(Edit::Avoid(song.clone(), true));
        assert_eq!(rig.asked(), [out]);
        rig.engine.change(|now| {
            let mut library = (*now.library).clone();
            library.unwanted = Arc::new(NotForMe::new(vec![song.clone()]));
            now.library = library.into();
        });
        rig.wait(0.6);
        rig.click("playing more");
        rig.wait(0.6);
        rig.reach("menu unwanted");
        rig.click("menu unwanted");
        let back = Command::Edit(Edit::Avoid(song.clone(), false));
        assert!(rig.asked().contains(&back));
    }
}

#[test]
fn an_artist_is_left_out_from_the_menu_of_the_page() {
    let mut rig = Rig::named("artist", WIDE);
    rig.asked();
    rig.click("page more");
    rig.wait(0.6);
    rig.click("menu unwanted");
    let asked = rig.asked();
    let named = asked.iter().find_map(|command| match command {
        Command::Edit(Edit::Avoid(Unwanted::Artist(artist), true)) => Some(artist),
        _ => None,
    });
    assert!(rig.says(&named.unwrap().name), "{asked:?}");
}

#[test]
fn settings_say_what_is_left_out_and_take_it_back() {
    let mut rig = settings();
    assert!(rig.says("3 songs and artists are left out"));
    rig.click("show unwanted");
    rig.wait(0.6);
    assert!(rig.says("The Loud Neighbours"));
    let list = rig.engine.now().library.unwanted.list().clone();
    for one in &*list {
        let key = format!("unwanted {}/back", one.key().unwrap());
        rig.click(&key);
        let back = Command::Edit(Edit::Avoid(one.clone(), false));
        assert_eq!(rig.asked(), [back]);
    }
    rig.engine.change(|now| {
        let mut library = (*now.library).clone();
        library.unwanted = Arc::default();
        now.library = library.into();
    });
    rig.wait(0.6);
    assert!(rig.says("Nothing is left out any more"));
    rig.click("done");
    rig.wait(0.6);
    assert!(!rig.has("dialog"));
    // Nothing to show, nothing to press.
    assert!(!rig.offers("show unwanted"));
}

/// The star is there for whoever wants it, and for nobody else.
#[test]
fn stars_are_given_beside_the_heart_once_they_are_wished_for() {
    let mut rig = settings();
    song_menu(&mut rig);
    assert!(!rig.has("page stars") && !rig.has("menu rate"));
    let mut rig = settings();
    rig.click("set Give songs stars");
    let on = Command::Set(Setting::Desk(DeskChoice::Stars(true)));
    assert_eq!(rig.asked(), [on]);

    let mut rig = Rig::named("playing-stars", WIDE);
    rig.asked();
    rig.click("stars 4");
    let four = Command::Edit(Edit::Rate(track(0), 4));
    assert_eq!(rig.asked().first(), Some(&four));
    rig.engine.change(|now| {
        let mut library = (*now.library).clone();
        library.stars = Arc::new([(track(0).id.clone(), 4)].into());
        now.library = library.into();
    });
    rig.wait(0.6);
    let tree = rig.runtime().accessibility_tree();
    assert!(
        tree.nodes
            .iter()
            .any(|(_, node)| node.label() == Some("Rate") && node.value() == Some("4 stars"))
    );
    rig.click("page stars");
    rig.wait(0.6);
    assert_eq!(rig.is_on("stars 4"), Some(true));
    assert_eq!(rig.is_on("stars 0"), Some(false));
}

/// Without a pointer both are in the quick actions.
#[test]
fn quick_actions_rate_the_song_and_leave_it_out() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.engine.change(|now| {
        let mut settings = (*now.settings).clone();
        settings.desk.stars = true;
        now.settings = settings.into();
    });
    for (words, wanted) in [
        ("not for me", Edit::Avoid(Unwanted::Song(track(0)), true)),
        ("rate 3", Edit::Rate(track(0), 3)),
    ] {
        rig.chord(
            Key::Command('p'),
            rune::Mods {
                ctrl: true,
                shift: true,
                ..rune::Mods::default()
            },
        );
        rig.wait(0.6);
        rig.typed(words);
        rig.wait(0.3);
        rig.asked();
        rig.key(Key::Enter);
        rig.wait(FRAME);
        assert_eq!(rig.asked(), [Command::Edit(wanted)]);
        rig.wait(0.6);
    }
}

/// Everything the longer form of a smart playlist has comes to the engine as it was chosen.
#[test]
fn all_the_rules_of_a_smart_playlist_can_be_chosen() {
    let mut rig = Rig::named("rules-new", Screen::new(1200.0, 2400.0));
    rig.engine.change(|now| {
        let mut settings = (*now.settings).clone();
        settings.desk.stars = true;
        now.settings = settings.into();
    });
    rig.wait(0.6);
    rig.typed("Forgotten");
    for (field, words) in [
        ("rule Genre", "jazz"),
        ("rule PlaysLeast", "2"),
        ("rule PlaysMost", "20"),
        ("rule Most", "50"),
    ] {
        rig.click(field);
        rig.typed(words);
    }
    for chip in [
        "rule Songs have Any of these",
        "rule Added in the last 30 days",
        "rule At least 4 stars",
        "rule In this order Not heard for longest",
    ] {
        rig.click(chip);
        rig.wait(0.3);
        assert_eq!(rig.is_on(chip), Some(true), "{chip}");
    }
    rig.asked();
    rig.click("save rules");
    let wanted = Edit::SaveSmart {
        id: None,
        title: "Forgotten".into(),
        rules: Rules {
            any: true,
            genre: "jazz".into(),
            added: Some(30),
            plays_least: Some(2),
            plays_most: Some(20),
            stars: Some(4),
            most: Some(50),
            order: SmartOrder::LongestUnheard,
            ..Rules::default()
        },
    };
    assert_eq!(rig.asked(), [Command::Edit(wanted)]);
}

/// An explicit song is marked in lists and in the queue once that is wished for, also for whoever
/// only hears the list. The letter stays when the name has no room.
#[test]
fn explicit_songs_are_marked_once_that_is_wished_for() {
    let letters = |rig: &mut Rig| {
        let mut all = rig.elements();
        all.retain(|el| el.text.as_deref() == Some("E"));
        all
    };
    let spoken = |rig: &mut Rig| {
        let tree = rig.runtime().accessibility_tree();
        let named = tree.nodes.iter().filter_map(|(_, node)| node.label());
        named.filter(|name| name.contains(", explicit")).count()
    };
    let mut rig = Rig::named("explicit", WIDE);
    let (seen, heard) = (letters(&mut rig), spoken(&mut rig));
    let [list, queue] = [false, true].map(|side| {
        let beside = seen.iter().filter(|el| (el.rect[0] > 800.0) == side);
        beside.count()
    });
    assert!(list > 0 && queue > 0, "{list} {queue}");
    assert!(heard >= seen.len(), "{heard}");
    assert!(seen.iter().all(|el| el.rect[2] > 4.0));
    rig.engine.change(|now| {
        let mut settings = (*now.settings).clone();
        settings.desk.mark_explicit = false;
        now.settings = settings.into();
    });
    rig.wait(0.6);
    assert_eq!((letters(&mut rig).len(), spoken(&mut rig)), (0, 0));
}
