//! A disk that is full. A shell of Unix can make one of any size, for one program.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use rusqlite::Connection;
use sung_store::StoreError;

use crate::damage::full;
use crate::{open, try_open};

/// Has a shell run a program that cannot make a file larger than this many bytes. A write beyond
/// fails like one to a full disk. POSIX counts in 512 bytes, the shell of a Mac in 1024.
fn limit(bytes: usize) -> String {
    let blocks = bytes / if cfg!(target_os = "macos") { 1024 } else { 512 };
    format!("trap '' XFSZ; ulimit -f {blocks}; exec \"$0\" \"$@\"")
}

/// A value has to be taken out, and there is no room for the copy that is made before. What cannot
/// be written now can be another time, and until then nothing is lost.
#[test]
fn a_full_disk_costs_nothing() {
    const NAME: &str = "disk::a_full_disk_costs_nothing";
    let given = std::env::args_os().map(PathBuf::from);
    // By itself in a program that may not write any more into a file than this.
    if let Some(home) = given.skip(1).find(|word| word.is_absolute()) {
        let error = try_open(&home).map(drop).unwrap_err();
        assert!(matches!(error, StoreError::Database(_)), "{error:?}");
        return;
    }
    let home = tempfile::tempdir().unwrap();
    assert!(full(home.path()).len() > 80 * 1024);
    let path = home.path().join("data/library.db");
    Connection::open(&path)
        .unwrap()
        .execute("UPDATE track SET body = '{' WHERE id = 'liked7'", [])
        .unwrap();
    let before = fs::read(&path).unwrap();
    let ended = Command::new("sh")
        .args(["-c", &limit(64 << 10)])
        .arg(std::env::current_exe().unwrap())
        .args(["--exact", NAME])
        .arg(home.path())
        .output()
        .unwrap();
    assert!(ended.status.success(), "{ended:?}");
    assert_eq!(fs::read(&path).unwrap(), before);
    // Not even half a copy.
    assert!(!home.path().join("data/library.db.broken").exists());
    let (_store, saved, _inbox) = open(home.path());
    assert_eq!(saved.trouble.len(), 1);
    assert_eq!(saved.library.liked.len(), 39);
    assert_eq!(saved.library.playlists.len(), 1);
}

/// The library is damaged and there is no room for another one, or not for all that is in it. It is
/// left where it is, so the next start finds it and not an empty one.
#[test]
fn a_damaged_library_stays_where_it_is_while_the_disk_is_full() {
    const NAME: &str = "disk::a_damaged_library_stays_where_it_is_while_the_disk_is_full";
    let given = std::env::args_os().map(PathBuf::from);
    if let Some(home) = given.skip(1).find(|word| word.is_absolute()) {
        let error = try_open(&home).map(drop).unwrap_err();
        assert!(matches!(error, StoreError::Database(_)), "{error:?}");
        return;
    }
    let home = tempfile::tempdir().unwrap();
    full(home.path());
    let path = home.path().join("data/library.db");
    let page: i64 = Connection::open(&path)
        .unwrap()
        .query_row(
            "SELECT rootpage FROM sqlite_master WHERE name = 'liked'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let mut bytes = fs::read(&path).unwrap();
    let begin = usize::try_from(page - 1).unwrap() * 4096;
    bytes[begin..][..4096].fill(0xa5);
    fs::write(&path, &bytes).unwrap();
    // Too little for any library, and nearly enough for this one.
    for most in [64 << 10, bytes.len() - (20 << 10)] {
        let ended = Command::new("sh")
            .args(["-c", &limit(most)])
            .arg(std::env::current_exe().unwrap())
            .args(["--exact", NAME])
            .arg(home.path())
            .output()
            .unwrap();
        assert!(ended.status.success(), "{most}: {ended:?}");
        assert!(fs::read(&path).unwrap() == bytes, "{most}");
        for other in ["library.db.broken", "library.db.new"] {
            assert!(!home.path().join("data").join(other).exists(), "{other}");
        }
    }
    let (_store, saved, _inbox) = open(home.path());
    assert_eq!(saved.trouble.len(), 1);
    assert_eq!(saved.library.playlists.len(), 1);
    let aside = home.path().join("data/library.db.broken");
    assert!(fs::read(aside).unwrap() == bytes);
}
