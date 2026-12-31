//! What is found, and what is said about files that change, go and come back.

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use sung_files::{Known, Step, look, plain_name, read, read_all, track_id};
use sung_process::Stop;
use sung_testkit::Dice;

use crate::{Shelf, link, song, song_with_picture};

#[test]
fn only_what_is_new_or_changed_is_read() {
    let home = tempfile::tempdir().unwrap();
    let home = plain_name(home.path());
    song(
        &home.join("one/01.flac"),
        &["title=A", "album=One", "artist=Ann"],
    );
    song(
        &home.join("one/02.MP3"),
        &["title=B", "album=One", "artist=Ann"],
    );
    song(&home.join("one/deep/er/c.ogg"), &[]);
    song(&home.join(".Trash/files/d.flac"), &["title=Rubbish"]);
    fs::write(home.join("one/notes.txt"), "words").unwrap();
    fs::write(home.join("one/broken.flac"), "no music").unwrap();
    fs::create_dir(home.join("one/folder.mp3")).unwrap();
    // It leads round in a circle, and this one to a song that is there already.
    link(&home, &home.join("one/round"));
    link(&home.join("one/01.flac"), &home.join("one/again.flac"));
    link(&home.join("nowhere.flac"), &home.join("one/lost.flac"));

    let mut shelf = Shelf::default();
    let first = shelf.look(&[&home]);
    // Without a title it is called what its file is.
    assert_eq!(shelf.titles(), ["A", "B", "c"]);
    assert_eq!((first.unread, first.is_cut), (1, false));
    assert!(first.gone.is_empty() && first.absent.is_empty());
    let watched: Vec<_> = first
        .watch
        .iter()
        .map(|path| path.strip_prefix(&home).unwrap())
        .collect();
    let folders = ["", "one", "one/deep", "one/deep/er", "one/folder.mp3"];
    assert_eq!(watched, folders.map(Path::new));

    let again = shelf.look(&[&home]);
    assert_eq!((shelf.read(), again.unread, again.bad.len()), (0, 0, 1));

    let id = shelf.named("A").track.id.clone();
    assert_eq!(id, track_id(&home.join("one").join("01.flac")));
    song(&home.join("one/01.flac"), &["title=A2", "album=One"]);
    shelf.look(&[&home]);
    assert_eq!((shelf.read(), &shelf.named("A2").track.id), (1, &id));
}

#[test]
fn what_is_gone_is_marked_and_comes_back() {
    let home = tempfile::tempdir().unwrap();
    let home = plain_name(home.path());
    for name in ["a", "b"] {
        song(&home.join("music").join(name).with_extension("flac"), &[]);
    }
    let other = home.join("other/x.flac");
    song(&other, &[]);
    let music = home.join("music");
    let mut shelf = Shelf::default();
    shelf.look(&[&music]);
    // Added by itself.
    let found = read(&other, &Stop::new()).unwrap().unwrap();
    let file = sung_files::KnownFile {
        id: found.track.id.clone(),
        stamp: found.stamp.clone(),
        gone: false,
    };
    shelf.known.files.insert(found.path.clone(), file);
    shelf.songs.insert(found.track.id.0.to_string(), found);

    fs::rename(music.join("a.flac"), home.join("a.flac")).unwrap();
    fs::remove_file(&other).unwrap();
    let looked = shelf.look(&[&music]);
    assert_eq!((looked.gone.len(), shelf.titles()), (2, vec!["b"]));
    assert_eq!(shelf.look(&[&music]).gone, [], "it is said once");

    fs::rename(home.join("a.flac"), music.join("a.flac")).unwrap();
    let looked = shelf.look(&[&music]);
    assert_eq!((looked.back.len(), shelf.read()), (1, 0));
    assert_eq!(shelf.titles(), ["a", "b"]);
}

#[test]
fn a_disk_that_is_not_plugged_in_loses_nothing() {
    let home = tempfile::tempdir().unwrap();
    let home = plain_name(home.path());
    let disk = home.join("media/disk");
    song(&disk.join("a.flac"), &[]);
    song(&home.join("music/b.flac"), &[]);
    let folders = [&*home.join("music"), &*disk];
    let mut shelf = Shelf::default();
    shelf.look(&folders);
    let aside = home.join("aside");
    fs::rename(&disk, &aside).unwrap();
    // Not there at all, and there but empty, as a place to mount a disk is.
    for _ in 0..2 {
        let looked = shelf.look(&folders);
        assert_eq!(looked.absent, [&*disk]);
        assert_eq!((looked.gone, shelf.titles()), (vec![], vec!["a", "b"]));
        assert!(
            looked.watch.contains(&home.join("media")),
            "it is waited for"
        );
        fs::create_dir_all(&disk).unwrap();
    }
    fs::remove_dir(&disk).unwrap();
    fs::rename(&aside, &disk).unwrap();
    let looked = shelf.look(&folders);
    assert_eq!(looked.absent, <[std::path::PathBuf; 0]>::default());
    assert_eq!(shelf.read(), 0, "nothing has to be read again");
}

