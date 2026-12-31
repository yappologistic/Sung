//! Every scene at every kind of window: nothing overlaps, nothing is cut, every control has a
//! name and is large enough, and every text can be read.

use std::collections::HashSet;

use rune::rune_a11y::{Role, TreeUpdate};
use rune::{A11yAuditOptions, A11yAuditRule, ElementInfo, Key, OverflowKind, Pick};

use crate::rig::{Rig, Screen};
use crate::scenes::SCENES;

/// Checks all the scenes in a window of this size: light at the normal scale and dark at
/// another, since colours do not depend on scale nor places on the theme. Each on a thread of its
/// own.
fn check(size: (f32, f32), scale: f32, part: usize) {
    let bright = Screen {
        size,
        scale: 1.0,
        dark: false,
    };
    let dim = Screen {
        size,
        scale,
        dark: true,
    };
    let faults: Vec<(String, String)> = std::thread::scope(|threads| {
        let light = threads.spawn(|| walk(bright, part));
        let dark = walk(dim, part);
        light.join().unwrap().into_iter().chain(dark).collect()
    });
    // The same fault in every scene hides the others: it is told once, for the first of them.
    let mut told = HashSet::new();
    let shown: Vec<String> = faults
        .iter()
        .filter(|(_, fault)| told.insert(fault.clone()))
        .map(|(scene, fault)| format!("{scene}: {fault}"))
        .take(40)
        .collect();
    assert!(
        faults.is_empty(),
        "{} faults\n{}",
        faults.len(),
        shown.join("\n")
    );
}

/// The scenes of one part on this screen with their faults.
fn walk(screen: Screen, part: usize) -> Vec<(String, String)> {
    let mut faults = Vec::new();
    #[expect(
        clippy::disallowed_methods,
        reason = "`SCENE=menu` looks at the scenes with that in their name, for whoever works on them"
    )]
    let only = std::env::var("SCENE").unwrap_or_default();
    let mine = SCENES.iter().skip(part).step_by(PARTS);
    for scene in mine.filter(|scene| scene.name.contains(&only)) {
        let mut rig = Rig::scene(scene, screen);
        let (width, height) = screen.size;
        let name = format!("{} {width}x{height} at {}", scene.name, screen.scale);
        // The interface may be larger than usual, and then its window holds fewer points.
        let size = rig.runtime().viewport();
        let found = look(&mut rig, size).into_iter();
        faults.extend(found.map(|fault| (name.clone(), fault)));
    }
    faults
}

pub(crate) fn look(rig: &mut Rig, size: (f32, f32)) -> Vec<String> {
    let mut faults = Vec::new();
    let all = rig.elements();
    let runtime = rig.runtime();
    let options = A11yAuditOptions::all()
        .min_target_size(48.0)
        // Two songs may have the same name.
        .disable(A11yAuditRule::DuplicateSiblingName);
    for issue in runtime.a11y_audit_with(&options) {
        let key = issue.key.as_deref().unwrap_or_default();
        let known = match issue.rule {
            // A name in a line of text is a link the height of the line (WCAG 2.5.8, inline).
            // The handle between two panes is as wide as WCAG asks for (2.5.8, 24). More of it
            // would lie over the buttons at the ends of the rows on both sides.
            // The ten bands of the tone share the width of the window. Each has all of its height
            // and more than those 24.
            // The edge of a column is as high as the names there, and wider it would lie over them.
            // The arrow keys move it too, and the menu shows and hides what it is for.
            A11yAuditRule::SmallTarget => {
                ["page artist", "side handle"].contains(&key)
                    || ["by ", "edge "].iter().any(|of| key.starts_with(of))
                    || (issue.role == "slider" && key.starts_with("tone "))
            }
            // It holds a button, whose words are the button's and not its own. A switch says in
            // its description what is written under its name.
            // An artist's name stands on the photo and its shade, and the name of a place on the
            // pill that glides there. Those lie beside them in the tree and are not looked at.
            A11yAuditRule::LowTextContrast => key == "name" || key.ends_with("/beside"),
            A11yAuditRule::LabelInNameMismatch => key == "top result" || issue.role == "switch",
            _ => false,
        };
        if known {
            continue;
        }
        faults.push(format!(
            "{:?} {} {:?} {}",
            issue.rule, issue.role, issue.key, issue.detail
        ));
    }
    for issue in runtime.overflow_warnings() {
        // An icon button at the end of a row reaches into the margin, so that its glyph, not its
        // target, lines up with the edge of the text.
        let hangs = [
            "more",
            "grip",
            "page like",
            "page shuffle",
            "page outputs",
            // Discs smaller than their targets.
            "colours",
        ];
        if issue.kind == OverflowKind::Escape && hangs.iter().any(|end| issue.path.ends_with(end)) {
            continue;
        }
        faults.push(format!("{:?} {} {}", issue.kind, issue.path, issue.message));
    }
    faults.extend(
        runtime
            .duplicate_keys()
            .iter()
            .map(|key| format!("twice: {key:?}")),
    );
    faults.extend(
        runtime
            .key_warnings()
            .unwrap_or_default()
            .iter()
            .map(ToString::to_string),
    );
    faults.extend(runtime.live_only_warnings().iter().map(ToString::to_string));
    faults.extend(runtime.portal_warnings().iter().map(ToString::to_string));
    faults.extend(untold(&runtime.accessibility_tree()));
    faults.extend(collisions(&all));
    faults.extend(outside(&all, size));
    faults
}

