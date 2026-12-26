//! The program is ended in the middle of saving, as when the power goes, and starts again.

use std::fs;
use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use sung_model::{CollectionId, CollectionKind, Edit, Origin, Queue, QueueItem, Settings};
use sung_store::{Event, SavedPlayer, Secrets};

use crate::{open, song};

/// How often it is ended.
const TIMES: u32 = 40;
const PATIENCE: Duration = Duration::from_secs(60);

/// This test by itself in a process of its own, which writes until it is ended. Every line it
/// prints is the number of a round that was told to be on the disk.
fn begin(home: &Path) -> Child {
    Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "killed::what_was_told_to_be_saved_is_there_after_any_end",
            "--nocapture",
        ])
        // A filter that fits no test. The writer finds it among its words.
        .arg(home)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

/// The directory to write in, if this is the process that does.
fn is_writer() -> Option<PathBuf> {
    let words = std::env::args_os().map(PathBuf::from);
    words.skip(1).find(|word| word.is_absolute())
}

/// The number that "12 songs" begins with.
fn number_of(detail: &str) -> u64 {
    detail.split(' ').next().unwrap().parse().unwrap()
}

/// Saves everything there is, all of it in a form that tells the number of the round.
fn write_on(home: &Path) {
    let (store, saved, inbox) = open(home);
    let secrets = Secrets::under(&home.join("data"));
    let list = saved.library.playlists.first().map(|list| list.id.clone());
    let list = list.unwrap_or_else(|| {
        store.edit(Edit::CreatePlaylist {
            title: "0".into(),
            tracks: Vec::new(),
        });
        loop {
            if let Event::Playlist(list) = inbox.recv().unwrap() {
                break list.summary.id;
            }
        }
    });
    // The queue may be a round ahead of the playlist, which is written last.
    let known = saved
        .library
        .playlists
        .first()
        .map(|list| list.detail.clone());
    let mut round = known.map_or(0, |detail| number_of(&detail));
    let mut out = std::io::stdout();
    loop {
        round += 1;
        let number = usize::try_from(round).unwrap();
        // As many rows as the round has in its last digit, all with its number.
        let rows = (0..=number % 10).map(|row| QueueItem {
            key: round * 100 + row as u64,
            track: song(&format!("q{row}"), "Q", "A", None),
            origin: Origin::Manual,
        });
        let queue = Queue {
            items: rows.collect(),
            current: Some(number % 10),
        };
        let player = SavedPlayer {
            position: Duration::from_secs(round),
            ..SavedPlayer::default()
        };
        store.save_queue(queue, player);
        store.set(Settings {
            output: Some(round.to_string().into()),
            ..Settings::default()
        });
        secrets.write("a", &vec![round; 2000]).unwrap();
        // The last of the round, so it is told when all of it is there.
        store.edit(Edit::RenamePlaylist {
            id: list.clone(),
            title: format!("{round}").into(),
        });
        store.edit(Edit::AddAgain {
            id: list.clone(),
            tracks: vec![song("s", "S", "A", None)],
        });
        while !matches!(inbox.recv().unwrap(), Event::Playlist(list)
            if *list.summary.title == *format!("{round}") && list.tracks.len() == number)
        {}
        writeln!(out, "{round}").unwrap();
    }
}

#[test]
fn what_was_told_to_be_saved_is_there_after_any_end() {
    if let Some(home) = is_writer() {
        return write_on(&home);
    }
    let home = tempfile::tempdir().unwrap();
    let list = CollectionKind::Playlist;
    let mut before = 0;
    for time in 0..TIMES {
        let mut writer = begin(home.path());
        let (lines, told) = channel();
        let output = BufReader::new(writer.stdout.take().unwrap());
        let reader = std::thread::spawn(move || {
            for line in output.lines().map_while(Result::ok) {
                if let Ok(round) = line.parse::<u64>() {
                    lines.send(round).unwrap();
                }
            }
        });
        // It has begun. Then it goes on for a while that is another one each time.
        let mut last = told.recv_timeout(PATIENCE).unwrap();
        let end = Instant::now() + Duration::from_micros(u64::from(time) * 733 % 20_000);
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            match told.recv_timeout(left) {
                Ok(round) => last = round,
                Err(RecvTimeoutError::Timeout) => break,
                Err(error) => panic!("{error}"),
            }
        }
        writer.kill().unwrap();
        writer.wait().unwrap();
        reader.join().unwrap();
        last = told.try_iter().last().unwrap_or(last);
        assert!(last > before, "it does not go on from where it was");

        let (store, saved, _inbox) = open(home.path());
        assert_eq!(saved.trouble, Vec::<String>::new());
        // The round that was under way is there in part, but each part of it as a whole.
        let is_near = |round: u64| round == last || round == last + 1;
        let round = saved.player.position.as_secs();
        assert!(is_near(round), "{round} after {last}");
        let place = round % 10;
        assert_eq!(saved.queue.items.len() as u64, place + 1);
        assert_eq!(saved.queue.current.unwrap() as u64, place);
        let keys: Vec<u64> = saved
            .queue
            .items
            .iter()
            .map(|item| item.key / 100)
            .collect();
        assert_eq!(keys, vec![round; keys.len()]);
        assert!(is_near(saved.settings.output.unwrap().parse().unwrap()));
        let secret: Vec<u64> = Secrets::under(&home.path().join("data")).read("a").unwrap();
        assert!(is_near(secret[0]));
        assert_eq!(secret, vec![secret[0]; 2000]);
        let id = CollectionId {
            kind: list,
            id: Arc::clone(&saved.library.playlists[0].id.id),
        };
        let versions = store.versions(&id).unwrap();
        let songs = number_of(&saved.library.playlists[0].detail);
        let title: u64 = saved.library.playlists[0].title.parse().unwrap();
        assert!(is_near(songs) && is_near(title) && songs <= title);
        assert!(!versions.is_empty() && versions.len() <= 20);
        // What was half written is gone, or is replaced by the next one.
        for folder in ["config", "data", "data/secrets"] {
            for file in fs::read_dir(home.path().join(folder)).unwrap() {
                let name = file.unwrap().file_name().into_string().unwrap();
                assert!(!name.contains("broken"), "{name}");
            }
        }
        drop(store);
        before = last;
    }
}
