//! Folders with real music files, made here.

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::disallowed_methods,
    reason = "helpers here are only called by tests, which wait for the file system"
)]

mod large;
mod looking;
#[cfg(any(windows, target_os = "macos"))]
mod native;
mod watching;

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use sung_files::{Found, Known, KnownFile, Looked, Step, look};
use sung_process::Stop;

/// Writes a tenth of a second of sound with these tags.
fn song(path: &Path, tags: &[&str]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut program = Command::new("ffmpeg");
    program.args(["-nostdin", "-v", "error", "-y", "-f", "lavfi", "-i"]);
    program.arg("sine=440:r=44100:d=0.1");
    for tag in tags {
        program.args(["-metadata", tag]);
    }
    assert!(program.arg(path).status().unwrap().success());
}

/// The same with a red picture inside.
fn song_with_picture(path: &Path, tags: &[&str]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut program = Command::new("ffmpeg");
    program.args(["-nostdin", "-v", "error", "-y"]);
    program.args(["-f", "lavfi", "-i", "sine=440:r=44100:d=0.1"]);
    program.args(["-f", "lavfi", "-i", "color=red:s=64x64:d=0.1"]);
    program.args(["-map", "0", "-map", "1", "-frames:v", "1"]);
    program.args(["-c:v", "png", "-disposition:v", "attached_pic"]);
    for tag in tags {
        program.args(["-metadata", tag]);
    }
    assert!(program.arg(path).status().unwrap().success());
}

/// A link to a file or a folder, whether that is there or not.
fn link(to: &Path, name: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(to, name).unwrap();
    // Whoever makes one needs a right, which a developer has.
    #[cfg(windows)]
    if to.is_dir() {
        std::os::windows::fs::symlink_dir(to, name).unwrap();
    } else {
        std::os::windows::fs::symlink_file(to, name).unwrap();
    }
}

/// A library in memory that follows what [`look`] says, as the real one does on disk.
#[derive(Default)]
struct Shelf {
    known: Known,
    songs: HashMap<String, Found>,
    steps: Vec<Step>,
}

impl Shelf {
    fn look(&mut self, folders: &[&Path]) -> Looked {
        let folders: Vec<PathBuf> = folders.iter().map(|folder| (*folder).to_owned()).collect();
        let steps = RefCell::new(Vec::new());
        let looked = look(&folders, &self.known, &Stop::new(), &|step| {
            steps.borrow_mut().push(step);
        });
        self.steps = steps.into_inner();
        for step in &self.steps {
            let Step::Found(found) = step else { continue };
            for found in found {
                let file = KnownFile {
                    id: found.track.id.clone(),
                    stamp: found.stamp.clone(),
                    gone: false,
                };
                self.known.files.insert(found.path.clone(), file);
                self.songs
                    .insert(found.track.id.0.to_string(), found.clone());
            }
        }
        for file in self.known.files.values_mut() {
            file.gone |= looked.gone.contains(&file.id);
            file.gone &= !looked.back.contains(&file.id);
        }
        self.known.bad.clone_from(&looked.bad);
        looked
    }

    /// How many songs were read by the last look.
    fn read(&self) -> usize {
        let counts = self.steps.iter().map(|step| match step {
            Step::Found(found) => found.len(),
            _ => 0,
        });
        counts.sum()
    }

    /// The titles, in order, of those that are there.
    fn titles(&self) -> Vec<&str> {
        let there = self.known.files.values().filter(|file| !file.gone);
        let mut titles: Vec<_> = there
            .map(|file| &*self.songs[&*file.id.0].track.title)
            .collect();
        titles.sort_unstable();
        titles
    }

    fn named(&self, title: &str) -> &Found {
        let mut songs = self.songs.values();
        songs.find(|song| *song.track.title == *title).unwrap()
    }
}
