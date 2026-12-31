//! The words of a song that the person changes or brings along.

use std::fs;
use std::time::Duration;

use sung_model::{
    Command, Fact, Find, LightUp, Loadable, Lyrics, LyricsSource, NoticeKind, OtherWords, Question,
    Setting, Snapshot,
};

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

/// The other words there are for the song.
fn others(now: &Snapshot) -> Option<&[OtherWords]> {
    let question = Question::Words(track("lrc-1").id.clone());
    match now.fact(&question)? {
        Loadable::Ready(Fact::Words(others)) => Some(others),
        _ => None,
    }
}

#[test]
fn other_words_are_taken_and_kept_and_given_back() {
    let mut rig = Rig::new();
    let song = track("lrc-1");
    rig.play(&["lrc-1"]);
    rig.send(Command::Pause);
    rig.until(|now| is_from(now, LyricsSource::Lrclib));
    rig.send(Command::Ask(Question::Words(song.id.clone())));
    let now = rig.until(|now| others(now).is_some());
    let found = others(&now).unwrap();
    // Those with a time for every word come first.
    let said: Vec<&str> = found.iter().map(|other| &*other.lines[0].text).collect();
    assert_eq!(said, ["Да нет", "one"]);
    let text = found[0].text.clone();
    rig.send(Command::TakeLyrics(song.clone(), text));
    let now = rig.until(|now| is_from(now, LyricsSource::Chosen));
    let line = &words(&now).unwrap().lines[0];
    assert_eq!((&*line.text, line.beats.len()), ("Да нет", 2));
    assert_eq!(line.latin, None, "nobody asked for them");
    rig.send(Command::Set(Setting::Finds(Find::Latin(true))));
    let latin = |now: &Snapshot| words(now)?.lines[0].latin.clone();
    let now = rig.until(|now| latin(now).is_some());
    assert_eq!(latin(&now).as_deref(), Some("Da net"));
    rig.close();
    rig.open();
    let now = rig.until(|now| is_from(now, LyricsSource::Chosen));
    assert_eq!(latin(&now).as_deref(), Some("Da net"));
    rig.send(Command::ForgetLyrics(song.id.clone()));
    rig.until(|now| is_from(now, LyricsSource::Lrclib));
}

#[test]
fn a_song_can_have_no_words_at_all() {
    let mut rig = Rig::new();
    let song = track("lrc-1");
    rig.play(&["lrc-1"]);
    rig.send(Command::Pause);
    rig.until(|now| is_from(now, LyricsSource::Lrclib));
    rig.send(Command::TakeLyrics(song.clone(), "".into()));
    let now = rig.until(|now| is_from(now, LyricsSource::Nobody));
    assert_eq!(words(&now).unwrap().lines.len(), 0);
    let before = asked(&rig);
    rig.close();
    rig.open();
    rig.until(|now| is_from(now, LyricsSource::Nobody));
    // Not another one, and nobody is asked for what is not wanted.
    assert_eq!(asked(&rig), before);
    rig.send(Command::ForgetLyrics(song.id.clone()));
    rig.until(|now| is_from(now, LyricsSource::Lrclib));
}

/// How many words of the first line have a time.
fn beats(now: &Snapshot) -> Option<usize> {
    Some(words(now)?.lines.first()?.beats.len())
}

/// The catalogue has times for lines. Where light runs through letters or words, lrclib.net is
/// asked for finer ones: once for a song, and not where nobody wants them.
#[test]
fn a_song_of_the_catalogue_gets_a_time_for_each_word() {
    let mut rig = Rig::new();
    rig.play(&["timed-1"]);
    let now = rig.until(|now| beats(now) == Some(2));
    // The words are the catalogue's still, and stand where they stood.
    let found = words(&now).unwrap();
    assert_eq!(found.source, LyricsSource::YouTube);
    assert_eq!(&*found.lines[0].text, "One, two");
    assert_eq!(start(&now), Some(1000));
    let before = asked(&rig);
    assert!(before <= 2, "{before} requests");
    // Other words than the catalogue's change nothing, and neither do none.
    rig.play(&["timed-other", "timed-none"]);
    rig.until_playing("timed-other");
    rig.until(|now| beats(now) == Some(0));
    while asked(&rig) == before {
        std::thread::sleep(Duration::from_millis(5));
    }
    rig.send(Command::Next);
    rig.until_playing("timed-none");
    rig.until(|now| beats(now) == Some(0));
    while asked(&rig) < before + 4 {
        std::thread::sleep(Duration::from_millis(5));
    }
    let before = asked(&rig);
    // Known by now, what came of it and that nothing did.
    rig.play(&["timed-1"]);
    rig.until_playing("timed-1");
    rig.until(|now| beats(now) == Some(2));
    rig.play(&["timed-none"]);
    rig.until_playing("timed-none");
    rig.until(|now| beats(now) == Some(0));
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(asked(&rig), before);
}

#[test]
fn nobody_is_asked_for_finer_times_that_nobody_wants() {
    let lines = Setting::Finds(Find::LightUp(LightUp::Lines));
    for choice in [lines, Setting::OnlineLyrics(false)] {
        let mut rig = Rig::new();
        rig.send(Command::Set(choice.clone()));
        rig.play(&["timed-1"]);
        rig.until(|now| beats(now) == Some(0));
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(asked(&rig), 0, "{choice:?}");
        if let Setting::Finds(_) = choice {
            // It is asked as soon as somebody wants them.
            rig.send(Command::Set(Setting::Finds(Find::LightUp(LightUp::Words))));
            rig.until(|now| beats(now) == Some(2));
        }
    }
}

/// Only words of the catalogue are asked for again. Others that have times for their lines are what
/// somebody has chosen or a file has brought, and nobody hears of that song.
#[test]
fn words_that_are_not_of_the_catalogue_are_asked_for_nowhere() {
    let light = |light| Command::Set(Setting::Finds(Find::LightUp(light)));
    let mut rig = Rig::new();
    let file = rig.home.join("own words");
    fs::write(&file, "[00:01.00]One, two").unwrap();
    rig.send(light(LightUp::Lines));
    rig.play(&["timed-1"]);
    rig.until(|now| is_from(now, LyricsSource::YouTube));
    let track = track("timed-1");
    rig.send(Command::UseLyrics { track, file });
    rig.until(|now| is_from(now, LyricsSource::File));
    rig.send(light(LightUp::Letters));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(asked(&rig), 0);
    assert_eq!(beats(&rig.now()), Some(0));
}
