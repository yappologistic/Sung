//! What a screen reader is told that nobody has moved to: WCAG 4.1.3, "Status Messages".

use rune::Key;
use rune::rune_a11y::{Live, Role};
use sung_testkit::State;

use crate::rig::{Rig, WIDE};

/// What stands in the places that are read out when they change.
pub(crate) fn told(rig: &mut Rig) -> Vec<String> {
    let tree = rig.runtime().accessibility_tree();
    let nodes = tree.nodes.iter().map(|(_, node)| node);
    let live = nodes.filter(|node| node.live() == Some(Live::Polite));
    let mut told: Vec<String> = live
        .filter(|node| node.role() == Role::Status)
        .filter_map(|node| node.label().map(str::to_owned))
        .collect();
    told.retain(|words| !words.is_empty());
    told
}

/// Every place where rows go away while somebody types says how many are left. Without it the
/// last thing heard is the letter.
#[test]
fn what_a_field_finds_is_told_while_it_is_typed() {
    for (scene, opens, words, found, none) in [
        (
            "settings",
            &["find setting"][..],
            "crossfade",
            "1 setting",
            "No settings",
        ),
        ("songs", &["find in list"], "a", "songs", "No songs"),
        ("actions", &[], "larger", "1 action", "No actions"),
        (
            "lyrics",
            &["lyrics more", "words find"],
            "a",
            "lines",
            "No lines",
        ),
    ] {
        let mut rig = Rig::named(scene, WIDE);
        for button in opens {
            rig.click(button);
            rig.wait(0.6);
        }
        assert_eq!(told(&mut rig), [""; 0], "{scene}: nothing was typed");
        rig.typed(words);
        rig.wait(0.2);
        let now = told(&mut rig);
        assert!(
            now.len() == 1 && now[0].ends_with(found),
            "{scene}: {now:?}"
        );
        rig.typed("zz");
        rig.wait(0.2);
        assert_eq!(told(&mut rig), [none], "{scene}");
    }
}

/// What comes from the network is told once it is there, and not while it is on its way.
#[test]
fn a_search_tells_what_came_of_it() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.ctrl(Key::Command('k'));
    rig.wait(0.6);
    rig.typed("glas");
    rig.wait(1.0);
    assert_eq!(told(&mut rig), [""; 0]);
    rig.typed("s");
    rig.wait(1.0);
    let now = told(&mut rig);
    assert!(now.len() == 1 && now[0].ends_with("results"), "{now:?}");
}
