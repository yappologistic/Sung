//! Nothing is left behind, however long it runs. Each test here runs in a process of its own,
//! because it counts what the whole process holds.

use std::fs;
use std::time::{Duration, Instant};

use sung_model::{
    Command, Edit, Link, Loadable, NoticeKind, PageBody, PageRequest, Question, Repeat,
    SearchFilter, Snapshot, Source, Span, Status, View,
};

use crate::music::{PASSWORD, Server, found};
use crate::rig::{Rig, current, track};

/// What the process holds.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Held {
    threads: usize,
    files: usize,
    children: usize,
}

fn held() -> Held {
    let count = |path: &str| fs::read_dir(path).unwrap().count();
    let children = fs::read_dir("/proc/self/task").unwrap().map(|task| {
        let path = task.unwrap().path().join("children");
        fs::read_to_string(path).map_or(0, |pids| pids.split_whitespace().count())
    });
    Held {
        threads: count("/proc/self/task"),
        files: count("/proc/self/fd"),
        children: children.sum(),
    }
}

/// What it holds once everything that was ending has ended: nothing changed for a second, which is
/// longer than the engine waits before it has the decoder read into memory.
pub(crate) fn settled() -> Held {
    let begin = Instant::now();
    let (mut last, mut since) = (held(), Instant::now());
    while since.elapsed() < Duration::from_secs(1) {
        assert!(begin.elapsed() < Duration::from_secs(20), "it never rests");
        std::thread::sleep(Duration::from_millis(20));
        let now = held();
        if now != last {
            (last, since) = (now, Instant::now());
        }
    }
    last
}

/// The memory this process holds for itself, in KiB, with what was swapped out of it. Not the pages
/// of the program's file: the system drops and reads those again as others need room.
pub(crate) fn resident() -> usize {
    let status = fs::read_to_string("/proc/self/status").unwrap();
    let own = status.lines().filter_map(|line| {
        let number = line
            .strip_prefix("RssAnon:")
            .or_else(|| line.strip_prefix("VmSwap:"))?;
        number.split_whitespace().next()
    });
    let own: Vec<usize> = own.map(|number| number.parse().unwrap()).collect();
    assert_eq!(own.len(), 2);
    own.iter().sum()
}

/// Runs the test in a process of its own. Returns whether this is that process.
pub(crate) fn alone(name: &str) -> bool {
    if std::env::var_os("MALLOC_ARENA_MAX").is_some_and(|most| most == "1") {
        return true;
    }
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture", "--include-ignored"])
        // glibc gives new threads memory pools of their own, up to eight for each processor, and
        // keeps them. That would hide a leak of the same size, so here there is one.
        .env("MALLOC_ARENA_MAX", "1")
        // Large blocks, as the 3 MB of a decoder, go back to the system when they are freed. Else
        // glibc begins to keep them after the first, or not, by what happens to lie behind them.
        .env("MALLOC_MMAP_THRESHOLD_", "131072")
        .status()
        .unwrap();
    assert!(status.success());
    false
}

/// Does `round` until it is warm, then many times more, and compares.
fn compare(rounds: usize, allowed: usize, mut round: impl FnMut()) {
    round();
    round();
    let (before, memory) = (settled(), resident());
    for _ in 0..rounds / 2 {
        round();
    }
    let half = resident();
    for _ in 0..rounds / 2 {
        round();
    }
    // What only runs once at the start may have ended since.
    let now = settled();
    let more =
        now.threads > before.threads || now.files > before.files || now.children > before.children;
    assert!(!more, "{before:?}, then {now:?}");
    let after = resident();
    // A stated amount that does not depend on how many rounds there were.
    assert!(
        after <= memory + allowed,
        "{memory} KiB, then {half}, then {after}"
    );
}

