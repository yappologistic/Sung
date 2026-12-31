//! The backdrop behind every page, and how strong its colours are.

use std::sync::Arc;
use std::time::Duration;

use rune::Key;
use sung_model::{Backdrop, Command, Scene, Setting, Settings, Staged, Status};
use sung_testkit::State;

use crate::rig::{Rig, TALL, WIDE};

/// Something that happens to the window.
type Deed = fn(&mut Rig);

fn set(rig: &mut Rig, change: impl FnOnce(&mut Settings)) {
    rig.engine
        .change(|now| change(Arc::make_mut(&mut now.settings)));
    rig.wait(0.1);
}

/// Home while a song plays, with this backdrop, behind every page if `everywhere`.
fn home(backdrop: Backdrop, everywhere: bool) -> Rig {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.runtime().window_focus(true);
    set(&mut rig, |now| {
        (now.stage.backdrop, now.stage.everywhere) = (backdrop, everywhere);
    });
    rig.wait(3.0);
    rig
}

fn is_there(rig: &mut Rig) -> bool {
    let keys = rig.keys();
    keys.iter()
        .any(|key| key.starts_with("drift ") || key.starts_with("soft "))
}

/// How often the window wakes in a second, at 60 pictures a second.
fn wakes(rig: &mut Rig) -> usize {
    let mut count = 0;
    for _ in 0..60 {
        let wake = rig.runtime().next_wake();
        let due = wake.is_some_and(|wake| wake <= Duration::from_millis(20));
        rig.wait(1.0 / 60.0);
        count += usize::from(due);
    }
    count
}

#[test]
fn it_lies_behind_the_pages_for_who_chose_it() {
    for backdrop in Backdrop::ALL {
        assert!(!is_there(&mut home(*backdrop, false)), "{backdrop:?}");
        let mut rig = home(*backdrop, true);
        assert_eq!(is_there(&mut rig), backdrop.is_of_cover(), "{backdrop:?}");
    }
    // The panes let it through, and are what they were without it.
    let mut rig = home(Backdrop::Cover, true);
    let ground = |rig: &mut Rig| rig.find("main ground").fill.a;
    assert!(ground(&mut rig) < 0.5);
    set(&mut rig, |now| now.stage.everywhere = false);
    rig.wait(2.0);
    assert!(ground(&mut rig) > 0.99);
    set(&mut rig, |now| {
        (now.stage.everywhere, now.high_contrast) = (true, true);
    });
    rig.wait(2.0);
    assert!(ground(&mut rig) > 0.99, "contrast comes before colour");
}

/// Twenty times a second and no more, and not at all where nobody would see it or the battery
/// would pay for it.
#[test]
fn it_moves_as_little_as_it_can() {
    let still = wakes(&mut home(Backdrop::Quiet, true));
    let mut rig = home(Backdrop::Drift, true);
    let often = wakes(&mut rig);
    assert!((15..=21).contains(&often), "{often}, {still}");

    rig.engine.unplug(true);
    rig.wait(5.0);
    let often = wakes(&mut rig);
    assert!(often >= 15, "nobody wants to save power: {often}");

    let rests: [(&str, Deed); 4] = [
        ("another window is in use", |rig| {
            rig.runtime().window_focus(false);
        }),
        ("on a battery to be spared", |rig| {
            set(rig, |now| now.desk.save_power = true);
            rig.engine.unplug(true);
        }),
        ("no movement", |rig| {
            set(rig, |now| now.reduce_motion = true);
        }),
        ("paused", |rig| {
            rig.engine
                .change(|now| Arc::make_mut(&mut now.player).status = Status::Paused);
        }),
    ];
    for (name, rest) in rests {
        let mut rig = home(Backdrop::Drift, true);
        rest(&mut rig);
        rig.wait(5.0);
        let often = wakes(&mut rig);
        assert!(often <= still, "{name}: {often}");
        assert!(is_there(&mut rig), "{name}");
    }
}

/// On the now playing page it goes on with every second picture of a screen with 60 a second: it has
/// no edge that an eye could follow. A disc before it still has every one.
#[test]
fn it_moves_half_as_often_as_what_stands_before_it() {
    for (scene, wanted) in [(Scene::Cover, 28..=36), (Scene::Records, 58..=60)] {
        let mut rig = home(Backdrop::Drift, false);
        // The light in the words has a pace of its own.
        set(&mut rig, |now| {
            now.stage.scene = scene;
            now.finds.looks.light_up = sung_model::LightUp::Lines;
        });
        rig.engine
            .change(|now| Arc::make_mut(&mut now.player).clock.rate = 1.0);
        rig.key(Key::Function(11));
        rig.wait(3.0);
        let often = wakes(&mut rig);
        assert!(wanted.contains(&often), "{scene:?}: {often}");
    }
}

