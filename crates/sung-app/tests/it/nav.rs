//! The ways back.

use sung_app::nav::{Destination, Nav, Origin, Page, Way};
use sung_model::{CollectionId, CollectionKind};

fn album(n: usize) -> Page {
    Page::Collection(CollectionId {
        kind: CollectionKind::Album,
        id: n.to_string().into(),
    })
}

#[test]
fn back_returns_to_where_the_page_was_left() {
    let mut nav = Nav::default();
    nav.scrolled(340.0);
    nav.open(
        album(1),
        Way {
            focus: Some("tile 1".to_owned()),
            ..Way::default()
        },
    );
    assert_eq!(*nav.page(), album(1));
    let visit = nav.back(false).unwrap();
    assert_eq!(visit.page, Page::Root(Destination::Home));
    assert!((visit.offset - 340.0).abs() < f32::EPSILON);
    assert_eq!(visit.focus.as_deref(), Some("tile 1"));
    assert_eq!(nav.back(false), None);
}

#[test]
fn each_destination_keeps_its_own_way() {
    let mut nav = Nav::default();
    nav.open(album(1), Way::default());
    nav.go(Destination::Library, false);
    assert_eq!(*nav.page(), Page::Root(Destination::Library));
    nav.open(album(2), Way::default());
    nav.go(Destination::Home, false);
    assert_eq!(*nav.page(), album(1));
    // Going to where one is leads to its first page, and then nowhere.
    assert!(nav.go(Destination::Home, false).1);
    assert_eq!(*nav.page(), Page::Root(Destination::Home));
    assert!(!nav.go(Destination::Home, false).1);
}

#[test]
fn the_same_page_is_not_opened_twice_in_a_row() {
    let mut nav = Nav::default();
    nav.open(album(1), Way::default());
    nav.open(album(1), Way::default());
    nav.back(false);
    assert_eq!(*nav.page(), Page::Root(Destination::Home));
}

#[test]
fn settings_are_not_what_is_found_on_coming_back() {
    let mut nav = Nav::default();
    nav.open(album(1), Way::default());
    nav.open(Page::Settings, Way::default());
    nav.go(Destination::Library, false);
    nav.go(Destination::Home, false);
    assert_eq!(*nav.page(), album(1));
}

#[test]
fn a_long_way_forgets_its_beginning_but_not_the_root() {
    let mut nav = Nav::default();
    for n in 0..500 {
        nav.open(album(n), Way::default());
    }
    // The other destinations have only their roots.
    assert!(nav.pages().count() < 32 + Destination::ALL.len());
    let mut last = nav.page().clone();
    while let Some(visit) = nav.back(false) {
        last = visit.page;
    }
    assert_eq!(last, Page::Root(Destination::Home));
}

fn from_a_cover() -> Way {
    Way {
        cover: Some(Origin {
            key: "tile".to_owned(),
            name: "cover".to_owned(),
            foot: 0.0,
            size: 56.0,
            pane: [0.0; 3],
        }),
        ..Way::default()
    }
}

#[test]
fn a_page_a_cover_flew_to_stands_where_the_one_before_it_does() {
    let mut nav = Nav::default();
    nav.open(album(1), from_a_cover());
    assert_eq!(nav.place(), 0);
    nav.open(album(2), Way::default());
    assert_eq!(nav.place(), 1);
    nav.back(false);
    assert_eq!(nav.place(), 0);
    nav.back(true);
    assert_eq!(nav.place(), 0);
}

/// Without a tile to fly home to, going back slides like going back from any page. So does every
/// step after it.
#[test]
fn going_back_always_has_a_direction_unless_the_cover_flies() {
    let mut nav = Nav::default();
    nav.open(album(1), Way::default());
    nav.open(album(2), from_a_cover());
    nav.open(album(3), from_a_cover());
    let mut place = nav.place();
    while nav.back(false).is_some() {
        assert!(nav.place() < place);
        place = nav.place();
    }
    nav.open(album(1), from_a_cover());
    nav.open(album(2), from_a_cover());
    let place = nav.place();
    assert!(nav.go(Destination::Home, false).1);
    assert!(nav.place() < place);
}

#[test]
fn a_row_of_covers_is_remembered_by_the_visit_that_was_left() {
    let mut nav = Nav::default();
    let left = nav.number();
    nav.open(album(1), Way::default());
    nav.strip_at(left, "strip".to_owned(), 320.0);
    let visit = nav.back(false).unwrap();
    assert_eq!(visit.strip, Some(("strip".to_owned(), 320.0)));
}
