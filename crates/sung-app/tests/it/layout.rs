//! The window's parts at every width, with everything that can be open.

use sung_app::layout::{Layout, Open, Span};

fn every(mut check: impl FnMut(&Layout, Open)) {
    let yes = [false, true];
    for width in 360_u16..=1920 {
        for height in [480.0, 640.0, 800.0] {
            for bits in 0_u8..128 {
                let on = |bit: u8| yes[usize::from(bits >> bit & 1)];
                for rail in [None, Some(false), Some(true)] {
                    let open = Open {
                        list: on(0),
                        side: on(1),
                        player: on(2),
                        // Any width between the bounds, and some beyond them.
                        side_width: [0, 320 + width % 321, 1000, 300][usize::from(bits >> 5)],
                        folded: on(3),
                        full: on(4),
                        rail,
                    };
                    check(&Layout::new(f32::from(width), height, open), open);
                }
            }
        }
    }
}

#[test]
fn panes_stand_beside_one_another_inside_the_window() {
    every(|layout, open| {
        let mut end = layout.rail;
        let panes = [layout.list, Some(layout.main), layout.side];
        for (n, pane) in panes.into_iter().flatten().enumerate() {
            let gap = if n == 0 { 0.0 } else { 8.0 };
            assert!((pane.x - end - gap).abs() < 0.01, "{layout:?} {open:?}");
            // Who makes the pane at the side narrower wants that. The others keep their least.
            let is_side = layout.side == Some(pane);
            let least = if is_side && open.side_width != 0 {
                320.0
            } else {
                352.0
            };
            assert!(pane.width >= least - 0.01, "{layout:?} {open:?}");
            end = pane.end();
        }
        assert!(
            (end + layout.gutter - layout.width).abs() < 0.01,
            "{layout:?} {open:?}"
        );
    });
}

/// How wide the pane at the side was made is taken from the main pane alone.
#[test]
fn no_pane_goes_because_the_side_is_wider() {
    every(|layout, open| {
        let usual = Open {
            side_width: 0,
            ..open
        };
        let usual = Layout::new(layout.width, layout.height, usual);
        let same = usual.rail.to_bits() == layout.rail.to_bits();
        assert!(same && usual.list == layout.list, "{layout:?} {open:?}");
        if let Some(side) = layout.side {
            let [least, most] = layout.side_room;
            assert!((least..=most).contains(&side.width), "{layout:?} {open:?}");
        }
    });
}

#[test]
fn what_floats_does_not_touch() {
    every(|layout, open| {
        let inside = |span: Span| span.x >= 8.0 && span.end() <= layout.width - 8.0;
        if let Some(bar) = layout.bar {
            assert!(inside(bar) && bar.width <= 1120.0, "{layout:?} {open:?}");
            if !open.full {
                let main = layout.main;
                assert!(
                    bar.x >= main.x && bar.end() <= main.end(),
                    "{layout:?} {open:?}"
                );
            }
        }
        if let Some(nav) = layout.nav {
            assert!(inside(nav), "{layout:?} {open:?}");
        }
        if let (Some(bar), Some(nav)) = (layout.bar, layout.nav) {
            let beside = bar.x >= nav.end() + 8.0;
            let above = layout.bar_bottom >= 64.0 + 2.0 * 8.0;
            assert!(beside || above, "{layout:?} {open:?}");
        }
    });
}

#[test]
fn a_page_ends_at_the_same_place_folded_or_not() {
    for width in 360_u16..600 {
        let at = |folded| {
            let open = Open {
                player: true,
                folded,
                ..Open::default()
            };
            Layout::new(f32::from(width), 800.0, open).clear()
        };
        assert!((at(true) - at(false)).abs() < f32::EPSILON);
    }
}

#[test]
fn a_low_window_begins_folded() {
    let open = Open {
        player: true,
        ..Open::default()
    };
    assert!(Layout::new(420.0, 600.0, open).folded);
    assert!(!Layout::new(420.0, 700.0, open).folded);
    // Without a song there is nothing to stand beside.
    assert!(!Layout::new(420.0, 600.0, Open::default()).folded);
}
