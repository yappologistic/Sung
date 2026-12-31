//! Light, dark or what the desktop says, each as a small picture of the window.

use rune::{Color, El, col, el, row, text};
use sung_language::{mark, tr};
use sung_model::{Appearance, Command, Setting};
use sung_theme::{Theme, metrics, metrics::sketch, motion, shape, space, state, type_scale};
use sung_ui::{ring_on, weighed};

use crate::App;
use crate::settings::{Entry, entry_over};

const THEMES: [(Appearance, &str); 3] = [
    (Appearance::System, mark!("System")),
    (Appearance::Light, mark!("Light")),
    (Appearance::Dark, mark!("Dark")),
];

/// The row in Settings and in the first steps, `room` wide.
pub(crate) fn row_of(app: &App, room: f32) -> Entry {
    let t = &app.theme();
    let now = app.now.settings.appearance;
    let between = 2.0 * space::M;
    let wide = ((room - 2.0 * space::L - between) / 3.0).min(metrics::THEME_CARD.0);
    let cards = THEMES.into_iter().enumerate().map(|(i, (theme, name))| {
        let on = theme == now;
        let key = format!("set Theme/{i}");
        let picture = match theme {
            Appearance::Light => window(app, false),
            Appearance::Dark => window(app, true),
            // Half of each, which is what following somebody else comes to.
            Appearance::System => el().w_full().h_full().child(window(app, false)).child(
                // The right half, and in it the picture as wide as the whole.
                el().absolute(wide * 0.5, 0.0)
                    .w(wide * 0.5)
                    .h_full()
                    .clip_x()
                    .child(
                        el().absolute(-wide * 0.5, 0.0)
                            .w(wide)
                            .h_full()
                            .child(window(app, true)),
                    ),
            ),
        };
        let edge = if on { t.primary } else { t.outline_variant };
        let line = if on {
            metrics::CARD_CHOSEN
        } else {
            metrics::HAIRLINE
        };
        let face = el()
            .w_full()
            .h(metrics::THEME_CARD.1)
            .radius(shape::MEDIUM)
            .clip_rounded(shape::MEDIUM)
            .child(picture)
            .child(
                el().absolute(0.0, 0.0)
                    .w_full()
                    .h_full()
                    .radius(shape::MEDIUM)
                    .motion(motion::FAST_EFFECTS)
                    .border(line, edge)
                    .group_fill(state::hover(t.on_surface))
                    .group_press()
                    .press_fill(state::press(t.on_surface)),
            );
        let ink = if on {
            t.on_surface
        } else {
            t.on_surface_variant
        };
        col()
            .key(key.clone())
            .w(wide)
            .gap(space::S)
            .items_center()
            .role("radio")
            .label(tr(name))
            .checked(on)
            .focusable(true)
            .focus_selected(on)
            .no_focus_ring()
            .hover_group()
            .press_group()
            .child(
                el().w_full()
                    .child(face)
                    .child(ring_on(t, &key, shape::MEDIUM)),
            )
            .child(
                text(tr(name))
                    .font(weighed(type_scale::LABEL_LARGE))
                    .color(ink),
            )
            .on_press(move |app: &mut App| {
                app.send(Command::Set(Setting::Appearance(theme)));
            })
    });
    let cards = row()
        .key("set Theme")
        .w_full()
        .pt(space::XS)
        .gap(space::M)
        .role("radiogroup")
        .label(tr!("Theme"))
        .focus_group()
        .children(cards);
    entry_over(t, mark!("Theme"), None, cards).with(&THEMES.map(|(_, name)| tr(name)))
}

/// The window in small: the rail, a page of covers and the player over it.
fn window(app: &App, dark: bool) -> El {
    let now = app.theme();
    let t = if dark == now.dark {
        now
    } else {
        Theme::neutral(dark, now.high_contrast)
    };
    let round = |size: [f32; 2], ink: Color| {
        let [wide, high] = size;
        el().size(wide, high).radius(shape::full(high)).fill(ink)
    };
    let place = |on: bool| {
        round(
            sketch::PLACE,
            if on { t.on_surface } else { t.outline_variant },
        )
    };
    let covers = |shade: Color| {
        let cover = move |_| {
            let cover = el().grow(1.0).h(sketch::COVER);
            cover.radius(sketch::COVER_RADIUS).fill(shade)
        };
        row().w_full().gap(space::XS).children((0..4).map(cover))
    };
    let page = col()
        .grow(1.0)
        .h_full()
        .padding(space::S)
        .gap(space::XS)
        .radius(shape::SMALL)
        .fill(t.surface)
        .child(round(sketch::TITLE, t.on_surface))
        .child(covers(t.surface_container_highest))
        .child(covers(t.surface_container_high));
    let left = space::XS + sketch::RAIL + space::S;
    let player = row()
        .pin(Some(left), None, Some(space::S), Some(space::S))
        .h(sketch::PLAYER)
        .px(space::XS)
        .center_y()
        .radius(shape::full(sketch::PLAYER))
        .fill(t.surface_container)
        .border(metrics::HAIRLINE, t.outline_variant)
        .child(round([space::S; 2], t.outline_variant))
        .child(el().grow(1.0))
        .child(round([space::S; 2], t.primary))
        .child(el().grow(1.0))
        .child(round(sketch::SEEK, t.outline_variant));
    row()
        .w_full()
        .h_full()
        .padding(space::XS)
        .gap(space::XS)
        .fill(t.canvas)
        .a11y_hidden()
        .child(
            col()
                .w(sketch::RAIL)
                .pt(space::S)
                .gap(space::S)
                .items_center()
                .children([true, false, false].map(place)),
        )
        .child(page)
        .child(player)
}
