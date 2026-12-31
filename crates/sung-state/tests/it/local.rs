//! The person's own files, with real ones in a folder that changes while the app is open.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use sung_model::{
    Command, Edit, Loadable, LyricsSource, Moving, NoticeKind, PageBody, PageRequest, Repeat, Scan,
    SearchFilter, Setting, Snapshot, Source, Status, Track, View,
};

use crate::files::{ffmpeg, is_near, make, pixels};
use crate::rig::{Rig, once_let_go, queued, texts};
use crate::server::film;

/// Writes two seconds of sound. It is there as a whole or not at all, as a file manager does it.
fn song(path: &Path, title: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let part = path.with_extension("part.flac");
    let part = part.with_file_name(format!(".{}", part.file_name().unwrap().to_str().unwrap()));
    let title = format!("title={title}");
    let tags = ["-metadata", &title, "-metadata", "artist=Ann"];
    let sound = ["-f", "lavfi", "-i", "sine=440:d=2"];
    ffmpeg(
        &[&sound[..], &tags, &["-metadata", "album=Files"]].concat(),
        &part,
    );
    fs::rename(part, path).unwrap();
}

fn songs() -> PageRequest {
    PageRequest::Browse {
        source: Source::Local,
        view: View::Songs,
    }
}

/// The songs on the open page of all files.
fn listed(now: &Snapshot) -> Vec<Arc<Track>> {
    match now.pages.get(&songs()).map(|page| &**page) {
        Some(Loadable::Ready(PageBody::Search(found))) => found.tracks.to_vec(),
        _ => Vec::new(),
    }
}

fn titles(tracks: &[Arc<Track>]) -> Vec<&str> {
    tracks.iter().map(|track| &*track.title).collect()
}

fn is_listed(now: &Snapshot, wanted: &[&str]) -> bool {
    titles(&listed(now)) == wanted && now.sources.files.scan == Scan::Idle
}

/// A rig whose files are all in one folder, with the page of all songs open.
fn with_folder(files: &[(&str, &str)]) -> (Rig, PathBuf) {
    let mut rig = Rig::new();
    let music = rig.home.join("music");
    for (name, title) in files {
        song(&music.join(name), title);
    }
    rig.send(Command::Open(songs()));
    rig.send(Command::AddFolder(music.clone()));
    rig.until(|now| {
        now.sources.files.songs == files.len()
            && listed(now).len() == files.len()
            && now.sources.files.scan == Scan::Idle
    });
    (rig, music)
}

#[test]
fn a_folder_is_followed_while_the_app_is_open() {
    let (mut rig, music) = with_folder(&[("a.flac", "Alpha"), ("deep/b.flac", "Beta")]);
    let now = rig.until(|now| texts(now).contains(&"Added 2 songs"));
    assert_eq!(*now.sources.files.folders[0].path, *music);
    // They are part of the library.
    rig.until(|now| now.library.albums.len() == 1);

    // A new one in a folder that is new as well.
    song(&music.join("new/c.flac"), "Gamma");
    rig.until(|now| is_listed(now, &["Alpha", "Beta", "Gamma"]));
    // Nobody asked, so nobody is told.
    assert!(!texts(&rig.now()).contains(&"Added 1 song"));

    // Its tags are changed while it is on show and queued.
    let tracks = listed(&rig.now());
    let id = tracks[0].id.0.to_string();
    rig.play_tracks(tracks);
    rig.until_playing(&id);
    rig.send(Command::Pause);
    song(&music.join("a.flac"), "Alpha, corrected");
    let now = rig.until(|now| is_listed(now, &["Alpha, corrected", "Beta", "Gamma"]));
    assert_eq!(&*now.queue.items[0].track.title, "Alpha, corrected");
    let now = rig.until(|now| {
        let track = now.player.track.as_ref();
        track.is_some_and(|track| &*track.title == "Alpha, corrected")
    });
    assert_eq!(now.queue.current, Some(0), "it goes on");

    fs::remove_file(music.join("deep/b.flac")).unwrap();
    let now = rig.until(|now| now.sources.files.gone.len() == 1);
    assert!(
        is_listed(&now, &["Alpha, corrected", "Beta", "Gamma"]),
        "it stays, and is gone"
    );
    song(&music.join("deep/b.flac"), "Beta");
    rig.until(|now| now.sources.files.gone.is_empty());

    // Not any more.
    rig.send(Command::Set(Setting::WatchFolders(false)));
    song(&music.join("d.flac"), "Delta");
    rig.pass(Duration::from_secs(3));
    assert_eq!(listed(&rig.now()).len(), 3);
    rig.send(Command::Rescan);
    rig.until(|now| texts(now).contains(&"Added 1 song"));
    rig.send(Command::RemoveFolder(music));
    let now = rig.until(|now| now.sources.files.songs == 0);
    assert!(now.sources.files.folders.is_empty());
    rig.until(|now| is_listed(now, &[]) && now.library.albums.is_empty());
}

