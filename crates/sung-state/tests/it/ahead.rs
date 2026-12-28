//! Songs that are fetched before anybody asked for them, so that nobody has to wait.

use std::fs;
use std::sync::Arc;
use std::time::Duration;

use sung_model::{Command, PageRequest, Quality, Setting, Snapshot, Status};

use crate::rig::{Rig, current, once_let_go, position, texts};

const SECOND: Duration = Duration::from_secs(1);

fn is_paused_on(id: &'static str) -> impl Fn(&Snapshot) -> bool {
    move |now| now.player.status == Status::Paused && current(now) == id
}

/// Closed while `id` was the current song, and opened again without its file.
fn from_last_time(rig: &mut Rig, id: &'static str) {
    rig.send(Command::Pause);
    rig.until(is_paused_on(id));
    rig.close();
    once_let_go(|| fs::remove_dir_all(rig.paths().cache.join("songs")));
    rig.listener.clear();
    rig.open();
    rig.until(is_paused_on(id));
}

/// Waits until this many songs were asked for.
#[track_caller]
fn until_downloads(rig: &mut Rig, count: usize) {
    let requests = rig.requests.clone();
    rig.until(|_| {
        let requests = requests.lock();
        requests.iter().filter(|it| !it.starts_with("/api")).count() >= count
    });
}

const MANY: [&str; 16] = [
    "long-1", "long-2", "long-3", "long-4", "long-5", "long-6", "long-7", "long-8", "long-9",
    "long-10", "long-11", "long-12", "long-13", "long-14", "long-15", "long-16",
];

/// The downloads of these songs of [`MANY`].
fn files(numbers: impl IntoIterator<Item = usize>) -> Vec<String> {
    let numbers = numbers.into_iter();
    numbers.map(|it| format!("/good/long-{it}.webm")).collect()
}

#[test]
fn the_next_songs_are_fetched_as_soon_as_this_one_is_here() {
    let mut rig = Rig::new();
    rig.listener.set_speed(1);
    rig.play(&MANY);
    rig.until_playing("long-1");
    until_downloads(&mut rig, 4);
    assert!(position(&rig.now()) < 10 * SECOND, "not only at the end");
    // Three and no more: nobody knows whether those after them will be heard.
    rig.pass(SECOND / 2);
    assert_eq!(
        rig.downloads(),
        files(1..=4),
        "in the order they are likely"
    );
    rig.send(Command::Next);
    rig.until_playing("long-2");
    until_downloads(&mut rig, 5);
    rig.pass(SECOND / 2);
    assert_eq!(rig.downloads(), files(1..=5));
}

/// The first moments of the songs around the current one are in memory. Without its file nothing
/// else could make one sound.
#[test]
fn whoever_skips_hears_the_song_at_once() {
    for (command, songs) in [
        (Command::Previous, &["long-1"][..]),
        (Command::Next, &["long-3", "long-4", "long-5"]),
    ] {
        let mut rig = Rig::new();
        rig.listener.set_speed(1);
        rig.play(&MANY);
        rig.until_playing("long-1");
        until_downloads(&mut rig, 4);
        // Nobody sees when they are in memory, and a busy machine takes its time.
        rig.pass(3 * SECOND);
        rig.send(Command::Next);
        rig.until_playing("long-2");
        rig.pass(SECOND);
        for file in fs::read_dir(rig.paths().cache.join("songs")).unwrap() {
            let gone = fs::remove_file(file.unwrap().path());
            // Windows keeps those that are being decoded. Elsewhere too their decoders read on.
            let is_read =
                |error: &std::io::Error| cfg!(windows) && error.raw_os_error() == Some(32);
            assert!(gone.as_ref().err().is_none_or(is_read), "{gone:?}");
        }
        for id in songs {
            rig.send(command.clone());
            rig.until_playing(id);
        }
    }
}

/// Somebody who looks for a song by its beginning, or presses ten times.
#[test]
fn songs_that_are_skipped_over_are_not_fetched() {
    let mut rig = Rig::new();
    rig.listener.set_speed(1);
    rig.play(&MANY);
    rig.until_playing("long-1");
    until_downloads(&mut rig, 4);
    rig.pass(SECOND / 2);
    let hold = Arc::clone(&rig.hold);
    let hold = hold.lock();
    for _ in 0..10 {
        rig.send(Command::Next);
    }
    drop(hold);
    rig.until_playing("long-11");
    until_downloads(&mut rig, 8);
    rig.pass(SECOND / 2);
    assert_eq!(rig.downloads(), files((1..=4).chain(11..=14)));
}

#[test]
fn whoever_saves_data_has_one_song_fetched_ahead() {
    let mut rig = Rig::new();
    rig.send(Command::Set(Setting::Quality(Quality::Saver)));
    rig.listener.set_speed(1);
    rig.play(&MANY);
    rig.until_playing("long-1");
    until_downloads(&mut rig, 2);
    rig.pass(SECOND);
    assert_eq!(rig.downloads().len(), 2, "{:?}", rig.downloads());
}

