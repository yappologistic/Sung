//! A dialog: where it has room, who may reach what, and how it comes and goes.

use rune::a11y::Role as Heard;
use rune::{Color, Cx, Direction, El, Key, Transition};
use rusty_glass::components::{Button, Dialog, Switch};
use rusty_glass::material3::Seed;
use rusty_glass::{Env, Stage};

use crate::history::{Bare, FRAME};

const TITLE: &str = "Remove this album?";
/// What stays free around it, and what it has inside.
const AROUND: f32 = 24.0;

#[expect(clippy::struct_excessive_bools, reason = "independent wishes")]
#[derive(Clone, Debug, Default)]
struct App {
    glass: Stage,
    open: bool,
    /// Whether the button that opens it goes as it does.
    fleeting: bool,
    text: String,
    switches: usize,
    on: bool,
    actions: usize,
    still: bool,
    stubborn: bool,
    alert: bool,
    backward: bool,
    zoom: Option<f32>,
    log: Vec<&'static str>,
}

fn view(app: &App, cx: &mut Cx<App>) -> El {
    let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
    let mut env = Env::of(cx, scheme.on_surface);
    env.reduced_motion |= app.still;
    app.glass.set_env(env);
    cx.zoom(app.zoom.unwrap_or(1.0));
    let answers = ["Keep", "Remove", "Later"];
    let mut dialog = Dialog::new(&scheme, &app.glass, "ask", TITLE, app.open);
    if !app.text.is_empty() {
        dialog = dialog.text(&*app.text);
    }
    for index in 0..app.switches {
        let switch = Switch::new(&format!("s{index}"), format!("Switch {index}"), app.on)
            .on_press(|app: &mut App| app.on = !app.on);
        dialog = dialog.child(move |ground| switch.on(ground));
    }
    for answer in answers.into_iter().take(app.actions) {
        let button = Button::new(&scheme, answer, answer).on_press(move |app: &mut App| {
            app.log.push(answer);
            app.open = false;
        });
        dialog = dialog.action(button);
    }
    if app.alert {
        dialog = dialog.alert();
    }
    if app.fleeting {
        dialog = dialog.returns_to("far");
    }
    if !app.stubborn {
        dialog = dialog.on_dismiss(|app: &mut App| {
            app.log.push("dismissed");
            app.open = false;
        });
    }
    let button = |key: &'static str| {
        rune::el()
            .key(key)
            .size(80.0, 48.0)
            .role("button")
            .label(key)
            .focusable(true)
            .press_on_return()
            .transition(Transition::none())
    };
    let opener = (!(app.fleeting && app.open)).then(|| {
        button("opener").on_press(|app: &mut App| {
            app.log.push("opened");
            app.open = true;
        })
    });
    let other = button("other").on_press(|app: &mut App| app.log.push("other"));
    let far = button("far");
    rune::el()
        .w_full()
        .h_full()
        .dir(if app.backward {
            Direction::Rtl
        } else {
            Direction::Ltr
        })
        .child(rune::col().children(opener).child(other).child(far))
        .child(dialog.el())
}

fn window(size: (f32, f32), app: App) -> Bare<App> {
    let mut rig = Bare::sized(size, app, view, |app| &app.glass);
    rig.rest();
    rig
}

fn asking() -> App {
    App {
        open: true,
        text: "Its songs leave this device.".into(),
        actions: 2,
        ..App::default()
    }
}

fn focused(rig: &Bare<App>) -> Option<String> {
    let all = rig.runtime.elements();
    let focused = all.into_iter().find(|el| el.focused);
    focused.and_then(|el| el.accessible_name)
}

fn press(rig: &mut Bare<App>, x: f32, y: f32) {
    rig.runtime.pointer_move(x, y);
    rig.runtime.pointer_down(x, y);
    rig.frame(FRAME);
    rig.runtime.pointer_up(x, y);
    rig.frame(FRAME);
}

fn log(rig: &mut Bare<App>) -> Vec<&'static str> {
    std::mem::take(&mut rig.runtime.state.log)
}

