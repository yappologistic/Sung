//! What macOS says about the player in its menu bar and on its lock screen, and what is pressed
//! there. All of it goes over the main thread of a program, and the usual harness gives a test
//! another one, so this one is run by hand.

/// What this has to say to those who run tests: <https://nexte.st/docs/design/custom-test-harnesses/>
#[expect(clippy::print_stdout, reason = "whoever runs tests reads it")]
fn main() {
    let asked: Vec<String> = std::env::args().skip(1).collect();
    let has = |word: &str| asked.iter().any(|one| one == word);
    if !cfg!(target_os = "macos") || has("--ignored") {
        return;
    }
    if has("--list") {
        println!("macos_shows_the_song_and_what_is_pressed_there_arrives: test");
    } else {
        #[cfg(target_os = "macos")]
        macos::shows_the_song_and_what_is_pressed_there_arrives();
    }
}

#[cfg(target_os = "macos")]
mod macos {
    #![expect(
        clippy::unwrap_used,
        clippy::print_stdout,
        reason = "a failure should stop the test and say what there was"
    )]

    use std::process::Command as Program;
    use std::sync::Arc;
    use std::sync::mpsc::channel;
    use std::time::{Duration, Instant};

    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
    use objc2_foundation::{NSDate, NSRunLoop};
    use sung_desktop::{Board, Hands, Identity, Presence, Said, Sign};
    use sung_model::{Command, Snapshot, Status};
    use sung_testkit::{State, snapshot};

    const WAIT: Duration = Duration::from_secs(20);
    const TITLE: &str = "Sung test";

    /// Lets the main thread do its work until this is there.
    fn until<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> T {
        let begin = Instant::now();
        loop {
            if let Some(found) = look() {
                return found;
            }
            assert!(begin.elapsed() < WAIT, "{what}");
            let soon = NSDate::dateWithTimeIntervalSinceNow(0.02);
            NSRunLoop::currentRunLoop().runUntilDate(&soon);
        }
    }

    /// Presses something, by what the system calls that. It is only sent off, and what a program had
    /// not sent when it ended may be lost.
    fn press(what: &str) {
        ask(&format!("$.{what}; $.NSThread.sleepForTimeInterval(0.5)"));
    }

    /// Asks the part of the system that the keys and the menu bar ask. Only its own programs may,
    /// and the one for scripts is one of them.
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
        let (tell, answer) = channel();
        // The main thread has to go on meanwhile.
        let asked = std::thread::spawn(move || {
            let mut program = Program::new("osascript");
            let _ = tell.send(program.args(["-l", "JavaScript", "-e", &script]).output());
        });
        let said = until("an answer", || answer.try_recv().ok()).unwrap();
        asked.join().unwrap();
        println!("{}", String::from_utf8_lossy(&said.stderr));
        String::from_utf8(said.stdout).unwrap().trim().to_owned()
    }

    /// The song at a minute.
    fn at(is_playing: bool) -> Snapshot {
        let mut now = snapshot(State::Playing);
        let player = Arc::make_mut(&mut now.player);
        player.status = if is_playing {
            Status::Playing
        } else {
            Status::Paused
        };
        player.clock.at = Duration::from_secs(60);
        player.clock.taken = Instant::now();
        player.clock.rate = f32::from(u8::from(is_playing));
        let track = Arc::make_mut(player.track.as_mut().unwrap());
        track.title = TITLE.into();
        track.duration = Some(Duration::from_secs(200));
        now
    }

    /// A sign in no tray.
    struct Nowhere;

    impl Sign for Nowhere {
        fn say(&mut self, _: &Said) {}
    }

    pub(super) fn shows_the_song_and_what_is_pressed_there_arrives() {
        // Only what counts as an application is shown.
        let app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
        app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        app.finishLaunching();
        let who = Identity {
            bus_name: "sung_test",
            name: "Sung",
            desktop_entry: "sung-test-shown",
        };
        let (board, (send, commands)) = (Board::default(), channel());
        let send = parking_lot::Mutex::new(send);
        let presence = Presence::start(
            who,
            None,
            board.clone(),
            move |command| {
                let _ = send.lock().send(command);
            },
            |_| {},
            |_: Hands| Box::new(Nowhere),
            |_| Some("/System/Library/CoreServices/DefaultDesktop.heic".into()),
        );
        let presence = presence.unwrap();
        let playing = at(true);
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
            println!("{now}");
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
            press(&format!("MRMediaRemoteSendCommand({number}, $())"));
            assert_eq!(next(), command);
        }
        press("MRMediaRemoteSetElapsedTime(90)");
        assert_eq!(next(), Command::Seek(Duration::from_secs(90)));

        board.put(&at(false));
        until("it waits", || {
            let rate = ask("word('kMRMediaRemoteNowPlayingInfoPlaybackRate')");
            (rate == "0").then_some(())
        });
        press("MRMediaRemoteSendCommand(0, $())");
        assert_eq!(next(), Command::Resume);
        drop(presence);
        until("it has gone", || {
            let title = ask("word('kMRMediaRemoteNowPlayingInfoTitle')");
            (title != TITLE).then_some(())
        });
    }
}
