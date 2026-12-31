//! The sections of Settings beside the page, where the window has room for them: which one is being
//! read, and a press away each.

use std::cell::Cell;

use rune::{El, Tx, col, el, icon, row};
use sung_assets::{
    DESKTOP, Glyph, HARD_DRIVE, HOME_OUTLINE, LIBRARY_OUTLINE, LYRICS, PALETTE, SOURCES, VOLUME,
};
use sung_language::{mark, tr};
use sung_theme::{metrics, motion, shape, space, state, type_scale};
use sung_ui::{line, ring, side_marker};

use crate::App;
use crate::parts::{bottom, page_key};
use crate::tops;

/// The sections in the order of the page.
pub(crate) const ALL: [(&str, &Glyph); 8] = [
    (mark!("Appearance"), &PALETTE),
    (mark!("Home"), &HOME_OUTLINE),
    (mark!("Playback"), &VOLUME),
    (mark!("Lyrics"), &LYRICS),
    (mark!("Sources"), &SOURCES),
    (mark!("Library"), &LIBRARY_OUTLINE),
    (mark!("Desktop"), &DESKTOP),
    (mark!("Storage"), &HARD_DRIVE),
];

/// Where the sections are on screen, and which one is being read.
#[derive(Debug, Default)]
pub(crate) struct Sections {
    tops: [Cell<f32>; ALL.len()],
    now: usize,
}

/// Points under the controls within which a section counts as begun.
const BEGUN: f32 = 96.0;

/// Whether there is room for them beside the page, and for the last of them over the player.
#[expect(clippy::cast_precision_loss, reason = "a handful")]
pub(crate) fn beside(app: &App) -> bool {
    let layout = app.layout.get();
    let high = layout.height - 2.0 * layout.gutter - tops::high(app) - layout.floating();
    layout.main.width >= metrics::SECTIONS_BESIDE
        && high >= space::S + metrics::TARGET * ALL.len() as f32
}

/// How far the page itself begins from the left of its pane.
pub(crate) fn room(app: &App) -> f32 {
    if beside(app) {
        app.layout.get().class.margin() + metrics::SECTIONS
    } else {
        0.0
    }
}

/// The list of them. While something is looked for there are no sections, only what was found.
pub(crate) fn list(app: &App) -> Option<El> {
    if !beside(app) || app.seeking.is_some() {
        return None;
    }
    let t = &app.theme();
    let now = app.sections.now.min(ALL.len() - 1);
    #[expect(clippy::cast_precision_loss, reason = "a handful")]
    let marked = metrics::TARGET * now as f32;
    let lines = ALL.into_iter().enumerate().map(|(i, (name, glyph))| {
        let on = i == now;
        let ink = if on {
            t.on_secondary_container
        } else {
            t.on_surface_variant
        };
        let face = row()
            .key(format!("section {name}"))
            .w_full()
            .h(metrics::TARGET)
            .px(space::L)
            .gap(space::M)
            .center_y()
            .radius(shape::full(metrics::TARGET))
            .role("tab")
            .label(tr(name))
            .a11y_selected(on)
            .focus_selected(on)
            .focusable(true)
            .hover_fill(state::hover(ink))
            .press_fill(state::press(ink))
            .child(icon(glyph.at(metrics::GLYPH_SMALL), metrics::GLYPH_SMALL).color(ink))
            .child(
                line(tr(name), type_scale::LABEL_LARGE, ink)
                    .key(format!("section {name}/beside"))
                    .grow(1.0)
                    .min_w(0.0),
            )
            .on_press(move |app: &mut App, tx: &mut Tx| app.go_to_section(i, tx));
        ring(t, face)
    });
    let list = col()
        .w_full()
        .role("navigation")
        .label(tr!("Sections"))
        .focus_group()
        .child(side_marker(t, marked, [metrics::SECTIONS, metrics::TARGET]))
        .children(lines);
    Some(
        el().key("sections")
            .absolute(
                app.layout.get().class.margin() - space::M,
                tops::high(app) + space::S,
            )
            .w(metrics::SECTIONS)
            .child(list)
            .transition(motion::through()),
    )
}

/// Follows where section `title` is. The last one gets enough room under it that it can be scrolled
/// to the top like the others.
pub(crate) fn followed(app: &App, title: &str, section: El) -> El {
    let Some(i) = ALL.iter().position(|(name, _)| *name == title) else {
        return section;
    };
    if !beside(app) || app.seeking.is_some() {
        return section;
    }
    let layout = app.layout.get();
    let page = layout.height - 2.0 * layout.gutter;
    let section = if i + 1 == ALL.len() {
        section.min_h(page - tops::high(app) - space::S - bottom(app))
    } else {
        section
    };
    section.on_layout_tx(move |app: &mut App, [_, y, _, _]: [f32; 4], tx: &mut Tx| {
        if app.read_section(i, y) {
            tx.animated();
        } else {
            tx.live_only();
        }
    })
}

impl App {
    /// Notes where section `i` begins. Returns whether another one is being read now.
    fn read_section(&mut self, i: usize, y: f32) -> bool {
        if let Some(top) = self.sections.tops.get(i) {
            top.set(y);
        }
        let line = self.layout.get().gutter + tops::high(self) + BEGUN;
        let begun = |top: &Cell<f32>| top.get() <= line;
        let now = self.sections.tops.iter().rposition(begun).unwrap_or(0);
        std::mem::replace(&mut self.sections.now, now) != now
    }

    /// Scrolls to section `i`.
    fn go_to_section(&mut self, i: usize, tx: &mut Tx) {
        let Some(top) = self.sections.tops.get(i).map(Cell::get) else {
            return;
        };
        let scrolled = self.nav.visit().map_or(0.0, |visit| visit.offset);
        let line = self.layout.get().gutter + tops::high(self) + space::S;
        let to = (scrolled + top - line).max(0.0);
        tx.scroll_to(page_key(self.nav.number()), 0.0, to);
    }
}
