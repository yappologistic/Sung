//! Choosing the font of the interface.

use std::sync::Arc;

use rune::text::{font_epoch, measure};
use sung_model::{Command, Setting};
use sung_testkit::State;
use sung_theme::type_scale;

use crate::rig::{Rig, WIDE};

fn asked(rig: &Rig) -> Vec<Option<String>> {
    let asked = rig.asked().into_iter().filter_map(|command| match command {
        Command::Set(Setting::Font(font)) => Some(font.map(|font| font.to_string())),
        _ => None,
    });
    asked.collect()
}

#[test]
fn a_font_is_found_and_chosen_and_our_own_is_the_way_back() {
    let mut rig = Rig::named("fonts", WIDE);
    assert!(rig.has("font Google Sans Flex") && rig.has("font Made Up 1"));
    rig.typed("up 23");
    rig.wait(0.5);
    assert!(rig.has("font Made Up 23") && !rig.has("font Made Up 1"));
    rig.click("font Made Up 23");
    assert_eq!(asked(&rig), [Some("Made Up 23".to_owned())]);
    assert!(rig.has("dialog"), "the next one can be tried at once");
    rig.engine
        .change(|now| Arc::make_mut(&mut now.settings).font = Some("Made Up 23".into()));
    rig.wait(0.5);
    assert!(rig.says("Made Up 23"));
    for _ in 0.."up 23".len() {
        rig.key(rune::Key::Backspace);
    }
    rig.wait(0.5);
    assert!(rig.has("font Made Up 23"), "the list stays where one was");
    rig.typed("google");
    rig.wait(0.5);
    rig.click("font Google Sans Flex");
    assert_eq!(asked(&rig).last(), Some(&None));
}

/// The toolkit sets everything anew for another font, so it is told once.
#[test]
fn the_window_is_told_once_and_a_font_that_is_gone_does_no_harm() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.wait(0.5);
    let wide = || measure("Sung plays", &[], type_scale::BODY_LARGE, None);
    let (usual, epoch) = (wide(), font_epoch());
    let font = |name: Option<&str>| Setting::Font(name.map(Into::into));
    rig.engine
        .change(|now| Arc::make_mut(&mut now.settings).apply(font(Some("Nobody Has This One"))));
    rig.wait(0.5);
    let told = font_epoch();
    assert!(told != epoch, "it was not told");
    assert_eq!(wide(), usual, "our own takes its place");
    rig.engine
        .change(|now| Arc::make_mut(&mut now.settings).compact = true);
    rig.wait(0.5);
    assert_eq!(font_epoch(), told, "nothing about the font has changed");
    rig.engine
        .change(|now| Arc::make_mut(&mut now.settings).apply(font(None)));
    rig.wait(0.5);
    assert!(font_epoch() != told && wide() == usual);
}