#[test]
fn soak_songs_played_and_skipped() {
    if !alone("soak::soak_songs_played_and_skipped") {
        return;
    }
    let mut rig = Rig::new();
    rig.listener.forget_everything();
    rig.listener.let_run();
    rig.listener.set_speed(30);
    let names: Vec<String> = (0..5).map(|number| format!("tone-{number}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    // 25 songs a round, 500 in all: each heard to its end, or skipped as soon as it sounds.
    let mut round = || {
        rig.play(&names);
        // Each lasts a tenth of a second here, so one may be over before anybody looks.
        for at in 0..names.len() {
            rig.until(|now| now.queue.current >= Some(at));
        }
        rig.until(|now| now.player.status == Status::Paused);
        rig.send(Command::Repeat(Repeat::All));
        for turn in 0..20 {
            rig.send(Command::Next);
            let next = names[turn % names.len()];
            rig.until(|now| current(now) == next);
        }
        rig.send(Command::Repeat(Repeat::Off));
        rig.send(Command::Pause);
        rig.until(|now| now.player.status == Status::Paused);
        // So that the same threads and decoders are there at each count.
        rig.send(Command::RemoveItem(rig.now().queue.items[0].key));
        while !rig.now().queue.items.is_empty() {
            let key = rig.now().queue.items[0].key;
            rig.send(Command::RemoveItem(key));
            rig.until(|now| now.queue.items.iter().all(|item| item.key != key));
        }
    };
    compare(18, 4 * 1024, &mut round);
}

#[test]
fn soak_searches_withdrawn() {
    if !alone("soak::soak_searches_withdrawn") {
        return;
    }
    let mut rig = Rig::new();
    rig.listener.forget_everything();
    rig.listener.let_run();
    let mut last = 0;
    let round = || {
        for _ in 0..50 {
            last += 1;
            rig.send(Command::Open(search(last)));
        }
        rig.until(|now| {
            let page = now.page(&search(last));
            matches!(page, Some(Loadable::Ready(_)))
        });
        rig.send(Command::Close(search(last)));
    };
    compare(10, 3 * 1024, round);
}

fn search(number: usize) -> PageRequest {
    PageRequest::Search {
        query: format!("tone-{number}").into(),
        filter: SearchFilter::Songs,
    }
}

#[test]
fn soak_edits_questions_and_files() {
    if !alone("soak::soak_edits_questions_and_files") {
        return;
    }
    let mut rig = Rig::new();
    rig.listener.forget_everything();
    rig.listener.let_run();
    rig.send(Command::Edit(Edit::CreatePlaylist {
        title: "Mine".into(),
        tracks: vec![track("tone-0")],
    }));
    let now = rig.until(|now| now.library.playlists.len() == 1);
    let id = now.library.playlists[0].id.clone();
    let request = PageRequest::Collection(id.clone());
    rig.send(Command::Open(request));
    let songs = |now: &Snapshot| match now.collection(&id) {
        Some(Loadable::Ready(PageBody::Playlist(list))) => list.tracks.len(),
        _ => 0,
    };
    let out = rig.home.join("out.m3u8");
    // Ten changes, each taken back, while five answers are kept right and a file is written.
    let round = || {
        let questions = [
            Question::Statistics(Span::Year),
            Question::Calendar,
            Question::Versions(id.clone()),
            Question::Untidy(id.clone()),
            Question::Details(track("tone-0").id.clone()),
        ];
        for question in questions.clone() {
            rig.send(Command::Ask(question));
        }
        for number in 1..=10 {
            rig.send(Command::Edit(Edit::AddToPlaylist {
                id: id.clone(),
                tracks: vec![track(&format!("tone-{number}"))],
            }));
            // A page may read the change from the disk before the engine hears of it, and there is
            // nothing to take back until it does.
            let is_offered = |now: &Snapshot| {
                let mut notices = now.notices.iter();
                notices.any(|notice| notice.kind == NoticeKind::Undoable)
            };
            rig.until(|now| songs(now) == 2 && is_offered(now));
            rig.send(Command::Undo);
            rig.until(|now| songs(now) == 1);
            let own = PageRequest::Own {
                query: "tone".into(),
            };
            rig.send(Command::Open(own.clone()));
            rig.send(Command::Close(own));
        }
        rig.send(Command::ExportPlaylist {
            id: id.clone(),
            file: out.clone(),
        });
        rig.until(|_| out.exists());
        fs::remove_file(&out).unwrap();
        for question in questions {
            rig.send(Command::Unask(question));
        }
        rig.until(|now| now.facts.is_empty());
    };
    compare(40, 3 * 1024, round);
}

#[test]
fn soak_opened_and_dropped() {
    if !alone("soak::soak_opened_and_dropped") {
        return;
    }
    let mut rig = Rig::new();
    rig.listener.forget_everything();
    rig.listener.let_run();
    rig.close();
    let round = || {
        rig.open();
        rig.play(&["tone-1", "tone-2"]);
        rig.until_playing("tone-1");
        rig.close();
    };
    compare(50, 3 * 1024, round);
}

#[test]
fn soak_a_server_connected_and_let_go() {
    if !alone("soak::soak_a_server_connected_and_let_go") {
        return;
    }
    let server = Server::start(Source::Jellyfin);
    let mut rig = Rig::new();
    rig.listener.forget_everything();
    rig.listener.let_run();
    rig.listener.set_speed(30);
    let round = || {
        server.sign_in(&rig, Some(PASSWORD));
        rig.until(|now| !now.sources.server.folders.is_empty());
        let song = found(&server, &mut rig, &["Song 0-0"]).remove(0);
        for on in [true, false] {
            rig.send(Command::Edit(Edit::Like(song.clone(), on)));
        }
        for view in [View::Albums, View::Artists, View::Liked, View::Discover] {
            // The last answers are withdrawn, whatever has become of them.
            rig.send(Command::Open(server.browse(view)));
            rig.send(Command::Close(server.browse(view)));
        }
        rig.play_tracks(vec![song.clone()]);
        rig.until_playing(&song.id.0);
        rig.until(|now| now.player.status == Status::Paused);
        rig.send(Command::DisconnectServer);
        rig.until(|now| now.sources.server.link == Link::Off);
    };
    compare(40, 3 * 1024, round);
}
