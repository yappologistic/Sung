//! The words of a song that the person changes or brings along.

use std::fs;
use std::time::Duration;

use sung_model::{Command, Loadable, Lyrics, LyricsSource, NoticeKind, Setting, Snapshot};

use crate::rig::{Rig, texts, track};

fn words(now: &Snapshot) -> Option<&Lyrics> {
    match &*now.lyrics {
        Loadable::Ready(words) => words.as_ref(),
        _ => None,
    }
}

fn is_from(now: &Snapshot, source: LyricsSource) -> bool {
    words(now).is_some_and(|words| words.source == source)
}

/// When the first line starts, in milliseconds.
fn start(now: &Snapshot) -> Option<u128> {
    Some(words(now)?.lines.first()?.start?.as_millis())
}

fn asked(rig: &Rig) -> usize {
    let requests = rig.requests.lock();
    let asked = requests.iter().filter(|path| path.starts_with("/api"));
    asked.count()
}

#[test]
fn a_file_with_words_is_used_kept_and_forgotten() {
    let mut rig = Rig::new();
    let file = rig.home.join("my words");
    fs::write(&file, "[offset:-500]\n[00:02.00]mine\n[00:02.50]too").unwrap();
    rig.play(&["lrc-1"]);
    rig.send(Command::Pause);
    rig.until(|now| is_from(now, LyricsSource::Lrclib));
    rig.send(Command::UseLyrics {
        track: track("lrc-1"),
        file: file.clone(),
    });
    let now = rig.until(|now| is_from(now, LyricsSource::File));
    assert_eq!(start(&now), Some(2500));
    assert_eq!(words(&now).unwrap().lines.len(), 2);
    // They are a copy, and there the next time.
    fs::remove_file(&file).unwrap();
    rig.close();
    rig.open();
    let now = rig.until(|now| is_from(now, LyricsSource::File));
    assert_eq!(start(&now), Some(2500));
    rig.send(Command::ShiftLyrics(track("lrc-1").id.clone(), 100));
    rig.until(|now| start(now) == Some(2600));
    // The time a person has set is that of the song, whatever its words are.
    fs::write(&file, "[00:04.00]others").unwrap();
    rig.send(Command::UseLyrics {
        track: track("lrc-1"),
        file: file.clone(),
    });
    rig.until(|now| start(now) == Some(4100));
    rig.send(Command::ForgetLyrics(track("lrc-1").id.clone()));
    let now = rig.until(|now| is_from(now, LyricsSource::Lrclib));
    assert_eq!((start(&now), words(&now).unwrap().shift), (Some(1000), 0));
    rig.close();
    rig.open();
    let now = rig.until(|now| words(now).is_some());
    assert_eq!(start(&now), Some(1000));
    // For a song that is not on it is only kept.
    fs::write(&file, "[00:01.00]other").unwrap();
    rig.send(Command::UseLyrics {
        track: track("long-1"),
        file,
    });
    rig.pass(Duration::from_millis(300));
    assert!(is_from(&rig.now(), LyricsSource::Lrclib));
    rig.play(&["long-1"]);
    rig.until(|now| is_from(now, LyricsSource::File));
}

#[test]
fn a_file_without_words_is_refused_and_the_words_stay() {
    let mut rig = Rig::new();
    rig.play(&["lrc-1"]);
    rig.send(Command::Pause);
    rig.until(|now| is_from(now, LyricsSource::Lrclib));
    let large = "[00:01.00]la\n".repeat(20_000 + 200);
    assert!(large.len() > 256 << 10);
    for (name, text, why) in [
        ("empty", Some("[ar:Nobody]\n\n"), "no lyrics in that file"),
        ("large", Some(&*large), "larger than 256 KB"),
        ("missing", None, "could not be read"),
    ] {
        let file = rig.home.join(name);
        if let Some(text) = text {
            fs::write(&file, text).unwrap();
        }
        let track = track("lrc-1");
        rig.send(Command::UseLyrics { track, file });
        let now = rig.until(|now| texts(now).iter().any(|text| text.contains(why)));
        assert!(is_from(&now, LyricsSource::Lrclib));
        let notice = now.notices.last().unwrap();
        assert_eq!(notice.kind, NoticeKind::Problem);
    }
}

#[test]
fn words_are_moved_in_time_and_stay_moved() {
    let mut rig = Rig::new();
    let id = track("lrc-1").id.clone();
    let shift = |rig: &Rig, by| rig.send(Command::ShiftLyrics(id.clone(), by));
    rig.play(&["lrc-1"]);
    rig.send(Command::Pause);
    rig.until(|now| start(now) == Some(1000));
    // As a slider sends them. Each is counted from what the source says, not from the last.
    for by in [100, 200, 300, 250] {
        shift(&rig, by);
    }
    let now = rig.until(|now| start(now) == Some(1250));
    assert_eq!(words(&now).unwrap().shift, 250);
    shift(&rig, -1500);
    let now = rig.until(|now| start(now) == Some(0));
    assert_eq!(words(&now).unwrap().shift, -1500);
    rig.close();
    rig.open();
    let now = rig.until(|now| words(now).is_some());
    assert_eq!((start(&now), words(&now).unwrap().shift), (Some(0), -1500));
    // No farther than a slider goes.
    shift(&rig, i32::MAX);
    let now = rig.until(|now| start(now) == Some(11_000));
    assert_eq!(words(&now).unwrap().shift, Lyrics::SHIFT);
    shift(&rig, 0);
    rig.until(|now| start(now) == Some(1000));
}

#[test]
fn looking_again_asks_again() {
    let mut rig = Rig::new();
    rig.play(&["tone-1"]);
    rig.send(Command::Pause);
    rig.until(|now| now.player.track.is_some() && *now.lyrics == Loadable::Ready(None));
    let before = asked(&rig);
    assert_eq!(before, 2, "by its name, and with a search");
    rig.send(Command::RetryLyrics);
    rig.until(|now| *now.lyrics == Loadable::Loading);
    rig.until(|now| *now.lyrics == Loadable::Ready(None));
    assert_eq!(asked(&rig), 2 * before);
    // Nobody is asked who is not to be asked.
    rig.send(Command::Set(Setting::OnlineLyrics(false)));
    rig.send(Command::RetryLyrics);
    rig.pass(Duration::from_millis(300));
    assert_eq!(asked(&rig), 2 * before);
}