#[test]
fn a_song_that_was_moved_is_the_same_song_when_it_is_found() {
    let (mut rig, music) = with_folder(&[("a.flac", "Alpha"), ("b.flac", "Beta")]);
    let tracks = listed(&rig.now());
    let (id, other) = (tracks[0].id.clone(), tracks[1].clone());
    make(&mut rig, "Mine", vec![tracks[0].clone(), other]);
    rig.send(Command::Edit(Edit::Like(tracks[0].clone(), true)));
    rig.play_tracks(tracks);
    rig.until_playing(&id.0);
    rig.send(Command::Pause);

    let to = rig.home.join("elsewhere").join("z.flac");
    fs::create_dir_all(to.parent().unwrap()).unwrap();
    once_let_go(|| fs::rename(music.join("a.flac"), &to));
    rig.until(|now| now.sources.files.gone.contains_key(&id));
    rig.send(Command::Locate {
        id: id.clone(),
        file: to.clone(),
    });
    let now = rig.until(|now| now.sources.files.gone.is_empty());
    assert_eq!(now.sources.files.songs, 2);
    let now = rig.until(|now| *now.library.liked[0].remote == *to.to_str().unwrap());
    assert_eq!(now.library.liked[0].id, id);
    assert_eq!(*now.queue.items[0].track, *now.library.liked[0]);
    // It plays from where it is.
    rig.send(Command::PlayCollection {
        id: now.library.playlists[0].id.clone(),
        shuffle: false,
    });
    rig.until(|now| now.player.status == Status::Playing && queued(now)[0] == &*id.0);
    // The next look does not take it for gone, though it is in no folder.
    rig.send(Command::Rescan);
    let now = rig.until(|now| texts(now).contains(&"Nothing new in the music folders"));
    assert!(now.sources.files.gone.is_empty());

    rig.send(Command::Locate {
        id,
        file: rig.home.join("modules/address"),
    });
    rig.until(|now| texts(now).contains(&"That is not a music file"));
}

#[test]
fn a_song_is_taken_out_and_put_back() {
    let (mut rig, music) = with_folder(&[("a.flac", "Alpha"), ("b.flac", "Beta")]);
    let id = listed(&rig.now())[0].id.clone();
    rig.send(Command::ForgetFiles(vec![id]));
    rig.until(|now| is_listed(now, &["Beta"]));
    rig.send(Command::Rescan);
    let now = rig.until(|now| texts(now).contains(&"Nothing new in the music folders"));
    assert!(is_listed(&now, &["Beta"]), "looking does not bring it back");
    rig.send(Command::Undo);
    rig.until(|now| is_listed(now, &["Alpha", "Beta"]));

    // A single file, and one that is none.
    let alone = music.with_file_name("single.flac");
    song(&alone, "Single");
    let text = music.with_file_name("words.txt");
    fs::write(&text, "words").unwrap();
    rig.send(Command::AddFiles(vec![alone, text]));
    let now = rig.until(|now| is_listed(now, &["Alpha", "Beta", "Single"]));
    assert!(texts(&now).contains(&"Added 1 song. 1 file could not be read"));

    // What cannot be looked through is refused with a word about why.
    rig.send(Command::AddFolder(music.with_file_name("nowhere")));
    let is_said = |now: &Snapshot| {
        let mut notices = now.notices.iter();
        notices.any(|one| one.kind == NoticeKind::Problem && one.text.contains("nowhere"))
    };
    rig.until(is_said);
}

#[test]
fn what_changed_while_it_was_closed_is_found_at_the_next_start() {
    let (mut rig, music) = with_folder(&[("a.flac", "Alpha")]);
    rig.close();
    song(&music.join("b.flac"), "Beta");
    fs::remove_file(music.join("a.flac")).unwrap();
    rig.open();
    assert_eq!(rig.now().sources.files.songs, 1, "it knows from before");
    rig.send(Command::Open(PageRequest::Find {
        source: Source::Local,
        query: "bet".into(),
        filter: SearchFilter::All,
    }));
    let now = rig.until(|now| now.sources.files.songs == 2);
    rig.until(|now| now.sources.files.gone.len() == 1);
    drop(now);
    let is_found = |now: &Snapshot| {
        let mut pages = now.pages.values();
        pages.any(|page| {
            matches!(&**page, Loadable::Ready(PageBody::Search(found)) if found.tracks.len() == 1)
        })
    };
    rig.until(is_found);
}

