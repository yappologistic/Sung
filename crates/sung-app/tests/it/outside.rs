//! The program itself on the screen of Windows and macOS, steered as a script does it.

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// A machine that is busy with other tests takes a while to open a window.
const PATIENCE: Duration = Duration::from_secs(60);

/// The program with an empty library in `home`, unless one is there.
fn sung(home: &Path, words: &[&str]) -> Command {
    let mut program = Command::new(env!("CARGO_BIN_EXE_sung-rs"));
    program.env("SUNG_NEXT_HOME", home).args(words);
    program
}

/// Whether it did what was asked, what it said, and why not.
fn ask(home: &Path, words: &[&str]) -> (bool, String, String) {
    let ended = sung(home, words).output().unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (
        ended.status.success(),
        text(ended.stdout),
        text(ended.stderr),
    )
}

/// Ends with the test, however that goes.
struct Player(Child);

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(home: &Path, words: &[&str]) -> Player {
    let mut player = sung(home, words);
    let mut player = Player(player.stderr(Stdio::inherit()).spawn().unwrap());
    let begin = Instant::now();
    while ask(home, &["--status"]).1.contains("\"closed\"") {
        assert_eq!(player.0.try_wait().unwrap(), None, "it has ended");
        assert!(begin.elapsed() < PATIENCE, "it does not answer");
        std::thread::park_timeout(Duration::from_millis(100));
    }
    player
}

/// It does that and ends soon, because another one is there.
fn goes(home: &Path, words: &[&str]) {
    let begin = Instant::now();
    let (done, _, why) = ask(home, words);
    assert!(done, "{words:?}: {why}");
    assert!(begin.elapsed() < PATIENCE / 6, "{words:?}: it stays");
}

#[test]
fn what_needs_no_player_begins_none() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let (done, said, _) = ask(home, &["--version"]);
    assert!(done && said == format!("Sung {}\n", env!("CARGO_PKG_VERSION")));
    let (done, said, _) = ask(home, &["--help"]);
    assert!(done && said.contains("--play-pause"), "{said}");
    let (done, _, why) = ask(home, &["--nxet"]);
    assert!(!done && why.contains("--help"), "{why}");
    let (done, said, _) = ask(home, &["--status"]);
    assert!(done && said.contains("\"closed\""), "{said}");
    // There is no song to go to a place in. Another word would have one begin.
    let (done, _, why) = ask(home, &["--seek", "10"]);
    assert!(!done && why.contains("not running"), "{why}");
    assert!(ask(home, &["--quit"]).0);
    assert_eq!(home.read_dir().unwrap().count(), 0, "it has left something");
}

#[test]
fn words_go_to_the_player_that_runs_and_no_second_one_begins() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    // With none there it is this one that is to play.
    let mut player = start(home, &["--play-pause"]);
    for words in [&["--play-pause"][..], &["--next"], &["--volume", "40"]] {
        goes(home, words);
    }
    assert_eq!(player.0.try_wait().unwrap(), None);
    let (done, _, why) = ask(home, &["--quit"]);
    assert!(done, "{why}");
    // It is gone when that returns, but for being counted.
    let ended = player.0.wait().unwrap();
    assert!(ended.success(), "{ended}");
    assert!(ask(home, &["--status"]).1.contains("\"closed\""));
}

/// Not together with the end of the first: Rune hands a start that it has not come to yet to a new
/// process when it quits, so that nobody has started it for nothing.
#[test]
fn a_second_start_leaves_it_to_the_first() {
    let home = tempfile::tempdir().unwrap();
    let mut player = start(home.path(), &[]);
    goes(home.path(), &["--show"]);
    goes(home.path(), &[]);
    assert_eq!(player.0.try_wait().unwrap(), None);
}

/// It answers before it has a window.
#[test]
fn a_player_that_has_only_just_begun_ends_when_told_to() {
    let home = tempfile::tempdir().unwrap();
    let mut player = start(home.path(), &[]);
    let (done, _, why) = ask(home.path(), &["--quit"]);
    assert!(done, "{why}");
    assert!(player.0.wait().unwrap().success());
}
