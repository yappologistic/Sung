//! What macOS itself says about the player. All of that goes over the main thread of a program in a
//! bundle, so the test starts itself once more as one.

use std::process::{Command as Program, Stdio};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
use objc2_foundation::{NSDate, NSRunLoop};
use sung_desktop::{Board, Presence};
use sung_model::{Command, DeskChoice};

use crate::others::{at, nobody};
use crate::player::{WAIT, WHO, inbox, with_choice};

/// Says that this is the program in the bundle.
const INSIDE: &str = "SUNG_TEST_INSIDE";
const TITLE: &str = "Sung test";
/// A cover that every Mac has.
const PICTURE: &str = "/System/Library/CoreServices/DefaultDesktop.heic";

const INFO: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>io.github.yappologistic.sung-test</string>
<key>CFBundleName</key><string>Sung test</string>
<key>CFBundleExecutable</key><string>test</string>
<key>CFBundlePackageType</key><string>APPL</string>
</dict></plist>"#;

/// Runs this test on the main thread of a bundle. Returns whether this is it.
fn is_inside(name: &str) -> bool {
    #[expect(
        clippy::disallowed_methods,
        reason = "this is how the run knows itself"
    )]
    if std::env::var_os(INSIDE).is_some() {
        return true;
    }
    let folder = tempfile::tempdir().unwrap();
    let contents = folder.path().join("Sung test.app/Contents");
    std::fs::create_dir_all(contents.join("MacOS")).unwrap();
    std::fs::write(contents.join("Info.plist"), INFO).unwrap();
    let program = contents.join("MacOS/test");
    std::fs::copy(std::env::current_exe().unwrap(), &program).unwrap();
    let ran = Program::new(&program)
        // With one thread a test runs on the main one.
        .args(["--exact", name, "--nocapture", "--test-threads=1"])
        .env(INSIDE, "1")
        .status();
    assert!(ran.unwrap().success());
    false
}

/// Lets the main thread do its work until this is there.
fn until<T>(what: &str, look: impl Fn() -> Option<T>) -> T {
    let begin = Instant::now();
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(begin.elapsed() < 4 * WAIT, "{what}");
        let soon = NSDate::dateWithTimeIntervalSinceNow(0.02);
        NSRunLoop::currentRunLoop().runUntilDate(&soon);
    }
}

/// What a program says, while the main thread goes on.
fn said(program: &str, args: &[&str]) -> String {
    let (tell, answer) = inbox();
    let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
    let run = Program::new(program)
        .args(args)
        .stderr(Stdio::inherit())
        .output();
    std::thread::spawn(move || tell(run));
    let ran = until(program, || answer.try_recv().ok()).unwrap();
    String::from_utf8(ran.stdout).unwrap()
}

/// Asks the part of the system that the keys and the menu bar ask. Only its own programs may, and
/// the one for scripts is one of them.
fn ask(script: &str) -> String {
    let begin = "ObjC.import('Foundation');\
        $.NSBundle.bundleWithPath('/System/Library/PrivateFrameworks/MediaRemote.framework').load;\
        ObjC.bindFunction('MRMediaRemoteSendCommand', ['bool', ['int', 'id']]);\
        ObjC.bindFunction('MRMediaRemoteSetElapsedTime', ['void', ['double']]);\
        const request = $.NSClassFromString('MRNowPlayingRequest');\
        const item = request.localNowPlayingItem;\
        const info = item.js ? item.nowPlayingInfo : $.NSDictionary.dictionary;\
        const word = name => ObjC.deepUnwrap(info.valueForKey(name));";
    let script = format!("{begin}{script}");
    said("osascript", &["-l", "JavaScript", "-e", &script])
        .trim()
        .to_owned()
}

fn serve() -> (Presence, Board, Receiver<Command>) {
    let board = Board::default();
    let (send, commands) = inbox();
    let presence = Presence::start(
        WHO,
        Some(&crate::Place::start().address),
        board.clone(),
        send,
        |_| {},
        nobody,
        |_| Some(PICTURE.into()),
    );
    (presence.unwrap(), board, commands)
}

#[test]
fn macos_shows_the_song_and_what_is_pressed_there_arrives() {
    if !is_inside("macos::macos_shows_the_song_and_what_is_pressed_there_arrives") {
        return;
    }
    // Only what counts as an application is shown.
    let app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    app.finishLaunching();
    let (presence, board, commands) = serve();
    let playing = at(true, TITLE);
    board.put(&playing);
    let words = "JSON.stringify(['Title', 'Artist', 'Album', 'Duration', 'PlaybackRate']\
        .map(name => word('kMRMediaRemoteNowPlayingInfo' + name)))";
    let track = playing.player.track.as_ref().unwrap();
    let wanted = serde_json::json!([
        TITLE,
        track.artist_line(),
        &*track.album.as_ref().unwrap().title,
        200,
        1
    ]);
    until("the song", || {
        let now = ask(words);
        println!(
            "{now} {}",
            ask("ObjC.unwrap($(request.localNowPlayingPlayerPath).description)")
        );
        (serde_json::from_str::<serde_json::Value>(&now).ok()? == wanted).then_some(())
    });
    let next = || until("a command", || commands.try_recv().ok());
    // By their numbers in that part of the system: play, pause, both, stop, next, previous.
    for (number, command) in [
        (1, Command::Pause),
        (2, Command::Toggle),
        (3, Command::Pause),
        (4, Command::Next),
        (5, Command::Previous),
    ] {
        ask(&format!("$.MRMediaRemoteSendCommand({number}, $())"));
        assert_eq!(next(), command);
    }
    ask("$.MRMediaRemoteSetElapsedTime(90)");
    assert_eq!(next(), Command::Seek(Duration::from_secs(90)));

    board.put(&at(false, TITLE));
    until("it waits", || {
        let rate = ask("word('kMRMediaRemoteNowPlayingInfoPlaybackRate')");
        (rate == "0").then_some(())
    });
    ask("$.MRMediaRemoteSendCommand(0, $())");
    assert_eq!(next(), Command::Resume);
    drop(presence);
    until("it has gone", || {
        let title = ask("word('kMRMediaRemoteNowPlayingInfoTitle')");
        (title != TITLE).then_some(())
    });
}

#[test]
fn the_computer_stays_awake_only_while_music_plays() {
    let (_presence, board, _commands) = serve();
    let me = format!("pid {}(", std::process::id());
    let holds = || {
        let all = said("pmset", &["-g", "assertions"]);
        let mut mine = all.lines().filter(|line| line.contains(&me));
        mine.any(|line| {
            line.contains("PreventUserIdleSystemSleep") && line.contains("Music is playing")
        })
    };
    let awake = |is_playing| with_choice(&at(is_playing, TITLE), DeskChoice::Awake(true));
    assert!(!holds());
    for _ in 0..2 {
        board.put(&awake(true));
        until("it is held", || holds().then_some(()));
        board.put(&awake(false));
        until("it is let go", || (!holds()).then_some(()));
    }
}

#[test]
fn a_second_start_has_the_first_show_its_window() {
    let place = crate::Place::start();
    let show = || sung_desktop::show(WHO, Some(&place.address));
    assert!(!show(), "nobody is there");
    let (_presence, _board, _commands, wishes) = place.serve_window();
    assert!(show());
    assert_eq!(wishes.try_recv(), Ok(sung_desktop::Wish::Open(None)));
}