/// On Windows nobody can shut a folder without a program that changes its rights.
#[cfg(unix)]
#[test]
fn a_folder_that_may_not_be_read_loses_nothing() {
    use std::os::unix::fs::PermissionsExt as _;
    let home = tempfile::tempdir().unwrap();
    let home = plain_name(home.path());
    song(&home.join("a.flac"), &[]);
    song(&home.join("shut/b.flac"), &[]);
    let mut shelf = Shelf::default();
    shelf.look(&[&home]);
    let shut = |mode| fs::set_permissions(home.join("shut"), fs::Permissions::from_mode(mode));
    shut(0o000).unwrap();
    let looked = shelf.look(&[&home]);
    shut(0o755).unwrap();
    assert_eq!((looked.gone, shelf.titles()), (vec![], vec!["a", "b"]));
}

#[test]
fn covers_beside_and_inside() {
    let home = tempfile::tempdir().unwrap();
    let home = plain_name(home.path());
    let inside = |name: &str, album: &str| {
        song_with_picture(&home.join(name), &["artist=Ann", &format!("album={album}")]);
    };
    inside("in/1.mp3", "One");
    inside("in/2.mp3", "One");
    inside("in/3.mp3", "Two");
    song(&home.join("beside/4.flac"), &["album=Four"]);
    fs::write(home.join("beside/Cover.jpg"), "first").unwrap();
    song(&home.join("none/5.flac"), &[]);
    let mut shelf = Shelf::default();
    shelf.look(&[&home]);
    let art = |shelf: &Shelf, title: &str| shelf.named(title).track.art.clone();
    let one = art(&shelf, "1").unwrap();
    assert_eq!(
        Some(&one),
        art(&shelf, "2").as_ref(),
        "one picture for one album"
    );
    assert_ne!(Some(&one), art(&shelf, "3").as_ref());
    assert!(one.own_file().unwrap().starts_with(home.join("in")));
    let four = art(&shelf, "4").unwrap();
    assert_eq!(four.own_file(), Some(&*home.join("beside/Cover.jpg")));
    assert_eq!(art(&shelf, "5"), None);
    // Another picture under the same name is another picture.
    fs::write(home.join("beside/Cover.jpg"), "the second").unwrap();
    shelf.look(&[&home]);
    assert_eq!(shelf.read(), 1);
    assert_ne!(art(&shelf, "4"), Some(four));
}

#[test]
fn albums_with_guests_stay_together() {
    let home = tempfile::tempdir().unwrap();
    let path = |name: &str| home.path().join(name);
    let common = ["album=Best", "album_artist=Various"];
    song(&path("1.flac"), &[&common[..], &["artist=Ann"]].concat());
    song(&path("2.flac"), &[&common[..], &["artist=Bob"]].concat());
    song(&path("3.flac"), &["album=Best", "artist=Ann"]);
    let album = |name: &str| {
        let found = read(&path(name), &Stop::new()).unwrap().unwrap();
        found.track.album.unwrap().id
    };
    assert_eq!(album("1.flac"), album("2.flac"));
    assert_ne!(album("1.flac"), album("3.flac"));
}

#[test]
fn stopping_ends_it_soon_and_calls_nothing_gone() {
    let home = tempfile::tempdir().unwrap();
    let home = plain_name(home.path());
    // Of a kind that is asked about with a program, which takes a while.
    song(&home.join("0.wav"), &[]);
    for number in 1..200 {
        fs::copy(home.join("0.wav"), home.join(format!("{number}.wav"))).unwrap();
    }
    let mut shelf = Shelf::default();
    shelf.look(&[&home]);
    assert_eq!(shelf.titles().len(), 200);
    fs::remove_file(home.join("7.wav")).unwrap();
    let stop = Stop::new();
    stop.stop();
    let looked = look(std::slice::from_ref(&home), &shelf.known, &stop, &|_| {});
    assert_eq!(looked.gone, []);

    // In the middle of reading.
    let stop = Stop::new();
    let read = AtomicUsize::new(0);
    let begin = std::time::Instant::now();
    look(&[home], &Known::default(), &stop, &|step| match step {
        Step::Found(found) => {
            read.fetch_add(found.len(), Ordering::Relaxed);
        }
        Step::Reading { done, .. } if done > 0 => stop.stop(),
        _ => {}
    });
    assert!(begin.elapsed() < Duration::from_secs(5));
    let read = read.into_inner();
    assert!((1..199).contains(&read), "{read}");
}

