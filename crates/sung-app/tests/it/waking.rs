//! Reading the program ahead.

use std::fs::File;
use std::io::{IoSliceMut, Write as _};
use std::path::Path;
use std::time::Duration;

use rustix::fs::{Advice, fadvise};
use rustix::io::{ReadWriteFlags, preadv2};
use sung_app::read_ahead;

const PAGE: usize = 4096;
const PLACES: usize = 200;
/// Looking at a place has the system read it, and with [`Advice::Random`] nothing else. So each
/// look is at places of its own: there are as many looks as there are pages from one to the next.
const LOOKS: usize = 16;
const SIZE: usize = PLACES * LOOKS * PAGE;

/// Bytes that cannot be packed: a file system that packs reads all that lies in one pack.
fn noise() -> Vec<u8> {
    let mut last = 1_u64;
    let mut next = || {
        last ^= last << 13;
        last ^= last >> 7;
        last ^= last << 17;
        last.to_le_bytes()
    };
    (0..SIZE / 8).flat_map(|_| next()).collect()
}

/// In how many places a file can be read without waiting for the disk.
fn here(file: &File, look: usize) -> usize {
    assert!(look < LOOKS);
    let there = |place: &usize| {
        let at = (place * LOOKS + look) * PAGE;
        let mut bytes = [0; PAGE];
        let mut into = [IoSliceMut::new(&mut bytes)];
        preadv2(file, &mut into, at as u64, ReadWriteFlags::NOWAIT).is_ok()
    };
    (0..PLACES).filter(there).count()
}

#[test]
fn a_file_is_asked_for_as_a_whole() {
    // Beside what is built, because a folder for passing things is often in memory altogether.
    let folder = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = folder.path().join("program");
    let mut file = File::create_new(&path).unwrap();
    file.write_all(&noise()).unwrap();
    file.sync_all().unwrap();
    let file = File::open(&path).unwrap();
    fadvise(&file, 0, None, Advice::Random).unwrap();
    fadvise(&file, 0, None, Advice::DontNeed).unwrap();
    let before = here(&file, 0);
    assert!(before < PLACES / 10, "{before} places are in memory still");

    read_ahead(&path);
    let mut after = 0;
    for look in 1..LOOKS {
        after = here(&file, look);
        if after == PLACES {
            return;
        }
        std::thread::park_timeout(Duration::from_millis(5 << look.min(8)));
    }
    panic!("{after} of {PLACES} places were read");
}

#[test]
fn what_is_not_there_is_no_trouble() {
    read_ahead(Path::new("/nowhere/at/all"));
}
