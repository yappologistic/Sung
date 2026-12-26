//! The songs of an album that has more than one disc.

use std::sync::Arc;

use rune::Key;

use crate::rig::{NARROW, Rig, Screen};

/// As high as the whole album.
const HIGH: Screen = Screen::new(1200.0, 1600.0);

/// An album at which nothing plays: the song that does shows bars in place of its number.
fn album(name: &str, screen: Screen) -> Rig {
    let mut rig = Rig::named(name, screen);
    rig.engine
        .change(|now| Arc::make_mut(&mut now.player).track = None);
    rig.wait(0.5);
    rig
}

/// What is written in the list, from the top: headings as they are, and the numbers of the songs.
fn written(rig: &mut Rig) -> Vec<String> {
    let all = rig.elements();
    let is_number = |text: &str| text.parse::<u32>().is_ok();
    let mut found: Vec<(f32, String)> = all
        .into_iter()
        .filter(|el| el.opacity > 0.5 && el.path.split('/').any(|part| part == "songs"))
        .filter_map(|el| Some((el.rect[1], el.text?)))
        .filter(|(_, text)| text.starts_with("Disc ") || is_number(text))
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, text)| text).collect()
}

#[test]
fn every_disc_has_a_heading_and_counts_from_one() {
    let mut rig = album("server-album", HIGH);
    let mut expected = Vec::new();
    for (disc, songs) in [(1, 5), (2, 6), (3, 3)] {
        expected.push(format!("Disc {disc}"));
        expected.extend((1..=songs).map(|n| n.to_string()));
    }
    assert_eq!(written(&mut rig), expected);
}

#[test]
fn an_album_of_one_disc_has_none() {
    let mut rig = album("album", HIGH);
    let expected: Vec<String> = (1..=14).map(|n| n.to_string()).collect();
    assert_eq!(written(&mut rig), expected);
}

/// The headings are no songs: the keyboard goes past them, and a press plays the song it is on.
#[test]
fn the_rows_under_a_heading_are_the_right_songs() {
    let mut rig = Rig::named("server-album", NARROW);
    let songs = rig.engine.now().clone();
    let songs = songs.pages.values().find_map(|page| match &**page {
        sung_model::Loadable::Ready(sung_model::PageBody::Album(album))
            if !album.discs.is_empty() =>
        {
            Some(album.tracks.clone())
        }
        _ => None,
    });
    let songs = songs.unwrap();
    rig.hold(&format!("song {}", songs[0].id.0));
    for song in &songs[1..] {
        rig.key(Key::Down);
        rig.wait(0.3);
        assert_eq!(rig.focus(), Some(format!("song {}", song.id.0)));
        let row = rig.find(&format!("song {}", song.id.0));
        assert!(row.visible[3] > 40.0, "{} is out of sight", song.title);
    }
}
