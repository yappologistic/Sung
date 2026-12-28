//! What disks and folders are like on Windows and macOS.

use std::fs;
use std::path::Path;

use sung_files::plain_name;

use crate::{Shelf, song};

fn hide(path: &Path) {
    let mut program = if cfg!(windows) {
        let mut attrib = std::process::Command::new("attrib");
        attrib.arg("+h");
        attrib
    } else {
        let mut chflags = std::process::Command::new("chflags");
        chflags.arg("hidden");
        chflags
    };
    assert!(program.arg(path).status().unwrap().success());
}

#[test]
fn what_the_system_hides_is_passed_over() {
    let home = tempfile::tempdir().unwrap();
    let home = plain_name(home.path());
    song(&home.join("a.flac"), &[]);
    song(&home.join("b.flac"), &[]);
    song(&home.join("bin/c.flac"), &[]);
    fs::write(home.join("Folder.jpg"), "picture").unwrap();
    for name in ["b.flac", "bin", "Folder.jpg"] {
        hide(&home.join(name));
    }
    let mut shelf = Shelf::default();
    let looked = shelf.look(&[&home]);
    assert_eq!(shelf.titles(), ["a"]);
    assert_eq!(looked.watch, [&*home]);
    // Windows' own player hides the covers it saves.
    let art = shelf.named("a").track.art.clone().unwrap();
    assert_eq!(art.own_file(), Some(&*home.join("Folder.jpg")));
}

/// Another way to write a folder does not make its songs others, and a folder that is written in
/// other letters from now on has them once.
#[test]
fn small_and_capital_letters_are_the_same_folder() {
    let home = tempfile::tempdir().unwrap();
    let home = plain_name(home.path());
    song(&home.join("Music/One.flac"), &[]);
    assert_eq!(
        plain_name(&home.join("mUSIC/oNE.flac")),
        home.join("Music/One.flac")
    );
    let mut shelf = Shelf::default();
    shelf.look(&[&home.join("Music")]);
    let looked = shelf.look(&[&home.join("mUSIC")]);
    assert_eq!(
        (shelf.read(), looked.gone, looked.absent),
        (0, vec![], vec![])
    );
    fs::rename(home.join("Music"), home.join("music")).unwrap();
    let looked = shelf.look(&[&home.join("Music")]);
    assert_eq!((looked.gone.len(), shelf.titles()), (1, vec!["One"]));
    let looked = shelf.look(&[&home.join("Music")]);
    assert_eq!((shelf.read(), looked.gone), (0, vec![]));
}

/// A program and a project have sounds in them, which are not songs of a library.
#[cfg(target_os = "macos")]
#[test]
fn packages_are_not_folders() {
    let home = tempfile::tempdir().unwrap();
    let home = plain_name(home.path());
    song(&home.join("Player.app/Contents/ding.aiff"), &[]);
    song(&home.join("Vol. 2/a.flac"), &[]);
    // What a Mac leaves on disks of others.
    fs::write(home.join("Vol. 2/._a.flac"), "more about it").unwrap();
    let mut shelf = Shelf::default();
    let looked = shelf.look(&[&home]);
    assert_eq!((shelf.titles(), looked.unread), (vec!["a"], 0));
}

/// The same letters can be written as one sign or as two, and the disk takes both.
#[cfg(target_os = "macos")]
#[test]
fn letters_with_marks_are_the_same_however_they_are_written() {
    let home = tempfile::tempdir().unwrap();
    let home = plain_name(home.path());
    let (one, two) = ("Caf\u{e9}.flac", "Cafe\u{301}.flac");
    song(&home.join(one), &[]);
    assert_eq!(plain_name(&home.join(two)), home.join(one));
}

/// Names longer than the 260 letters that old programs take, and a folder in the network.
#[cfg(windows)]
#[test]
fn long_names_and_the_network_are_read() {
    let home = tempfile::tempdir().unwrap();
    let home = plain_name(home.path());
    song(&home.join("a.flac"), &["title=A"]);
    let mut deep = home.clone();
    for _ in 0..4 {
        deep.push("x".repeat(80));
    }
    fs::create_dir_all(&deep).unwrap();
    fs::copy(home.join("a.flac"), deep.join("b.flac")).unwrap();
    let mut shelf = Shelf::default();
    let looked = shelf.look(&[&home]);
    assert_eq!((looked.unread, shelf.titles()), (0, vec!["A", "A"]));

    // Every disk can be reached like this by whoever administers the computer.
    let text = home.to_str().unwrap();
    let share = format!(r"\\localhost\{}$\{}", &text[..1], &text[3..]);
    let mut shelf = Shelf::default();
    fs::remove_dir_all(home.join("x".repeat(80))).unwrap();
    let looked = shelf.look(&[Path::new(&share)]);
    assert_eq!((looked.unread, shelf.titles()), (0, vec!["A"]));
    let path = &shelf.named("A").path;
    assert_eq!(path, &Path::new(&share).join("a.flac"));
}
