//! How long a large collection takes: `cargo test --release -p sung-files -- --ignored --nocapture`.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use sung_files::{Known, KnownFile, Step, look, read_all};
use sung_process::Stop;

use super::song;

#[test]
#[ignore = "a measurement"]
fn measure_a_large_collection() {
    let home = tempfile::tempdir().unwrap();
    let kinds = ["flac", "mp3", "opus", "ogg", "m4a"].map(|ending| {
        let path = home.path().join("one").with_extension(ending);
        song(
            &path,
            &["title=Song", "artist=Ann", "album=One", "track=3/12"],
        );
        (ending, fs::read(path).unwrap())
    });
    for (ending, bytes) in &kinds {
        let folder = home.path().join(ending);
        for album in 0..100 {
            let folder = folder
                .join(format!("Artist {}", album / 10))
                .join(format!("Album {album}"));
            fs::create_dir_all(&folder).unwrap();
            for n in 0..20 {
                fs::write(folder.join(format!("{n}.{ending}")), bytes).unwrap();
            }
        }
        let folders = [folder];
        let begin = Instant::now();
        let mut known = Known::default();
        let found = std::cell::RefCell::new(Vec::new());
        look(&folders, &known, &Stop::new(), &|step| {
            if let Step::Found(songs) = step {
                found.borrow_mut().extend(songs);
            }
        });
        let found = found.into_inner();
        println!(
            "{ending}: {} songs read in {:?}",
            found.len(),
            begin.elapsed()
        );
        known.files = found
            .into_iter()
            .map(|found| {
                let (id, stamp) = (found.track.id, found.stamp);
                (
                    found.path,
                    KnownFile {
                        id,
                        stamp,
                        gone: false,
                    },
                )
            })
            .collect();
        let begin = Instant::now();
        look(&folders, &known, &Stop::new(), &|_| {});
        println!("{ending}: looked at again in {:?}", begin.elapsed());
    }
    let folder = home.path().join("flat");
    fs::create_dir(&folder).unwrap();
    let paths: Vec<PathBuf> = (0..5_000)
        .map(|n| folder.join(format!("{n}.flac")))
        .collect();
    for path in &paths {
        fs::write(path, &kinds[0].1).unwrap();
    }
    let begin = Instant::now();
    let count = AtomicUsize::new(0);
    read_all(&paths, &Stop::new(), &|step| {
        if let Step::Found(songs) = step {
            count.fetch_add(songs.len(), Ordering::Relaxed);
        }
    });
    let count = count.into_inner();
    println!(
        "{count} single files of one folder in {:?}",
        begin.elapsed()
    );
}
