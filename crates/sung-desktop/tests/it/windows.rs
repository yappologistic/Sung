//! What Windows itself says about the player, asked as its quick settings do.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sung_desktop::{Board, Identity, Presence, status};
use sung_model::{Command, DeskChoice, Repeat, Setting};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Playback,
};
use windows::Media::MediaPlaybackAutoRepeatMode;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};

use crate::Place;
use crate::others::{at, nobody};
use crate::player::{WAIT, WHO, inbox, on_row, with_choice};

/// One red dot.
const PICTURE: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0xf8, 0xcf, 0xc0, 0x00,
    0x00, 0x03, 0x01, 0x01, 0x00, 0xf7, 0x03, 0x41, 0x43, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e,
    0x44, 0xae, 0x42, 0x60, 0x82,
];

/// Tenths of a millionth of a second.
fn seconds(span: windows::Foundation::TimeSpan) -> i64 {
    span.Duration / 10_000_000
}

fn until<T>(what: &str, look: impl Fn() -> windows::core::Result<Option<T>>) -> T {
    let begin = Instant::now();
    loop {
        match look() {
            Ok(Some(found)) => return found,
            other => assert!(begin.elapsed() < WAIT, "{what}: {:?}", other.err()),
        }
        std::thread::park_timeout(Duration::from_millis(20));
    }
}

fn title(session: &Session) -> windows::core::Result<String> {
    let shown = session.TryGetMediaPropertiesAsync()?.join()?;
    Ok(shown.Title()?.to_string())
}

fn is(session: &Session, wanted: Playback) -> windows::core::Result<Option<()>> {
    Ok((session.GetPlaybackInfo()?.PlaybackStatus()? == wanted).then_some(()))
}

fn serve(
    place: &Place,
    who: Identity,
    cover: &Path,
) -> (Presence, Board, std::sync::mpsc::Receiver<Command>) {
    let (board, cover) = (Board::default(), cover.to_owned());
    let (send, commands) = inbox();
    let presence = Presence::start(
        who,
        Some(&place.address),
        board.clone(),
        send,
        |_| {},
        nobody,
        move |_| Some(cover.clone()),
    );
    (presence.unwrap(), board, commands)
}

#[test]
fn windows_shows_the_song_and_what_is_pressed_there_arrives() {
    sung_native::identity::take(WHO.desktop_entry, WHO.name).unwrap();
    let folder = tempfile::tempdir().unwrap();
    let cover = folder.path().join("a cover");
    std::fs::write(&cover, PICTURE).unwrap();
    let (presence, board, commands) = serve(&Place::start(), WHO, &cover);
    let title_now = format!("Sung test {}", std::process::id());
    let playing = at(true, &title_now);
    board.put(&playing);

    // The part of the system that knows them all may only just begin.
    let manager = until("the manager", || Manager::RequestAsync()?.join().map(Some));
    let find = || -> windows::core::Result<Option<Session>> {
        for session in manager.GetSessions()? {
            if title(&session)? == title_now {
                return Ok(Some(session));
            }
        }
        Ok(None)
    };
    let session = until("a session", find);
    until("it plays", || is(&session, Playback::Playing));
    let who = session.SourceAppUserModelId().unwrap();
    assert_eq!(who.to_string(), WHO.desktop_entry);
    let song = playing.player.track.as_ref().unwrap();
    // The cover comes a moment after the rest.
    let picture = until("a cover", || {
        let shown = session.TryGetMediaPropertiesAsync()?.join()?;
        assert_eq!(shown.Artist()?, *song.artist_line());
        assert_eq!(shown.AlbumTitle()?, *song.album.as_ref().unwrap().title);
        shown.Thumbnail().map(Some)
    });
    let bytes = picture.OpenReadAsync().unwrap().join().unwrap();
    assert!(bytes.Size().unwrap() > 0);
    let line = session.GetTimelineProperties().unwrap();
    assert_eq!(seconds(line.EndTime().unwrap()), 200);
    assert!((60..65).contains(&seconds(line.Position().unwrap())));

    let next = || commands.recv_timeout(WAIT).unwrap();
    macro_rules! press {
        ($what:expr) => {
            assert!($what.unwrap().join().unwrap())
        };
    }
    press!(session.TryPauseAsync());
    assert_eq!(next(), Command::Pause);
    press!(session.TryStopAsync());
    assert_eq!(next(), Command::Pause);
    press!(session.TrySkipNextAsync());
    assert_eq!(next(), Command::Next);
    press!(session.TrySkipPreviousAsync());
    assert_eq!(next(), Command::Previous);
    press!(session.TryChangePlaybackPositionAsync(90 * 10_000_000));
    assert_eq!(next(), Command::Seek(Duration::from_secs(90)));
    press!(session.TryChangeShuffleActiveAsync(true));
    assert_eq!(next(), Command::Shuffle(true));
    press!(session.TryChangeAutoRepeatModeAsync(MediaPlaybackAutoRepeatMode::Track));
    assert_eq!(next(), Command::Repeat(Repeat::One));
    press!(session.TryChangePlaybackRateAsync(1.5));
    assert_eq!(next(), Command::Set(Setting::Speed(150)));

    board.put(&at(false, &title_now));
    until("it waits", || is(&session, Playback::Paused));
    press!(session.TryPlayAsync());
    assert_eq!(next(), Command::Resume);
    drop(presence);
    until("it has gone", || Ok(find()?.is_none().then_some(())));
}