/// A cover that moves has pictures of its own, and the colours behind it go on with those.
#[test]
fn it_goes_with_the_pictures_of_a_film() {
    let mut rig = Rig::named("film", WIDE);
    set(&mut rig, |now| now.stage.backdrop = Backdrop::Drift);
    rig.wait(1.0);
    let (mut film, mut alone) = (0, 0);
    for at in 0..60 {
        // It has 20 pictures a second, which is no pace the colours have by themselves.
        let new = at % 3 == 0;
        if new {
            rig.engine.shows(sung_testkit::frame(1000 + at));
        }
        let heard = rig.engine.heard();
        rig.wait(1.0 / 60.0);
        let moved = rig.engine.heard() > heard;
        film += usize::from(moved && new);
        alone += usize::from(moved && !new);
    }
    assert!(film >= 19, "{film} with it");
    assert_eq!(alone, 0, "and none without");
}

/// The slider is there where it does something, and the engine is told once.
#[test]
fn its_colours_go_from_soft_to_vivid() {
    const NAME: &str = "set Backdrop colours";
    let mut rig = Rig::named("settings", TALL);
    assert!(!rig.has(NAME), "there are none to make stronger");
    set(&mut rig, |now| now.stage.backdrop = Backdrop::Drift);
    let [x, y, w, h] = rig.find(NAME).rect;
    let y = y + h * 0.5;
    rig.runtime().pointer_down(x + w * 0.5, y);
    rig.runtime().pointer_move(x + w - 1.0, y);
    rig.wait(0.05);
    assert!(rig.says("Vivid"));
    assert_eq!(rig.asked(), []);
    rig.runtime().pointer_up(x + w - 1.0, y);
    rig.wait(0.05);
    let vivid = Command::Set(Setting::Stage(Staged::Strength(100)));
    assert_eq!(rig.asked(), [vivid]);
    set(&mut rig, |now| now.stage.backdrop = Backdrop::Black);
    assert!(!rig.has(NAME));
}

/// Who wants to see the desktop through the window has it seen through the panes too, and through
/// more of what is between them. Words stay whole.
#[cfg(target_os = "linux")]
#[test]
fn the_desktop_shows_through_for_who_chose_it() {
    let mut rig = Rig::new(State::Playing, WIDE);
    let alpha = |rig: &mut Rig| {
        rig.wait(2.0);
        let window = rig.elements().iter().map(|one| one.rect).position(|rect| {
            let [.., wide, high] = rect;
            (wide, high) == (WIDE.size.0, WIDE.size.1)
        });
        let window = rig.elements().swap_remove(window.unwrap()).fill.a;
        [window, rig.find("main ground").fill.a]
    };
    assert_eq!(alpha(&mut rig), [1.0, 1.0]);
    set(&mut rig, |now| now.transparency = 40);
    let [window, pane] = alpha(&mut rig);
    assert!((window - 0.6).abs() < 0.01 && pane < 1.0, "{window} {pane}");
    // A backdrop behind every page leaves nothing to see through.
    set(&mut rig, |now| {
        (now.stage.backdrop, now.stage.everywhere) = (Backdrop::Cover, true);
    });
    assert!(alpha(&mut rig)[0] > 0.99);
    set(&mut rig, |now| {
        (now.stage.everywhere, now.high_contrast) = (false, true);
    });
    assert_eq!(alpha(&mut rig), [1.0, 1.0], "contrast comes first");
    set(&mut rig, |now| {
        (now.high_contrast, now.transparency) = (false, 0);
    });
    assert_eq!(alpha(&mut rig), [1.0, 1.0]);
}

/// The slider asks once, when it is let go, and says why it does nothing on a backdrop.
#[cfg(target_os = "linux")]
#[test]
fn how_much_shows_through_is_chosen_with_a_slider() {
    const NAME: &str = "set Window transparency";
    let mut rig = Rig::named("settings", TALL);
    assert!(rig.says("Off"));
    let [x, y, w, h] = rig.find(NAME).rect;
    let y = y + h * 0.5;
    rig.runtime().pointer_down(x + w * 0.5, y);
    rig.runtime().pointer_move(x + w - 1.0, y);
    rig.wait(0.05);
    assert!(rig.says("50%"));
    assert_eq!(rig.asked(), []);
    rig.runtime().pointer_up(x + w - 1.0, y);
    rig.wait(0.05);
    let most = Command::Set(Setting::Transparency(Settings::CLEAREST));
    assert_eq!(rig.asked(), [most]);
    set(&mut rig, |now| {
        (now.stage.backdrop, now.stage.everywhere) = (Backdrop::Cover, true);
    });
    assert!(rig.says("Not with a backdrop behind every page"));
}

/// Whatever is on the desktop: in a dark window white is the worst, in a light one black.
#[test]
fn titles_can_be_read_on_the_clearest_window() {
    use sung_theme::{Theme, contrast, wash};
    let through = f32::from(Settings::CLEAREST) / 100.0;
    for dark in [true, false] {
        let t = Theme::neutral(dark, false);
        let desktop = rune::Color::srgb(if dark { 0xff_ffff } else { 0 });
        let window = contrast::over(t.canvas.alpha(1.0 - through), desktop);
        let pane = contrast::over(t.surface.alpha(wash::PANE), window);
        let ratio = contrast::ratio(t.on_surface, pane);
        assert!(ratio >= contrast::TEXT, "{dark}: {ratio:.2}");
    }
}