#[test]
fn the_folders_of_the_old_library_are_looked_through() {
    let mut rig = Rig::new();
    let music = rig.home.join("music");
    song(&music.join("a.flac"), "Alpha");
    let old = rig.home.join("old");
    fs::create_dir_all(&old).unwrap();
    let library = serde_json::json!({"musicFolders": [music.to_str()]});
    fs::write(old.join("library.json"), library.to_string()).unwrap();
    rig.send(Command::ImportOld(old));
    rig.until(|now| now.sources.files.songs == 1 && now.library.albums.len() == 1);
}

/// Somebody who names a song has one in a folder in mind before one from anywhere.
#[test]
fn words_play_a_song_of_a_folder_before_one_from_the_search() {
    let (mut rig, _) = with_folder(&[("a.flac", "Alpha")]);
    let find = |words: &str| Command::PlayFound {
        words: words.into(),
        queue: false,
    };
    rig.send(find("alpha ann"));
    let playing = |now: &Snapshot, title: &str| {
        let track = now.player.track.as_ref();
        track.is_some_and(|track| &*track.title == title)
    };
    rig.until(|now| playing(now, "Alpha"));
    rig.send(find("long-7 long-8"));
    rig.until_playing("long-7");
}

#[test]
fn stopping_keeps_what_was_read() {
    let mut rig = Rig::new();
    let music = rig.home.join("music");
    // Of a kind that is asked about with a program, which takes a while.
    fs::create_dir_all(&music).unwrap();
    let sound = [
        "-f",
        "lavfi",
        "-i",
        "sine=440:d=2",
        "-metadata",
        "title=Song",
    ];
    ffmpeg(&sound, &music.join("0.wav"));
    for copy in 1..200 {
        fs::hard_link(music.join("0.wav"), music.join(format!("{copy}.wav"))).unwrap();
    }
    rig.send(Command::AddFolder(music));
    // It says how many songs it has read before it hands them over.
    let reads = |now: &Snapshot| {
        let scan = now.sources.files.scan;
        matches!(scan, Scan::Reading { done: 1.., of: 200 })
    };
    rig.at_once(reads, Command::StopScan);
    rig.until(|now| now.sources.files.scan == Scan::Idle);
    // It has stopped at once. What the readers had in hand follows.
    let now = rig.until(|now| now.sources.files.songs > 0);
    let kept = now.sources.files.songs;
    assert!(kept < 200, "{kept}");
    assert!(now.sources.files.gone.is_empty());
    // The next look goes on where this one stopped.
    rig.send(Command::Rescan);
    let left = 200 - kept;
    rig.until(|now| matches!(now.sources.files.scan, Scan::Reading { of, .. } if of == left));
    rig.until(|now| now.sources.files.songs > kept);
}

#[test]
fn the_picture_in_a_song_is_made_as_small_as_it_is_drawn() {
    let mut rig = Rig::new();
    let file = rig.home.join("a.flac");
    let inputs = ["-f", "lavfi", "-i", "sine=440:d=1", "-f", "lavfi", "-i"];
    let picture = [
        "color=red:s=900x900:d=1",
        "-map",
        "0",
        "-map",
        "1",
        "-frames:v",
        "1",
    ];
    let kind = ["-c:v", "png", "-disposition:v", "attached_pic"];
    ffmpeg(&[&inputs[..], &picture, &kind].concat(), &file);
    rig.send(Command::Open(songs()));
    rig.send(Command::AddFiles(vec![file.clone()]));
    let now = rig.until(|now| listed(now).len() == 1);
    let art = listed(&now)[0].art.clone().unwrap();
    let pictures = rig.engine().art();
    let bytes = pictures.bytes(&art, 100, 1 << 20).unwrap();
    let small = rig.home.join("small.jpg");
    fs::write(&small, &bytes).unwrap();
    let (seen, side) = pixels(&small);
    assert_eq!(side, 120);
    assert!(is_near(seen[side], [254, 0, 0]), "{:?}", seen[side]);
    // The desktop gets a file of its own, not the song.
    let whole = pictures.file(&art).unwrap();
    assert_eq!(pixels(&whole).1, 544);
    // It is there without the song from now on.
    fs::remove_file(&file).unwrap();
    assert_eq!(pictures.bytes(&art, 100, 1 << 20).unwrap(), bytes);
    assert!(pictures.bytes(&art, 300, 1 << 20).is_err());
}

