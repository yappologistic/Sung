//! What is drawn beside the music.

use std::fs;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sung_model::{Art, BANDS, Command, Frame, Moving, MovingChoice, Setting, Track};

use crate::rig::{PATIENCE, Rig, texts, track};
use crate::server::film;

fn strongest(rig: &Rig) -> f32 {
    rig.engine().bands().into_iter().fold(0.0, f32::max)
}

/// Looks as often as a window that draws them.
fn watch(rig: &Rig, wanted: impl Fn(f32) -> bool) {
    let begin = Instant::now();
    while !wanted(strongest(rig)) {
        assert!(begin.elapsed() < PATIENCE);
        rig.pass(Duration::from_millis(16));
    }
}

#[test]
fn the_sound_is_seen_while_it_plays() {
    let mut rig = Rig::new();
    rig.listener.set_speed(1);
    assert_eq!(rig.engine().bands(), [0.0; BANDS]);
    rig.play(&["long-1"]);
    rig.until_playing("long-1");
    watch(&rig, |level| level > 0.2);
    // The volume is for the ears.
    rig.send(Command::Volume(0.05));
    rig.until(|now| now.player.volume < 0.1);
    rig.pass(Duration::from_millis(300));
    watch(&rig, |level| level > 0.2);
    rig.send(Command::Pause);
    watch(&rig, |level| level == 0.0);
    assert_eq!(rig.engine().bands(), [0.0; BANDS]);
}

/// Looks at the cover until it shows something, as an open page does.
#[track_caller]
fn look(rig: &Rig) -> Frame {
    let begin = Instant::now();
    loop {
        if let Some(frame) = rig.engine().frame() {
            return frame;
        }
        assert!(begin.elapsed() < PATIENCE, "{:?}", rig.now().player.moving);
        rig.pass(Duration::from_millis(16));
    }
}

/// A song with a picture out of its video.
fn scene(id: &str) -> Arc<Track> {
    let art = format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg");
    Arc::new(Track {
        art: Some(Art(art.into())),
        ..(*track(id)).clone()
    })
}

#[test]
fn the_film_of_an_album_is_fetched_when_somebody_looks_and_kept() {
    // Made before it is asked for: a slow answer would be asked for again.
    film();
    let mut rig = Rig::new();
    rig.play(&["film-1", "long-1"]);
    let now = rig.until_playing("film-1");
    // It is short, and there is time to look while it waits.
    rig.send(Command::Pause);
    assert_eq!(now.player.moving, Moving::Looking);
    rig.pass(Duration::from_millis(300));
    assert_eq!(rig.shopping(), [""; 0], "nobody has looked");
    let one = look(&rig);
    assert_eq!(
        (one.width, one.height, one.pixels.len()),
        (128, 128, 128 * 128 * 4)
    );
    rig.until(|now| now.player.moving == Moving::Online);
    let begin = Instant::now();
    while look(&rig).number == one.number {
        assert!(begin.elapsed() < PATIENCE);
    }
    let asked = rig.shopping();
    assert_eq!(asked.len(), 5, "{asked:?}");
    // The next song has none, and the picture of this one is not shown for it.
    rig.send(Command::Next);
    rig.until(|now| {
        now.player
            .track
            .as_ref()
            .is_some_and(|track| &*track.id.0 == "long-1")
    });
    assert!(rig.engine().frame().is_none());
    rig.until(|now| now.player.moving == Moving::None);
    // It was not found by its name, nor its album.
    assert_eq!(rig.shopping().len(), 7);
    // It is there at once the next time, and nobody is asked for it.
    rig.close();
    rig.open();
    rig.play(&["film-1"]);
    rig.send(Command::Pause);
    rig.until(|now| now.player.moving == Moving::Online);
    look(&rig);
    // That there is none is remembered as well.
    rig.play(&["long-1"]);
    rig.until_playing("long-1");
    assert!(rig.engine().frame().is_none());
    rig.pass(Duration::from_millis(200));
    assert_eq!(rig.now().player.moving, Moving::None);
    assert_eq!(rig.shopping().len(), 7);
}

#[test]
fn covers_move_only_if_they_may() {
    let mut rig = Rig::new();
    rig.send(Command::Set(Setting::MovingCovers(false)));
    rig.play(&["film-1"]);
    rig.until_playing("film-1");
    rig.send(Command::Pause);
    for _ in 0..20 {
        assert!(rig.engine().frame().is_none());
        rig.pass(Duration::from_millis(16));
    }
    assert_eq!(rig.now().player.moving, Moving::None);
    assert_eq!(rig.shopping(), [""; 0]);
    // Allowed now, for the song that plays already.
    rig.send(Command::Set(Setting::MovingCovers(true)));
    rig.until(|now| now.player.moving == Moving::Looking);
    look(&rig);
    rig.send(Command::Set(Setting::MovingCovers(false)));
    rig.until(|now| now.player.moving == Moving::None);
    assert!(rig.engine().frame().is_none());
}