/// The site is asked for the address itself, and nobody needs Python for that.
#[test]
fn a_song_from_the_site_itself() {
    let mut rig = Rig::new();
    let site = rig.server.clone();
    rig.open_with(|parts| {
        parts.sound_site = Some(site);
        parts.python = "/no/such/python3".into();
    });
    rig.play(&["tone-1", "tone-2"]);
    rig.until_playing("tone-1");
    rig.until_playing("tone-2");
    assert_eq!(rig.downloads(), ["/site/tone-1.webm", "/site/tone-2.webm"]);
}

#[test]
fn the_song_from_last_time_is_here_before_it_is_wanted() {
    let mut rig = Rig::new();
    rig.play(&["long-1"]);
    rig.until_playing("long-1");
    from_last_time(&mut rig, "long-1");
    assert_eq!(rig.downloads().len(), 1);
    // A window that shows a page. Without one nobody may be about to press play.
    rig.send(Command::Open(PageRequest::Home));
    until_downloads(&mut rig, 2);
    rig.pass(SECOND / 2);
    let now = rig.now();
    assert_eq!(now.player.status, Status::Paused);
    assert_eq!(rig.listener.sound(), Vec::<f32>::new());
    rig.send(Command::Toggle);
    rig.until_playing("long-1");
    assert_eq!(rig.downloads().len(), 2, "it was not fetched twice");
}

#[test]
fn whoever_saves_data_fetches_only_what_is_played() {
    let mut rig = Rig::new();
    rig.send(Command::Set(Setting::Quality(Quality::Saver)));
    rig.play(&["long-1"]);
    rig.until_playing("long-1");
    from_last_time(&mut rig, "long-1");
    rig.send(Command::Open(PageRequest::Home));
    rig.pass(2 * SECOND);
    assert_eq!(rig.downloads().len(), 1);
    rig.send(Command::Toggle);
    rig.until_playing("long-1");
}

#[test]
fn a_song_that_cannot_be_fetched_ahead_says_so_only_when_it_is_wanted() {
    let mut rig = Rig::new();
    rig.play(&["never-1"]);
    rig.until(|now| matches!(now.player.status, Status::Failed(_)));
    let before = rig.downloads().len();
    rig.close();
    rig.open();
    rig.until(is_paused_on("never-1"));
    rig.send(Command::Open(PageRequest::Home));
    // Twice, the second time with another address, and then no more.
    until_downloads(&mut rig, before + 2);
    rig.pass(SECOND);
    let now = rig.now();
    assert_eq!(rig.downloads().len(), before + 2);
    assert_eq!(now.player.status, Status::Paused);
    assert_eq!(texts(&now), Vec::<&str>::new());
    rig.send(Command::Toggle);
    rig.until(|now| matches!(now.player.status, Status::Failed(_)));
    let after = rig.downloads().len();
    assert!(after > before + 2, "it may work by now, so it is tried");
}

#[test]
fn a_song_that_is_gone_says_so_only_when_it_is_wanted() {
    let mut rig = Rig::new();
    rig.play(&["gone-1"]);
    rig.until(|now| matches!(now.player.status, Status::Failed(_)));
    rig.close();
    rig.open();
    rig.until(is_paused_on("gone-1"));
    rig.send(Command::Open(PageRequest::Home));
    rig.pass(2 * SECOND);
    let now = rig.now();
    assert_eq!(now.player.status, Status::Paused);
    assert_eq!(texts(&now), Vec::<&str>::new());
    rig.send(Command::Toggle);
    rig.until(|now| matches!(now.player.status, Status::Failed(_)));
}

/// A session the site has stopped trusting is refused every song. A new one is not.
#[test]
fn a_refused_song_is_asked_for_in_a_new_session() {
    let mut rig = Rig::new();
    rig.listener.set_speed(1);
    rig.play(&["long-1", "fickle-1"]);
    rig.until_playing("long-1");
    until_downloads(&mut rig, 3);
    let wanted = [
        "/good/long-1.webm",
        "/old/fickle-1.webm",
        "/good/fickle-1.webm",
    ];
    assert_eq!(rig.downloads(), wanted);
    rig.send(Command::Next);
    rig.until_playing("fickle-1");
    assert_eq!(rig.downloads(), wanted, "it was ready");
}

/// Neither a song that is refused nor one that is gone is in the way of those after it, and nobody
/// hears of them.
#[test]
fn what_cannot_be_made_ready_is_left_until_it_is_wanted() {
    let mut rig = Rig::new();
    rig.listener.set_speed(1);
    rig.play(&["long-1", "gone-1", "expires-1", "long-2"]);
    rig.until_playing("long-1");
    until_downloads(&mut rig, 4);
    rig.pass(SECOND / 2);
    let wanted = [
        "/good/long-1.webm",
        "/old/expires-1.webm",
        "/good/expires-1.webm",
        "/good/long-2.webm",
    ];
    assert_eq!(rig.downloads(), wanted);
    assert_eq!(texts(&rig.now()), Vec::<&str>::new());
}

#[test]
fn a_refused_song_somebody_waits_for_is_asked_for_in_a_new_session_too() {
    let mut rig = Rig::new();
    rig.play(&["fickle-1"]);
    rig.until_playing("fickle-1");
    let wanted = ["/old/fickle-1.webm", "/good/fickle-1.webm"];
    assert_eq!(rig.downloads(), wanted);
}