/// What stands beside a control for the eye and is not told to a screen reader (WCAG 4.1.2,
/// "Name, Role, Value").
fn untold(tree: &TreeUpdate) -> Vec<String> {
    let mut faults = Vec::new();
    for (_, node) in &tree.nodes {
        let lacks = match node.role() {
            // A share of the way says little about a song or a speed.
            // A song of unknown length has a line in place of one.
            Role::Slider if node.is_disabled() => continue,
            Role::Slider if node.value().is_none() => "its value in words",
            Role::Slider if node.numeric_value().is_none() => "its value",
            Role::Switch | Role::RadioButton | Role::MenuItemRadio | Role::CheckBox
                if node.toggled().is_none() =>
            {
                "whether it is on"
            }
            Role::Tab | Role::ListBoxOption if node.is_selected().is_none() => {
                "whether it is the one"
            }
            Role::Dialog | Role::Menu | Role::List if node.label().is_none() => "a name",
            _ => continue,
        };
        let name = [node.author_id(), node.label()];
        faults.push(format!("{:?} {name:?} lacks {lacks}", node.role()));
    }
    faults
}

/// The parts of the window that lie over one another on purpose. Inside one, nothing does.
const LAYERS: [&str; 18] = [
    "welcome",
    "inside",
    "tops",
    "close page",
    "page faces",
    "playing more",
    "page stages",
    "stages",
    "dialog",
    "menu",
    "snackbar",
    "chosen bar",
    "volume panel",
    "player",
    "navigation",
    "now playing",
    "main",
    "side",
];

/// Which layer an element is in, and whether it is in a bar that stays while the page scrolls
/// under it.
fn layer(all: &[ElementInfo], at: usize) -> (&str, bool) {
    let name = all[at].path.rsplit('/').find(|part| LAYERS.contains(part));
    let mut holders = std::iter::successors(Some(at), |at| all[*at].parent);
    (
        name.unwrap_or_default(),
        holders.any(|at| all[at].stuck > 0.0),
    )
}

/// Whether two lie in the very same place, but for what is lost in adding it up in another order.
fn on(a: &ElementInfo, b: &ElementInfo) -> bool {
    a.rect
        .iter()
        .zip(b.rect)
        .all(|(a, b)| (a - b).abs() < 0.001)
}