#[test]
fn single_files_are_read_once_each() {
    let home = tempfile::tempdir().unwrap();
    let path = |name: &str| home.path().join(name);
    song(&path("a.flac"), &[]);
    fs::write(path("words.txt"), "words").unwrap();
    fs::write(path("bad.mp3"), "words").unwrap();
    let files = [
        "a.flac",
        "../a.flac",
        "a.flac",
        "words.txt",
        "bad.mp3",
        "none.mp3",
    ]
    .map(path);
    let found = AtomicUsize::new(0);
    let looked = read_all(&files, &Stop::new(), &|step| {
        if let Step::Found(songs) = step {
            found.fetch_add(songs.len(), Ordering::Relaxed);
        }
    });
    assert_eq!((found.into_inner(), looked.unread), (1, 4));
}

/// Somebody pulls the disk out while its songs are read. They are not to blame, and are read when
/// it is back.
#[test]
fn songs_of_a_disk_that_was_pulled_out_are_read_when_it_is_back() {
    let home = tempfile::tempdir().unwrap();
    let home = plain_name(home.path());
    let (disk, away) = (home.join("disk"), home.join("away"));
    for name in ["a", "b", "c", "d", "e"] {
        song(&disk.join(name).with_extension("flac"), &[]);
    }
    fs::write(disk.join("bad.flac"), "no music").unwrap();
    let mut known = Known::default();
    let pull = |step: Step| {
        if matches!(step, Step::Reading { done: 0, .. }) && disk.exists() {
            fs::rename(&disk, &away).unwrap();
        }
    };
    let folders = [disk.clone()];
    let looked = look(&folders, &known, &Stop::new(), &pull);
    assert_eq!((looked.unread, looked.bad.len()), (6, 0));
    fs::rename(&away, &disk).unwrap();
    known.bad = looked.bad;
    let songs = AtomicUsize::new(0);
    let count = |step: Step| {
        if let Step::Found(found) = step {
            songs.fetch_add(found.len(), Ordering::Relaxed);
        }
    };
    let looked = look(&folders, &known, &Stop::new(), &count);
    assert_eq!(songs.into_inner(), 5);
    // What is no music is remembered as before.
    assert_eq!((looked.unread, looked.bad.len()), (1, 1));
}

/// However a folder is reached, its files have the one name that the system gives them, and links
/// to files stand for those.
#[test]
fn every_file_has_its_one_name() {
    let home = tempfile::tempdir().unwrap();
    let (real, away) = (home.path().join("Music"), home.path().join("away"));
    song(&away.join("far.flac"), &[]);
    let mut dice = Dice(5);
    let mut folders = vec![real.clone()];
    for number in 0..12 {
        let folder = dice.one(&folders).join(format!("Ünï {number}"));
        fs::create_dir_all(&folder).unwrap();
        folders.push(folder);
    }
    let mut wanted: Vec<std::path::PathBuf> = Vec::new();
    for number in 0..40 {
        let name = dice.one(&folders).join(format!("{number}.flac"));
        match dice.below(4) {
            0 => link(&away.join("far.flac"), &name),
            1 if !wanted.is_empty() => link(dice.one(&wanted), &name),
            2 => {
                link(&home.path().join("nowhere.flac"), &name);
                continue;
            }
            _ => drop(fs::copy(away.join("far.flac"), &name).unwrap()),
        }
        wanted.push(name);
    }
    let mut wanted: Vec<_> = wanted.iter().map(|path| plain_name(path)).collect();
    wanted.sort();
    wanted.dedup();
    let other = home.path().join("link");
    link(&real, &other);
    for root in [&real, &other, &home.path().join("away/../Music")] {
        let mut shelf = Shelf::default();
        shelf.look(&[root]);
        let mut found: Vec<_> = shelf.known.files.into_keys().collect();
        found.sort();
        assert_eq!(found, wanted, "{}", root.display());
    }
}
