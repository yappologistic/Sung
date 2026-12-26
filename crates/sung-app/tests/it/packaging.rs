//! The files the desktop reads about the program, against the program itself. If a name in them
//! were another, the shell would show the window without its icon, or a line of the launcher's
//! menu would do nothing, and no tool would say so.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use sung_app::{ID, Launch, TITLE};

fn packaging() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging")
}

fn read(ending: &str) -> String {
    std::fs::read_to_string(packaging().join(format!("{ID}{ending}"))).unwrap()
}

/// The groups of a desktop entry and what they say.
fn entry() -> BTreeMap<String, BTreeMap<String, String>> {
    let mut groups: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut group = String::new();
    for line in read(".desktop").lines() {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            name.clone_into(&mut group);
        } else if let Some((key, value)) = line.split_once('=') {
            let twice = groups.entry(group.clone()).or_default();
            assert!(twice.insert(key.into(), value.into()).is_none(), "{key}");
        }
    }
    groups
}

#[test]
fn the_shell_finds_the_window_its_name_and_its_icon() {
    let entry = &entry()["Desktop Entry"];
    assert_eq!(entry["Name"], TITLE);
    assert_eq!(entry["Icon"], ID);
    assert_eq!(entry["StartupWMClass"], ID);
    let about = read(".metainfo.xml");
    for line in [
        format!("<id>{ID}</id>"),
        format!("<name>{TITLE}</name>"),
        format!("<launchable type=\"desktop-id\">{ID}.desktop</launchable>"),
        format!("<icon type=\"stock\">{ID}</icon>"),
    ] {
        assert!(about.contains(&line), "{line}");
    }
    for picture in [".svg", "-symbolic.svg", "-48.png", "-256.png"] {
        assert!(packaging().join(format!("{ID}{picture}")).exists());
    }
}

#[test]
fn every_line_of_the_launcher_does_something() {
    let entry = entry();
    let launch = |group: &str| {
        let exec = &entry[group]["Exec"];
        let mut words = exec.split(' ');
        assert_eq!(words.next(), Some("sung-next"), "{exec}");
        // The launcher puts a link there, or nothing.
        let words = words.filter(|word| *word != "%u").map(OsString::from);
        Launch::read(words).unwrap()
    };
    assert_eq!(launch("Desktop Entry"), Launch::Open);
    let actions = entry["Desktop Entry"]["Actions"].split_terminator(';');
    let mut seen = 0;
    for action in actions {
        let group = format!("Desktop Action {action}");
        assert!(matches!(launch(&group), Launch::Do(_)), "{action}");
        assert_ne!(entry[&group]["Name"], "");
        seen += 1;
    }
    assert_eq!(seen, entry.len() - 1, "a group that no action names");
    assert!(seen > 0);
}