/// Texts and controls of one layer that lie over one another without one holding the other.
fn collisions(all: &[ElementInfo]) -> Vec<String> {
    let solid: Vec<(usize, &ElementInfo)> = all
        .iter()
        .enumerate()
        .filter(|(_, e)| e.focusable || e.text.as_ref().is_some_and(|text| !text.trim().is_empty()))
        // A piece of glass that is away is still written.
        .filter(|(_, e)| e.visible[2] > 0.0 && e.visible[3] > 0.0 && e.opacity > 0.0)
        .collect();
    let holds = |outer: usize, inner: usize| {
        std::iter::successors(Some(inner), |at| all[*at].parent).any(|at| at == outer)
    };
    let mut faults = Vec::new();
    for (n, (i, a)) in solid.iter().enumerate() {
        for (j, b) in &solid[n + 1..] {
            // The words of a choice are drawn twice in one place, once in the ink of the marker
            // and cut to it, and lie on the button they name.
            let words = a.text.is_some() && [&b.text, &b.label].contains(&&a.text);
            if words && (on(a, b) || b.role == "radio") {
                continue;
            }
            // The name of a field is written in the upper part of its box, beside it in the tree.
            // What a secret field is called is not told here.
            if a.role == "textbox" && a.parent == b.parent && b.text.is_some() {
                continue;
            }
            let [ax, ay, aw, ah] = a.visible;
            let [bx, by, bw, bh] = b.visible;
            let wide = (ax + aw).min(bx + bw) - ax.max(bx);
            let high = (ay + ah).min(by + bh) - ay.max(by);
            if wide > 1.0
                && high > 1.0
                && layer(all, *i) == layer(all, *j)
                && !holds(*i, *j)
                && !holds(*j, *i)
            {
                faults.push(format!(
                    "{} {:?} {:?} lies over {} {:?} {:?} by {wide}x{high}",
                    a.path, a.text, a.rect, b.path, b.text, b.rect
                ));
            }
        }
    }
    faults
}

/// Controls that float and are partly outside the window.
fn outside(all: &[ElementInfo], (width, height): (f32, f32)) -> Vec<String> {
    let mut faults = Vec::new();
    for (at, element) in all.iter().enumerate() {
        let [x, y, w, h] = element.rect;
        let floats = [
            "tops",
            "inside",
            "dialog",
            "menu",
            "snackbar",
            "player",
            "navigation",
        ];
        let mut holders = std::iter::successors(Some(at), |at| all[*at].parent);
        if element.focusable
            // What scrolls may be anywhere: it is cut where it ends.
            && !holders.any(|at| all[at].scroll_axes[1])
            && floats.contains(&layer(all, at).0)
            && (x < -0.5 || y < -0.5 || x + w > width + 0.5 || y + h > height + 0.5)
        {
            faults.push(format!("{} is outside at {:?}", element.path, element.rect));
        }
    }
    faults
}

/// Into how many tests the scenes of one size are cut. One alone would be cut off on a busy
/// machine, where nobody can tell slow from stuck.
const PARTS: usize = 5;

/// A test for every part of the scenes at a size.
macro_rules! sizes {
    ($($name:ident: $size:expr, $scale:expr;)*) => {$(
        mod $name {
            #[test]
            fn first() {
                super::check($size, $scale, 0);
            }
            #[test]
            fn second() {
                super::check($size, $scale, 1);
            }
            #[test]
            fn third() {
                super::check($size, $scale, 2);
            }
            #[test]
            fn fourth() {
                super::check($size, $scale, 3);
            }
            #[test]
            fn fifth() {
                super::check($size, $scale, 4);
            }
        }
    )*};
}

sizes! {
    // The smallest window.
    at_least: (360.0, 480.0), 1.0;
    at_360: (360.0, 640.0), 2.0;
    at_420: (420.0, 760.0), 1.25;
    at_600: (600.0, 480.0), 1.5;
    at_720: (720.0, 800.0), 2.0;
    at_840: (840.0, 600.0), 1.5;
    at_1000: (1000.0, 700.0), 1.25;
    at_1200: (1200.0, 800.0), 2.0;
    at_1600: (1600.0, 900.0), 1.75;
    at_1920: (1920.0, 1080.0), 1.5;
}

