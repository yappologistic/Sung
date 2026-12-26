//! How close rows stand, and pages of albums and artists as covers or as rows.

use sung_model::{Command, Layout, Setting};
use sung_theme::metrics;

use crate::rig::{NARROW, Rig, Screen, WIDE};

/// The height of the first row whose key begins so, and how far under it the next one stands.
fn step(rig: &mut Rig, prefix: &str) -> (f32, f32) {
    let mut rows: Vec<[f32; 4]> = rig
        .elements()
        .into_iter()
        .filter(|el| {
            let key = el.key.as_deref().unwrap_or_default();
            key.starts_with(prefix) && el.role == "listitem" && !el.exiting
        })
        .map(|el| el.rect)
        .collect();
    rows.sort_by(|a, b| a[1].total_cmp(&b[1]));
    (rows[0][3], rows[1][1] - rows[0][1])
}

/// The setting "Compact rows", as the engine says it.
pub(crate) fn compact(rig: &mut Rig, on: bool) {
    rig.engine.change(|now| {
        let mut settings = (*now.settings).clone();
        settings.compact = on;
        now.settings = settings.into();
    });
    rig.wait(0.5);
}

/// Every list follows the setting at once, there and back, and leaves no gap between its rows.
#[test]
fn rows_stand_closer_when_asked_to() {
    let tall = [metrics::ROW, metrics::ROW_DENSE];
    let flat = [metrics::ROW_DENSE, metrics::ROW_COMPACT];
    for (scene, screen, prefix, heights) in [
        ("songs", WIDE, "song ", flat),
        ("songs", NARROW, "song ", tall),
        ("playlist", NARROW, "song ", tall),
        ("album", WIDE, "song ", flat),
        ("library", NARROW, "list Playlist", tall),
        ("queue", WIDE, "queue ", tall),
    ] {
        let mut rig = Rig::named(scene, screen);
        for on in [false, true, false] {
            compact(&mut rig, on);
            let high = heights[usize::from(on)];
            assert_eq!(step(&mut rig, prefix), (high, high), "{scene} {on}");
        }
    }
}

/// The menu of a page of covers makes rows of them, and covers again, for that page alone.
#[test]
fn a_page_of_covers_becomes_a_list() {
    let to = |page: &str, grid| {
        let layout = Layout {
            grid,
            ..Layout::default()
        };
        Command::Set(Setting::Layout(page.into(), layout))
    };
    for screen in [WIDE, Screen::new(420.0, 1000.0)] {
        for (tab, page) in [(2, "albums"), (3, "artists")] {
            let mut rig = Rig::named("library", screen);
            rig.click(&format!("library tabs/{tab}"));
            rig.wait(0.8);
            for (grid, asks) in [(true, Some(false)), (false, None)] {
                let rows = rig.keys().iter().any(|key| *key == format!("{page} rows"));
                assert_eq!(rows, !grid, "{page}");
                let more = ["library more", "list more"];
                let more = more.into_iter().find(|name| rig.has(name)).unwrap();
                rig.click(more);
                rig.wait(0.5);
                assert!(rig.says(if grid {
                    "Show as list"
                } else {
                    "Show as covers"
                }));
                rig.asked();
                rig.click("menu layout");
                rig.wait(0.1);
                let asked = rig.asked();
                assert_eq!(asked, [to(page, asks)]);
                rig.engine.change(|now| {
                    let mut settings = (*now.settings).clone();
                    for command in asked {
                        if let Command::Set(setting) = command {
                            settings.apply(setting);
                        }
                    }
                    now.settings = settings.into();
                });
                rig.wait(0.8);
            }
        }
        let mut rig = Rig::named("albums-rows", screen);
        assert_eq!(step(&mut rig, "albums "), (metrics::ROW, metrics::ROW));
        rig.click("albums Album");
        rig.wait(0.8);
        assert!(
            rig.keys().iter().any(|key| key.starts_with("song ")),
            "opened"
        );
    }
}