/// Whatever is on it, in whatever window: all of it is in the window with room around, as wide as
/// Material wants where there is room, and as high as what is on it, or what is too much scrolls.
#[test]
fn a_dialog_fits_every_window_and_its_content() {
    let long = "It leaves this device and nobody can say when it comes back. ".repeat(20);
    let words = "Its twelve songs leave this device, and what you rated stays as it is.";
    let texts = ["", "Gone for good.", words, &long];
    let (mut scrolled, mut stacked, mut beside) = (0, 0, 0);
    for size in [
        (1200.0, 800.0),
        (412.0, 860.0),
        (340.0, 480.0),
        (900.0, 412.0),
    ] {
        for zoom in [1.0, 1.6] {
            let mut rig = window(size, App::default());
            for text in texts {
                for (switches, actions) in [(0, 0), (0, 1), (0, 2), (3, 3), (12, 2)] {
                    for backward in [false, true] {
                        rig.runtime.update(|app, _| {
                            *app = App {
                                text: text.to_owned(),
                                switches,
                                actions,
                                backward,
                                zoom: Some(zoom),
                                still: true,
                                glass: app.glass.clone(),
                                ..asking()
                            }
                        });
                        rig.rest();
                        let about = format!(
                            "{size:?} at {zoom}, {} letters, {switches}, {actions}, {backward}",
                            text.len()
                        );
                        let all = rig.runtime.elements();
                        let [x, y, w, h] = rig.runtime.find_by_role("dialog", TITLE).unwrap().rect;
                        let room = [size.0 / zoom, size.1 / zoom];
                        assert!(x > AROUND - 0.1 && y > AROUND - 0.1, "{about}");
                        assert!(x + w < room[0] - AROUND + 0.1, "{about}: {x} {w}");
                        assert!(y + h < room[1] - AROUND + 0.1, "{about}: {y} {h}");
                        assert!(
                            (x * 2.0 + w - room[0]).abs() < 1.0,
                            "{about}: in the middle"
                        );
                        let least = (room[0] - 2.0 * AROUND).min(280.0);
                        assert!(w > least - 0.1 && w < 560.1, "{about}: {w}");
                        // The headline stands in it whole, and so does every answer.
                        let title = all.iter().find(|el| el.role == "heading").unwrap().rect;
                        assert!(title[0] > x + 23.9 && title[0] + title[2] < x + w - 23.9);
                        assert!((title[1] - y - 24.0).abs() < 0.1, "{about}: the headline");
                        let answers: Vec<[f32; 4]> = ["Keep", "Remove", "Later"]
                            .iter()
                            .filter_map(|name| rig.runtime.find_by_role("button", name).ok())
                            .map(|el| el.rect)
                            .collect();
                        assert_eq!(answers.len(), actions, "{about}");
                        for rect in &answers {
                            assert!(rect[0] > x + 23.9 && rect[0] + rect[2] < x + w - 23.9);
                        }
                        let foot = answers.iter().map(|r| r[1] + r[3]).fold(0.0, f32::max);
                        let most = (room[1] - 2.0 * AROUND).min(560.0);
                        if actions > 0 && h < most - 0.1 {
                            // No more room under the last than is meant to be there.
                            assert!(
                                (y + h - foot - 24.0).abs() < 0.1,
                                "{about}: {y} {h} {answers:?} {title:?}"
                            );
                        }
                        let row = answers.windows(2).all(|two| two[1][1] - two[0][1] < 0.1);
                        for two in answers.windows(2) {
                            let [below, onward] = [two[1][1] > two[0][1], two[0][0] < two[1][0]];
                            assert!(below || onward != backward, "{about}: the order");
                        }
                        *(if row { &mut beside } else { &mut stacked }) += 1;
                        let holds = all.iter().find(|el| el.scroll_axes[1]);
                        let tall = holds.map_or(0.0, |el| el.rect[3]);
                        let wants = holds.map_or(0.0, |body| {
                            (all.iter())
                                .filter(|el| {
                                    el.role == "switch" || el.text.as_deref() == Some(text)
                                })
                                .map(|el| el.rect[1] + el.rect[3] - body.rect[1])
                                .fold(0.0, f32::max)
                        });
                        if wants > tall + 0.1 {
                            // It has all that the window can give before anything scrolls.
                            assert!((h - most).abs() < 0.1, "{about}: {h} of {most}");
                            scrolled += 1;
                        }
                    }
                }
            }
        }
    }
    assert!(
        scrolled > 20 && stacked > 10 && beside > 20,
        "{scrolled} {stacked} {beside}"
    );
}

