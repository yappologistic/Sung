//! The invented library keeps its promises.

mod usage;

use std::collections::HashSet;

use sung_model::{Loadable, PageBody, PageRequest, Source, Status, View};
use sung_testkit::{State, covers, snapshot, tracks};

#[test]
fn ten_thousand_songs_are_all_different() {
    let ids: HashSet<_> = tracks(10_000).iter().map(|t| t.id.clone()).collect();
    assert_eq!(ids.len(), 10_000);
}

#[test]
fn a_cover_is_a_bitmap_of_the_size_asked_for() {
    for side in [1_u16, 47, 48, 160] {
        let file = covers::bytes(&covers::art(3), side).unwrap();
        let row = (usize::from(side) * 3).next_multiple_of(4);
        assert_eq!(file.len(), 54 + row * usize::from(side), "{side}");
        assert_eq!(&file[..2], b"BM");
        assert_eq!(file[18..22], u32::from(side).to_le_bytes());
    }
}

#[test]
fn designs_differ() {
    let all: HashSet<_> = (0..covers::DESIGNS)
        .map(|n| covers::bytes(&covers::art(n), 32).unwrap())
        .collect();
    assert_eq!(all.len(), covers::DESIGNS);
}

#[test]
fn each_state_shows_what_it_is_named_for() {
    let failed = snapshot(State::Failed);
    assert!(matches!(failed.player.status, Status::Failed(_)));
    let offline = snapshot(State::Offline);
    assert!(matches!(
        offline.page(&PageRequest::Home),
        Some(Loadable::Failed(_))
    ));
    let empty = snapshot(State::Empty);
    assert!(empty.library.ready && empty.library.playlists.is_empty());
    let playing = snapshot(State::Playing);
    let Some(Loadable::Ready(PageBody::Home(shelves))) = playing.page(&PageRequest::Home) else {
        panic!("home is ready");
    };
    assert!(!shelves.is_empty());
    for (state, source) in [
        (State::Cider, Source::AppleMusic),
        (State::Server, Source::Subsonic),
        (State::Files, Source::Local),
    ] {
        let scene = snapshot(state);
        let view = |view| match scene.page(&PageRequest::Browse { source, view }) {
            Some(Loadable::Ready(PageBody::Search(found))) => Some(found.clone()),
            _ => None,
        };
        let mut tiles = vec![view(View::Albums).unwrap().albums[0].id.clone()];
        for view in [View::Genres, View::Folders]
            .map(view)
            .into_iter()
            .flatten()
        {
            tiles.push(view.playlists[1].id.clone());
        }
        for tile in tiles {
            assert_eq!(Source::of(&tile.id), source);
            let page = scene.collection(&tile);
            assert!(matches!(page, Some(Loadable::Ready(_))), "{tile:?} opens");
        }
        assert_eq!(scene.player.track.as_ref().unwrap().source, source);
    }
    let server = snapshot(State::Server);
    assert!(server.likes(&server.player.track.as_ref().unwrap().id));
    let files = snapshot(State::Files);
    assert!(
        files
            .queue
            .items
            .iter()
            .any(|row| files.is_gone(&row.track.id))
    );
    assert!(
        snapshot(State::Ending)
            .ends_in(std::time::Instant::now())
            .is_some()
    );
    assert!(playing.ends_in(std::time::Instant::now()).is_none());
}

#[test]
fn what_moves_is_there_and_repeats() {
    use std::time::Duration;
    let at = |tenths: u64| sung_testkit::bands(Duration::from_millis(tenths * 100));
    assert_eq!(at(7), at(7));
    assert_ne!(at(7), at(8));
    for tenth in 0..200 {
        assert!(at(tenth).iter().all(|band| (0.0..=1.0).contains(band)));
    }
    let (first, second) = (sung_testkit::frame(0), sung_testkit::frame(1));
    let bytes = usize::try_from(first.width * first.height * 4).unwrap();
    assert_eq!(first.pixels.len(), bytes);
    assert_ne!(first.pixels, second.pixels);
    assert_eq!(first.pixels, sung_testkit::frame(48).pixels);

    assert!(snapshot(State::Moving).player.moving.is_there());
    assert!(!snapshot(State::New).settings.welcomed);
    assert!(snapshot(State::Empty).settings.welcomed);
    let dressed = snapshot(State::Dressed).settings;
    let titles = ["New in your library", "Because you played Rill", "Mixes"];
    assert_eq!(dressed.arranged(titles), [(2, true), (0, true), (1, false)]);
}
