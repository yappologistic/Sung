//! The head of an album's page: cover, name, artists, facts and buttons.

use std::sync::Arc;

use sung_model::{ArtistRef, Loadable, PageBody};

use crate::rig::{NARROW, Rig, Screen, WIDE};

/// An album by as many artists, each of them with a page.
fn by(count: usize, screen: Screen) -> Rig {
    let mut rig = Rig::named("album", screen);
    rig.engine.change(|now| {
        let pages = now.pages.iter().map(|(request, page)| {
            let page = match &**page {
                Loadable::Ready(PageBody::Album(album)) => {
                    let mut album = album.clone();
                    let artists = (0..count).map(|n| ArtistRef {
                        name: format!("The Artist With Number {n}").into(),
                        id: Some(format!("artist{n}").into()),
                    });
                    album.artists = artists.collect();
                    Arc::new(Loadable::Ready(PageBody::Album(album)))
                }
                _ => Arc::clone(page),
            };
            (request.clone(), page)
        });
        now.pages = Arc::new(pages.collect());
    });
    rig.wait(0.5);
    rig
}

/// Whatever the window and however many made it, each piece has its own place in the pane and the
/// songs begin under all of them.
#[test]
fn nothing_in_the_head_lies_on_anything_else() {
    for (i, width) in (360_u16..1900).step_by(110).enumerate() {
        let high = [560.0, 720.0, 1000.0][i % 3];
        let screen = Screen::new(f32::from(width), high);
        let mut rig = by([1, 2, 3, 5, 12][i % 5], screen);
        let [left, _, wide, _] = rig.find("main").rect;
        let song = rig.elements().into_iter().find(|el| {
            let key = el.key.as_deref().unwrap_or_default();
            key.starts_with("song ")
        });
        let song = song.unwrap().rect[1];
        let names = rig.elements().into_iter().filter(|el| {
            let key = el.key.as_deref().unwrap_or_default();
            key.starts_with("by ") || key.ends_with(" page")
        });
        let names: Vec<_> = names.map(|el| (el.key, el.rect)).collect();
        assert!(names.len() >= 2, "{names:?}");
        for (i, (key, [x, y, w, h])) in names.iter().enumerate() {
            let place = format!("{key:?} at {x}, {y}, {w} by {h} in {width}");
            assert!(*x >= left && x + w <= left + wide + 0.5, "{place}");
            assert!(y + h <= song, "{place} over the songs at {song}");
            for (other, [a, b, c, d]) in &names[i + 1..] {
                let apart = x + w <= *a || a + c <= *x || y + h <= *b || b + d <= *y;
                assert!(apart, "{place} lies on {other:?}");
            }
        }
    }
}

#[test]
fn the_name_of_an_artist_leads_to_their_page() {
    for screen in [WIDE, NARROW] {
        let mut rig = Rig::named("album", screen);
        rig.click("by 0");
        rig.rest(1.0);
        assert!(!rig.has("by 0") && rig.has("popular"));
    }
}

/// Of a dozen there are the first few, and it says how many are left out.
#[test]
fn of_many_artists_a_few_are_named() {
    let mut rig = by(12, NARROW);
    assert!(rig.has("by 3") && !rig.has("by 4"));
    assert!(rig.says("and 8 more"));
}