/// While it is open the page is out of reach, for a pointer, the keyboard and a screen reader. It
/// says what it is, and the keyboard goes home when it is closed.
#[test]
fn a_dialog_has_the_window_to_itself_and_gives_it_back() {
    for (switches, first) in [(0, "Keep"), (2, "Switch 0")] {
        let app = App {
            open: false,
            switches,
            ..asking()
        };
        let mut rig = window((800.0, 600.0), app);
        rig.key(Key::Tab);
        rig.key(Key::Enter);
        rig.rest();
        assert_eq!(log(&mut rig), ["opened"]);
        assert_eq!(focused(&rig).as_deref(), Some(first));
        // Round and round, and never out of it.
        let mut met = Vec::new();
        for _ in 0..8 {
            met.extend(focused(&rig));
            rig.key(Key::Tab);
            rig.rest();
        }
        assert!(
            met.iter().all(|name| name != "opener" && name != "other"),
            "{met:?}"
        );
        assert!(
            ["Keep", "Remove"]
                .iter()
                .all(|name| met.iter().any(|met| met == name)),
            "{met:?}"
        );
        let nodes = rig.runtime.accessibility_tree().nodes;
        let (_, dialog) = nodes
            .iter()
            .find(|(_, node)| node.role() == Heard::Dialog)
            .unwrap();
        assert!(dialog.is_modal());
        assert_eq!(dialog.label(), Some(TITLE));
        let told = dialog.description().unwrap_or_default();
        assert_eq!(told, "Its songs leave this device.");
        assert!(nodes.iter().all(|(_, node)| node.label() != Some("other")));
        assert!(
            rig.runtime.a11y_audit().is_empty(),
            "{:?}",
            rig.runtime.a11y_audit()
        );
        // On the way out the page answers again.
        rig.key(Key::Escape);
        rig.frame(FRAME);
        press(&mut rig, 20.0, 70.0);
        assert_eq!(log(&mut rig), ["dismissed", "other"]);
        rig.rest();
        rig.runtime.update(|app, _| app.open = false);
        assert!(rig.runtime.find_by_role("dialog", TITLE).is_err());
    }
}

/// The keyboard goes back to what had it, or, if that is gone, where the app says.
#[test]
fn a_dialog_hands_the_keyboard_back() {
    for fleeting in [false, true] {
        for way in [Key::Escape, Key::Enter] {
            let app = App {
                open: false,
                fleeting,
                ..asking()
            };
            let mut rig = window((800.0, 600.0), app);
            rig.key(Key::Tab);
            rig.key(Key::Enter);
            rig.rest();
            assert_eq!(focused(&rig).as_deref(), Some("Keep"));
            rig.key(way);
            rig.rest();
            let home = if fleeting { "far" } else { "opener" };
            assert_eq!(focused(&rig).as_deref(), Some(home));
        }
    }
}

/// Escape and a press beside it dismiss it once. A press on it does not, and where nobody said how
/// it is dismissed nothing does but its own answers.
#[test]
fn a_dialog_is_dismissed_only_by_what_may() {
    for stubborn in [false, true] {
        for alert in [false, true] {
            let role = if alert { "alertdialog" } else { "dialog" };
            for beside in [false, true] {
                let mut rig = window(
                    (800.0, 600.0),
                    App {
                        stubborn,
                        alert,
                        ..asking()
                    },
                );
                let [x, y, w, _] = rig.runtime.find_by_role(role, TITLE).unwrap().rect;
                press(&mut rig, x + w * 0.5, y + 8.0);
                assert!(log(&mut rig).is_empty(), "a press on it");
                if beside {
                    press(&mut rig, x - 10.0, y);
                } else {
                    rig.key(Key::Escape);
                }
                rig.rest();
                let wanted: &[&str] = if stubborn { &[] } else { &["dismissed"] };
                assert_eq!(log(&mut rig), wanted, "{role}, beside: {beside}");
                assert_eq!(rig.runtime.state.open, stubborn);
                if stubborn {
                    press(&mut rig, 20.0, 70.0);
                    rig.key(Key::Tab);
                    rig.rest();
                    assert!(log(&mut rig).is_empty(), "the page answers");
                    assert_ne!(focused(&rig).as_deref(), Some("other"));
                    let [x, y, w, h] = rig.runtime.find_by_role("button", "Remove").unwrap().rect;
                    press(&mut rig, x + w * 0.5, y + h * 0.5);
                    assert_eq!(log(&mut rig), ["Remove"]);
                }
            }
        }
    }
}