/// A scene that does not show what it is named for says nothing about it.
#[test]
fn the_volume_and_its_outputs_are_there_to_be_looked_at() {
    for size in [
        (360.0, 640.0),
        (420.0, 760.0),
        (720.0, 800.0),
        (1200.0, 800.0),
    ] {
        let screen = Screen::new(size.0, size.1);
        for (scene, control) in [("volume", "level"), ("outputs", "outputs")] {
            let mut rig = Rig::named(scene, screen);
            let mut shown = |name: &str| rig.has(name) && rig.find(name).opacity > 0.0;
            let there = match control {
                "level" => shown("bar volume level") || shown("page volume level"),
                _ => shown("menu"),
            };
            assert!(there, "{scene} at {size:?}");
        }
    }
}

/// Tab goes round in every scene, and what it stops at is in sight and under nothing (WCAG 2.4.3,
/// "Focus Order", and 2.4.11, "Focus Not Obscured"). That a ring is drawn there Rune sees to: a
/// control without one of its own has the default one.
fn walk_by_keys(size: (f32, f32), part: usize) {
    /// More stops than any scene has.
    const STOPS: usize = 200;
    let mut faults = Vec::new();
    for scene in SCENES.iter().skip(part).step_by(PARTS) {
        let mut rig = Rig::scene(scene, Screen::new(size.0, size.1));
        let height = rig.runtime().viewport().1;
        let mut seen: Vec<String> = Vec::new();
        if rig.has("resting") {
            // The controls are away. A first press brings them back and does nothing else.
            rig.key(Key::Tab);
            rig.rest(0.5);
        }
        for _ in 0..STOPS {
            rig.key(Key::Tab);
            rig.rest(0.5);
            let Some(at) = rig.elements().into_iter().find(|el| el.focused) else {
                faults.push(format!("{}: nothing after {:?}", scene.name, seen.last()));
                break;
            };
            if seen.contains(&at.path) {
                break;
            }
            let [x, y, w, h] = at.visible;
            let whole = at.rect[2] * at.rect[3];
            let middle = (x + w / 2.0, y + h / 2.0);
            let pick = Pick::new().interactive(true);
            let over = rig.runtime().element_at_with(middle.0, middle.1, pick);
            let over = over.map(|over| over.path().to_owned());
            // What it holds may be pressed on its own, and what holds it is not over it.
            // The volume is opened over the page and goes with Escape, which leaves the focus: such
            // a thing hides nothing (2.4.11, note 2).
            let clear = over.as_ref().is_some_and(|over| {
                over.starts_with(&at.path)
                    || at.path.starts_with(over.as_str())
                    || over.contains("/volume panel/")
            });
            // What is taller than its place cannot be seen whole.
            if w * h < whole / 2.0 && at.rect[3] < height / 2.0 {
                faults.push(format!(
                    "{}: {} is cut to {:?}",
                    scene.name, at.path, at.visible
                ));
            } else if !clear {
                faults.push(format!("{}: {} is under {over:?}", scene.name, at.path));
            }
            seen.push(at.path);
        }
        if seen.len() == STOPS {
            faults.push(format!("{}: Tab does not come round", scene.name));
        }
    }
    let mut told = HashSet::new();
    faults.retain(|fault| told.insert(fault.split_once(": ").map(|(_, what)| what.to_owned())));
    faults.truncate(40);
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// A test for every part of the scenes at a size.
macro_rules! walks {
    ($($name:ident: $size:expr, $part:expr;)*) => {$(
        #[test]
        fn $name() {
            walk_by_keys($size, $part);
        }
    )*};
}

walks! {
    tab_narrow_first: (420.0, 760.0), 0;
    tab_narrow_second: (420.0, 760.0), 1;
    tab_narrow_third: (420.0, 760.0), 2;
    tab_narrow_fourth: (420.0, 760.0), 3;
    tab_narrow_fifth: (420.0, 760.0), 4;
    tab_wide_first: (1200.0, 800.0), 0;
    tab_wide_second: (1200.0, 800.0), 1;
    tab_wide_third: (1200.0, 800.0), 2;
    tab_wide_fourth: (1200.0, 800.0), 3;
    tab_wide_fifth: (1200.0, 800.0), 4;
}