#[test]
fn a_film_beside_the_music_moves_its_cover() {
    let (mut rig, music) = with_folder(&[("a/one.flac", "One"), ("b/two.flac", "Two")]);
    fs::write(music.join("a/Cover.mp4"), film()).unwrap();
    let now = rig.until(|now| is_listed(now, &["One", "Two"]));
    // The first one is short, and goes on until something of the film was seen.
    rig.send(Command::Repeat(Repeat::One));
    rig.play_tracks(listed(&now));
    rig.until(|now| now.player.moving == Moving::Beside);
    let begin = std::time::Instant::now();
    while rig.engine().frame().is_none() {
        assert!(begin.elapsed() < crate::rig::PATIENCE);
        rig.pass(Duration::from_millis(16));
    }
    rig.send(Command::Next);
    let two = listed(&now)[1].id.clone();
    rig.until(|now| {
        let is_two = now
            .player
            .track
            .as_ref()
            .is_some_and(|track| track.id == two);
        is_two && now.player.moving == Moving::None
    });
    // Its name is nobody's business.
    assert_eq!(rig.shopping(), [""; 0]);
}

#[test]
fn words_beside_the_music_come_before_those_of_others() {
    let (mut rig, music) = with_folder(&[("one.flac", "One"), ("lrc-1.flac", "Lrc-1")]);
    fs::write(music.join("one.lrc"), "[00:01.00]from the folder").unwrap();
    fs::write(music.join("lrc-1.lrc"), "[ti:nothing sung]").unwrap();
    let now = rig.until(|now| is_listed(now, &["Lrc-1", "One"]));
    let songs = listed(&now);
    let source = |now: &Snapshot| match &*now.lyrics {
        Loadable::Ready(Some(words)) => Some(words.source),
        _ => None,
    };
    rig.play_tracks(vec![Arc::clone(&songs[1])]);
    rig.send(Command::Pause);
    rig.until(|now| source(now) == Some(LyricsSource::File));
    let asked = |rig: &Rig| {
        rig.requests
            .lock()
            .iter()
            .any(|path| path.starts_with("/api"))
    };
    assert!(!asked(&rig));
    // A file without words leaves it to the others.
    rig.play_tracks(vec![Arc::clone(&songs[0])]);
    rig.send(Command::Pause);
    let id = &songs[0].id;
    rig.until(|now| {
        let is_on = now.player.track.as_ref().is_some_and(|on| on.id == *id);
        is_on && *now.lyrics == Loadable::Ready(None)
    });
    assert!(asked(&rig));
}

/// The program that decodes them is one that Sung may have brought along, and that can do only what
/// it was built for.
#[test]
fn every_kind_of_file_is_found_and_heard() {
    let kinds: [(&str, &[&str]); 17] = [
        ("mp3.mp3", &["-c:a", "libmp3lame"]),
        ("flac.flac", &["-c:a", "flac"]),
        ("flac-24.flac", &["-c:a", "flac", "-sample_fmt", "s32"]),
        ("vorbis.ogg", &["-c:a", "vorbis", "-strict", "-2"]),
        ("opus-in-ogg.ogg", &["-c:a", "libopus"]),
        ("flac-in-ogg.ogg", &["-c:a", "flac"]),
        ("opus.opus", &["-c:a", "libopus"]),
        ("aac.m4a", &["-c:a", "aac"]),
        ("alac.m4a", &["-c:a", "alac"]),
        ("adts.aac", &["-c:a", "aac"]),
        ("wav.wav", &["-c:a", "pcm_s16le"]),
        ("wav-24.wav", &["-c:a", "pcm_s24le"]),
        ("wav-float.wav", &["-c:a", "pcm_f32le"]),
        ("aiff.aiff", &["-c:a", "pcm_s16be"]),
        ("aif.aif", &["-c:a", "pcm_s24be"]),
        ("wma-1.wma", &["-c:a", "wmav1"]),
        ("wma-2.wma", &["-c:a", "wmav2"]),
    ];
    let mut rig = Rig::new();
    let music = rig.home.join("music");
    fs::create_dir(&music).unwrap();
    for (name, how) in kinds {
        let sound = ["-f", "lavfi", "-i", "sine=440:r=44100:d=2", "-ac", "2"];
        ffmpeg(&[&sound[..], how].concat(), &music.join(name));
    }
    rig.send(Command::Open(songs()));
    rig.send(Command::AddFolder(music));
    let now =
        rig.until(|now| now.sources.files.songs == kinds.len() && listed(now).len() == kinds.len());
    for song in listed(&now) {
        let is_right = |time: Duration| (1_800..2_300).contains(&time.as_millis());
        let length = song.duration.unwrap();
        assert!(is_right(length), "{length:?} of {}", song.title);
        rig.listener.clear();
        rig.play_tracks(vec![Arc::clone(&song)]);
        rig.until_playing(&song.id.0);
        rig.until(|now| now.player.status != Status::Playing);
        let samples = u64::try_from(rig.listener.sound().len()).unwrap();
        let heard = Duration::from_millis(samples / 48);
        assert!(is_right(heard), "{heard:?} of {}", song.title);
    }
}
