//! Having the newest fetched when YouTube is not understood any more.

use sung_model::{Command, Fact, Loadable, Need, Problem, Question};
use sung_testkit::State;

use crate::rig::{Rig, WIDE};

#[test]
fn a_page_that_is_not_understood_offers_it() {
    for (name, offered) in [("yt-dlp", true), ("Sung", false)] {
        let mut rig = Rig::new(State::Offline, WIDE);
        let old = Loadable::Failed(Problem::Old(name.into()));
        rig.engine.change(|now| {
            let pages = now.pages.keys().cloned();
            now.pages = pages
                .map(|page| (page, old.clone().into()))
                .collect::<std::collections::HashMap<_, _>>()
                .into();
        });
        rig.wait(0.5);
        assert!(rig.has("try again"), "{name}");
        assert_eq!(rig.has("renew"), offered, "{name}");
        if !offered {
            continue;
        }
        rig.engine.forget();
        rig.click("renew");
        assert_eq!(*rig.engine.asked(), [Command::Renew]);
        // Once is enough.
        rig.engine.change(|now| now.renewing = true);
        rig.wait(0.5);
        assert!(rig.says("Updating"));
        rig.engine.forget();
        rig.click("renew");
        assert_eq!(*rig.engine.asked(), []);
    }
}

#[test]
fn libraries_that_are_missing_are_fetched() {
    let mut rig = Rig::new(State::Bare, WIDE);
    let answer = |rig: &mut Rig, missing: &[Need]| {
        rig.engine.change(|now| {
            let mut facts = (*now.facts).clone();
            facts.insert(
                Question::Needs,
                Loadable::Ready(Fact::Needs(missing.into())).into(),
            );
            now.facts = facts.into();
        });
        rig.wait(0.5);
    };
    // They would have nothing to run in.
    answer(&mut rig, &[Need::Python, Need::Addresses]);
    assert!(rig.has("look again") && !rig.has("fetch missing"));
    answer(&mut rig, &[Need::Catalogue, Need::Addresses]);
    assert!(rig.says("Install ytmusicapi and yt-dlp") && !rig.has("look again"));
    rig.engine.forget();
    rig.click("fetch missing");
    assert_eq!(*rig.engine.asked(), [Command::Renew]);
}

#[test]
fn settings_have_it_too() {
    let mut rig = Rig::named("settings", WIDE);
    rig.reach("settings renew");
    rig.engine.forget();
    rig.click("settings renew");
    assert_eq!(*rig.engine.asked(), [Command::Renew]);
}