/// It comes from above and leaves the same way in a third of the time, with everything that was on
/// it, and nothing is left of it. Whoever wants less motion sees it fade in its place.
#[test]
fn a_dialog_keeps_its_content_while_it_goes() {
    for still in [false, true] {
        let mut rig = window(
            (800.0, 600.0),
            App {
                open: false,
                still,
                switches: 1,
                ..asking()
            },
        );
        let before = rig.runtime.elements().len();
        rig.key(Key::Tab);
        rig.key(Key::Enter);
        // Where the headline is, and how much there is of it and of the scrim.
        let seen = |rig: &Bare<App>| {
            let all = rig.runtime.elements();
            let title = all.iter().find(|el| el.role == "heading")?;
            let scrim = all
                .iter()
                .find(|el| el.key.as_deref() == Some("ask/scrim"))?;
            let switch = all.iter().any(|el| el.role == "switch");
            Some((title.rect[1], title.opacity, scrim.opacity, switch))
        };
        let mut film = Vec::new();
        while film.len() < 200 {
            rig.frame(FRAME);
            film.extend(seen(&rig));
            if !rig.runtime.animating() {
                break;
            }
        }
        let came = film.len();
        assert!((25..45).contains(&came), "{came} frames");
        let (rest, whole, dimmed, _) = film[came - 1];
        assert!(whole > 0.99 && dimmed > 0.99);
        let (first, faint, ..) = film[0];
        assert!(faint < 0.5);
        // Two pages through one another cannot be read, so on its way it is opaque.
        let through = |film: &[(f32, f32, f32, bool)]| {
            film.iter().filter(|(_, seen, ..)| *seen < 0.99).count()
        };
        assert!(still || through(&film) < 4, "{film:?}");
        assert!(
            if still {
                (first - rest).abs() < 0.01
            } else {
                first < rest - 20.0
            },
            "{first} {rest}"
        );
        // Only down, and never past its place.
        assert!(
            film.windows(2).all(|two| two[1].0 >= two[0].0 - 0.01),
            "{film:?}"
        );

        rig.key(Key::Escape);
        let mut film = Vec::new();
        for _ in 0..60 {
            rig.frame(FRAME);
            film.extend(seen(&rig));
        }
        assert!((5..14).contains(&film.len()), "{} frames", film.len());
        assert!(
            film.iter().all(|(_, _, _, switch)| *switch),
            "without its content"
        );
        assert!(film.windows(2).all(|two| two[1].1 <= two[0].1), "{film:?}");
        assert!(still || through(&film) < 4, "{film:?}");
        let last = film[film.len() - 1].0;
        assert!(
            if still {
                (last - rest).abs() < 0.01
            } else {
                last < rest - 5.0
            },
            "{last} {rest}"
        );
        assert_eq!(rig.runtime.elements().len(), before);
        assert!(!rig.runtime.animating());
    }
}

/// Text that scrolls can be read to its end with the keyboard, though nothing in it has focus.
#[test]
fn the_keyboard_scrolls_what_a_dialog_says() {
    let mut rig = window(
        (412.0, 600.0),
        App {
            text: "Another line of it.\n".repeat(60),
            ..asking()
        },
    );
    let head = |rig: &Bare<App>| {
        let all = rig.runtime.elements();
        let text = all.iter().find(|el| el.key.as_deref() == Some("ask/words"));
        text.unwrap().rect[1]
    };
    let from = head(&rig);
    rig.key(Key::PageDown);
    rig.rest();
    assert!(head(&rig) < from - 100.0, "{from} to {}", head(&rig));
}
