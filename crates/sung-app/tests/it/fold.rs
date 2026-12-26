//! The player bar at every width it can have.

use sung_app::fold::{FIXED, Part, SEEK_GAP, fold};

/// Every width in points, from the narrowest window's bar with a folded navigation up.
fn widths() -> impl Iterator<Item = f32> {
    (264_u16..=1920).map(f32::from)
}

fn seek_width(seek: f32) -> f32 {
    if seek > 0.0 {
        SEEK_GAP + seek + 2.0 * 40.0
    } else {
        0.0
    }
}

#[test]
fn the_controls_and_the_title_fill_the_bar_exactly() {
    for width in widths().filter(|width| *width >= 312.0) {
        let fold = fold(width);
        let buttons = fold
            .parts()
            .iter()
            .filter(|part| **part != Part::Seek)
            .count();
        let buttons = f32::from(u8::try_from(buttons).unwrap()) * 48.0;
        let taken = FIXED + buttons + seek_width(fold.seek) + fold.title;
        assert!((taken - width).abs() < 0.01, "{width}: {taken}, {fold:?}");
    }
}

#[test]
fn nothing_leaves_as_the_bar_grows() {
    let mut before = fold(264.0);
    for width in widths() {
        let now = fold(width);
        assert!(
            before.parts().iter().all(|part| now.has(*part)),
            "{width}: {before:?} became {now:?}"
        );
        before = now;
    }
}

#[test]
fn the_title_keeps_room_to_be_read() {
    for width in widths().filter(|width| *width >= 312.0) {
        let fold = fold(width);
        assert!(fold.title >= 112.0, "{width}: {fold:?}");
        assert_eq!(fold.seek > 0.0, fold.has(Part::Seek), "{width}");
    }
}

#[test]
fn each_control_joins_where_the_drawings_say() {
    let joins = [
        (Part::Next, 312.0),
        (Part::Previous, 360.0),
        (Part::Seek, 596.0),
        (Part::Queue, 644.0),
        (Part::Volume, 692.0),
        (Part::Lyrics, 740.0),
        (Part::Like, 788.0),
        (Part::Shuffle, 836.0),
        (Part::Repeat, 884.0),
    ];
    for (part, at) in joins {
        assert!(!fold(at - 1.0).has(part), "{part:?} is there before {at}");
        assert!(fold(at).has(part), "{part:?} is not there at {at}");
    }
}