#[test]
fn a_song_that_begins_is_announced() {
    // Nobody else says anything in this name.
    let who = Identity {
        desktop_entry: "io.github.yappologistic.sung-test-notices",
        ..WHO
    };
    sung_native::identity::take(who.desktop_entry, who.name).unwrap();
    let folder = tempfile::tempdir().unwrap();
    let cover = folder.path().join("a cover");
    std::fs::write(&cover, PICTURE).unwrap();
    let (presence, board, _commands) = serve(&Place::start(), who, &cover);
    let mut wanted = at(true, "");
    Arc::make_mut(&mut wanted.settings).notifications = true;
    let history = ToastNotificationManager::History().unwrap();
    let said = || -> windows::core::Result<Vec<String>> {
        let kept = history.GetHistoryWithId(&who.desktop_entry.into())?;
        let words = |one: ToastNotification| one.Content()?.GetXml();
        kept.into_iter()
            .map(|one| words(one).map(|xml| xml.to_string()))
            .collect()
    };
    // Each takes the place of the last.
    for (row, title) in ["One & all", "Two"].into_iter().enumerate() {
        board.put(&on_row(&wanted, row, title));
        let title = title.replace('&', "&amp;");
        let xml = until("a notification", || {
            Ok(match &said()?[..] {
                [xml] if xml.contains(&title) => Some(xml.clone()),
                _ => None,
            })
        });
        assert!(xml.contains("a%20cover"), "{xml}");
    }
    drop(presence);
    until("it is taken away", || Ok(said()?.is_empty().then_some(())));
}

/// Songs that come and go, with or without a cover and a notification.
fn soak_songs(has_cover: bool, notifies: bool) {
    let place = Place::start();
    let folder = tempfile::tempdir().unwrap();
    let cover = folder.path().join("a cover");
    if has_cover {
        std::fs::write(&cover, PICTURE).unwrap();
    }
    let (_presence, board, _commands) = serve(&place, WHO, &cover);
    let mut wanted = with_choice(&at(true, ""), DeskChoice::Background(true));
    Arc::make_mut(&mut wanted.settings).notifications = notifies;
    sung_testkit::assert_no_leak(200, 1024, |round| {
        let title = format!("Song {round}");
        board.put(&on_row(&wanted, round % 6, &title));
        let begin = Instant::now();
        while !status(WHO, Some(&place.address)).contains(&title) {
            assert!(begin.elapsed() < WAIT, "{title}");
        }
    });
}

#[test]
fn soak_songs_leave_nothing_behind() {
    soak_songs(false, false);
}

#[test]
fn soak_covers_leave_nothing_behind() {
    soak_songs(true, false);
}

#[test]
fn soak_notifications_leave_nothing_behind() {
    soak_songs(false, true);
}
