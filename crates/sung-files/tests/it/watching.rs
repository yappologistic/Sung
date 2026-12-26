//! Noticing changes, and nothing else.

use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant, SystemTime};

use sung_files::Watch;

const SOON: Duration = Duration::from_secs(8);
/// Longer than it waits for more to happen.
const QUIET: Duration = Duration::from_millis(2_300);

fn watch(folders: Vec<PathBuf>) -> (Watch, Receiver<()>) {
    let (say, heard) = channel();
    let watch = Watch::new(move || say.send(()).unwrap()).unwrap();
    watch.set(folders, SystemTime::now() + Duration::from_secs(1));
    // There is no sign that it has begun; this is a hundred times as long as it takes.
    std::thread::sleep(Duration::from_millis(100));
    (watch, heard)
}

#[test]
fn many_changes_are_one_and_words_are_none() {
    let home = tempfile::tempdir().unwrap();
    let path = |name: &str| home.path().join(name);
    let (_watch, heard) = watch(vec![home.path().to_owned()]);
    fs::write(path("notes.txt"), "words").unwrap();
    fs::write(path("a.flac.part"), "half").unwrap();
    assert!(heard.recv_timeout(QUIET).is_err(), "that is no music");
    let begin = Instant::now();
    for number in 0..10 {
        fs::write(path(&format!("{number}.flac")), "music").unwrap();
        std::thread::sleep(Duration::from_millis(100));
    }
    heard.recv_timeout(SOON).unwrap();
    assert!(
        begin.elapsed() > Duration::from_millis(2_400),
        "while it was still going on"
    );
    assert!(heard.recv_timeout(QUIET).is_err(), "it was said twice");
    for change in [
        &mut || fs::rename(path("a.flac.part"), path("b.flac")) as std::io::Result<()>,
        &mut || fs::remove_file(path("b.flac")),
        &mut || fs::create_dir(path("folder")),
        &mut || fs::write(path("cover.jpg"), "picture"),
    ] as [&mut dyn FnMut() -> std::io::Result<()>; 4]
    {
        change().unwrap();
        heard.recv_timeout(SOON).unwrap();
    }
}

#[test]
fn what_happened_before_it_watched_counts() {
    let home = tempfile::tempdir().unwrap();
    let (say, heard) = channel();
    let quiet = Duration::from_millis(20);
    let watch = Watch::over(quiet, |_| true, move || say.send(()).unwrap()).unwrap();
    // Also if it was at the same moment, which the time of a file is not fine enough to tell.
    for number in 0..20 {
        let since = SystemTime::now();
        fs::write(home.path().join(format!("{number}.flac")), "music").unwrap();
        watch.set(vec![home.path().to_owned()], since);
        heard.recv_timeout(SOON).unwrap();
        watch.set(Vec::new(), SystemTime::now());
        std::thread::sleep(quiet);
    }
}

#[test]
fn it_goes_over_to_other_folders_and_ends_at_once() {
    let home = tempfile::tempdir().unwrap();
    let folder = |name: &str| home.path().join(name);
    fs::create_dir(folder("a")).unwrap();
    fs::create_dir(folder("b")).unwrap();
    let (watch, heard) = watch(vec![folder("a"), folder("not there")]);
    watch.set(
        vec![folder("b")],
        SystemTime::now() + Duration::from_secs(1),
    );
    std::thread::sleep(Duration::from_millis(100));
    fs::write(folder("a/x.flac"), "music").unwrap();
    assert!(heard.recv_timeout(QUIET).is_err());
    fs::write(folder("b/x.flac"), "music").unwrap();
    // In the middle of waiting for more.
    let begin = Instant::now();
    drop(watch);
    assert!(begin.elapsed() < Duration::from_millis(500));
    assert!(heard.try_recv().is_err());
}