#[test]
fn a_person_chooses_what_moves_a_cover() {
    let mut rig = Rig::new();
    let own = rig.home.join("own film");
    fs::write(&own, film()).unwrap();
    let song = track("other-1");
    let choose = |rig: &Rig, choice| rig.send(Command::MoveCover(Arc::clone(&song), choice));
    rig.play(&["other-1"]);
    rig.until_playing("other-1");
    rig.send(Command::Pause);
    choose(&rig, MovingChoice::File(own.clone()));
    rig.until(|now| now.player.moving == Moving::Chosen);
    look(&rig);
    // One that does not move changes nothing, and it is said why.
    let page = rig.home.join("page.gif");
    fs::write(&page, "<html>").unwrap();
    choose(&rig, MovingChoice::File(page));
    let now = rig.until(|now| !now.notices.is_empty());
    assert!(
        texts(&now)[0].contains("GIF, WebP, MP4 and WebM"),
        "{:?}",
        texts(&now)
    );
    assert_eq!(now.player.moving, Moving::Chosen);
    choose(&rig, MovingChoice::Still);
    rig.until(|now| now.player.moving == Moving::Declined);
    assert!(rig.engine().frame().is_none());
    choose(&rig, MovingChoice::File(own.clone()));
    rig.until(|now| now.player.moving == Moving::Chosen);
    // It is remembered, and so is that the file is gone.
    rig.close();
    fs::remove_file(&own).unwrap();
    rig.open();
    rig.until(|now| now.player.moving == Moving::Broken);
    assert!(rig.engine().frame().is_none());
    choose(&rig, MovingChoice::Found);
    rig.until(|now| now.player.moving == Moving::Looking);
}

#[test]
fn a_picture_out_of_a_video_gives_way_to_the_cover_of_the_album() {
    let mut rig = Rig::new();
    rig.play_tracks(vec![scene("scene-1"), scene("long-1"), track("scene-2")]);
    let is_cover = |art: Option<&Art>, name: &str| {
        art.is_some_and(|art| art.0.contains("mzstatic.com") && art.0.contains(name))
    };
    let of = |track: &Option<Arc<Track>>| track.as_ref().and_then(|track| track.art.clone());
    let now = rig.until(|now| is_cover(of(&now.player.track).as_ref(), "scene-1"));
    // Its row in the queue has it as well, and nobody looked for a film.
    assert!(is_cover(now.queue.items[0].track.art.as_ref(), "scene-1"));
    assert_eq!(rig.shopping().len(), 1);
    // A song the shop does not have keeps what it has.
    rig.until_playing("long-1");
    let begin = Instant::now();
    while rig.shopping().len() < 3 {
        assert!(begin.elapsed() < PATIENCE);
        rig.pass(Duration::from_millis(10));
    }
    rig.pass(Duration::from_millis(200));
    assert_eq!(of(&rig.now().player.track), scene("long-1").art);
    // Known the next time without a question.
    rig.play_tracks(vec![scene("scene-1")]);
    rig.until(|now| is_cover(of(&now.player.track).as_ref(), "scene-1"));
    assert_eq!(rig.shopping().len(), 3);
    // Without the setting the song stays as it is.
    rig.send(Command::Set(Setting::AlbumCovers(false)));
    rig.play_tracks(vec![scene("scene-2")]);
    rig.until_playing("scene-2");
    rig.pass(Duration::from_millis(200));
    assert_eq!(of(&rig.now().player.track), scene("scene-2").art);
    assert_eq!(rig.shopping().len(), 3);
    // A song that is only there from the last time is not asked about before it plays.
    rig.close();
    rig.open();
    rig.send(Command::Set(Setting::AlbumCovers(true)));
    rig.until(|now| now.settings.album_covers);
    rig.pass(Duration::from_millis(300));
    assert_eq!(rig.shopping().len(), 3);
    rig.send(Command::Resume);
    rig.until(|now| is_cover(of(&now.player.track).as_ref(), "scene-2"));
}

/// A person edits the file while the window is open. What is broken is told, and what was right
/// before stays.
#[test]
fn the_colours_a_person_writes_down_are_followed() {
    let mut rig = Rig::new();
    let file = rig.paths().config.join("colours.toml");
    assert_eq!(rig.now().own_colours, None);
    let accent = |now: &sung_model::Snapshot| now.own_colours.and_then(|own| own.dark.accent);
    fs::write(&file, "[dark]\naccent = \"#e0a458\"\n").unwrap();
    rig.until(|now| accent(now) == Some(0x00e0_a458));
    assert!(rig.now().notices.is_empty());
    fs::write(&file, "[dark]\naccent = \"#e0a4\"\n").unwrap();
    rig.until(|now| {
        now.notices
            .iter()
            .any(|notice| notice.text.contains("line 2"))
    });
    assert_eq!(accent(&rig.now()), Some(0x00e0_a458));
    fs::remove_file(&file).unwrap();
    rig.until(|now| now.own_colours.is_none());
}

#[cfg(target_os = "linux")]
#[test]
fn the_colour_of_the_desktop_is_followed() {
    let mut rig = Rig::new();
    rig.close();
    let data = rig.paths().data;
    let folder = data.with_file_name("color-schemes");
    let file = folder.join("noctalia.colors");
    let write = |colour: &str| {
        // As Noctalia does it: beside, then over the old one.
        let text = format!("[Colors:Button]\nForegroundActive={colour}\n");
        fs::write(folder.join("new"), text).unwrap();
        fs::rename(folder.join("new"), &file).unwrap();
    };
    // Without the desktop there is none, and it may be put in while the app runs.
    let _ = fs::remove_dir_all(&folder);
    rig.open();
    assert_eq!(rig.now().desktop_colour, None);
    fs::create_dir(&folder).unwrap();
    write("255,180,0");
    rig.until(|now| now.desktop_colour == Some(0x00ff_b400));
    // Half a file changes nothing, the next whole one does.
    fs::write(&file, "[Colors:Button]\nForegroundActive=1,").unwrap();
    rig.pass(Duration::from_millis(300));
    assert_eq!(rig.now().desktop_colour, Some(0x00ff_b400));
    write("1,2,3");
    rig.until(|now| now.desktop_colour == Some(0x0001_0203));
    // It is there from the first snapshot on.
    rig.close();
    rig.open();
    assert_eq!(rig.now().desktop_colour, Some(0x0001_0203));
    fs::remove_file(&file).unwrap();
    rig.until(|now| now.desktop_colour.is_none());
}
