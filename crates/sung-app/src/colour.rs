//! Where the colour of buttons and bars comes from.

use rune::{Color, El, col, icon, row};
use sung_assets::{DISC, MINI};
use sung_model::{Colour, Command, Setting};
use sung_theme::hct::Rgb;
use sung_theme::{ACCENTS, Theme, metrics, shape, space, type_scale};
use sung_ui::{paragraph, swatch};

use crate::App;
use crate::parts::picture;
use crate::settings::{Entry, row_key};

/// The colour in effect, if there is one, and whether the person chose it. `cover` is that of the
/// song that is on.
pub(crate) fn source(app: &App, cover: Option<Rgb>) -> Option<(Rgb, bool)> {
    match app.now.settings.colour {
        Colour::Plain => None,
        Colour::Cover => cover.map(|cover| (cover, false)),
        Colour::Own(rgb) => Some((Rgb::from_u32(rgb), true)),
        Colour::Desktop => app.now.desktop_colour.map(|rgb| (Rgb::from_u32(rgb), true)),
    }
}

/// What a choice is called.
fn name(colour: Colour) -> &'static str {
    match colour {
        Colour::Plain => "None",
        Colour::Cover => "From the cover, for play and the seek bar",
        Colour::Desktop => "From the desktop",
        Colour::Own(rgb) => ACCENTS
            .iter()
            .find_map(|(name, one)| (*one == rgb).then_some(*name))
            .unwrap_or("Your own"),
    }
}

/// All there is to choose from. The desktop's is offered while it has one, and one that is not in
/// the list, from an older Sung, for as long as it is chosen.
fn choices(app: &App) -> Vec<Colour> {
    let now = app.now.settings.colour;
    let mut all = vec![Colour::Plain, Colour::Cover];
    if app.now.desktop_colour.is_some() || now == Colour::Desktop {
        all.push(Colour::Desktop);
    }
    all.extend(ACCENTS.map(|(_, rgb)| Colour::Own(rgb)));
    if !all.contains(&now) {
        all.push(now);
    }
    all
}

/// The discs. Each has the colour that buttons will have, not the one it is made from.
fn swatches(app: &App) -> El {
    let t = &app.theme();
    let plain = Theme::neutral(t.dark, t.high_contrast);
    let now = app.now.settings.colour;
    let discs = choices(app).into_iter().map(|choice| {
        let of = |rgb: u32| {
            let theme = plain.with_accent(Rgb::from_u32(rgb));
            (theme.primary, theme.on_primary)
        };
        let glyph = |glyph: &'static sung_assets::Glyph, ink: Color| {
            icon(glyph.at(metrics::GLYPH), metrics::GLYPH).color(ink)
        };
        let quiet = (t.surface_container_highest, t.on_surface);
        let (key, ink, on) = match choice {
            Colour::Plain => ("plain".to_owned(), (plain.primary, plain.on_primary), None),
            Colour::Cover => {
                let track = app.now.player.track.as_ref();
                let art = track.and_then(|track| track.art.as_ref());
                let on = art.map_or_else(
                    || glyph(&DISC, quiet.1),
                    |art| {
                        let round = shape::full(metrics::BUTTON);
                        picture(app, Some(art), metrics::BUTTON)
                            .radius(round)
                            .build()
                    },
                );
                ("cover".to_owned(), quiet, Some(on))
            }
            Colour::Desktop => {
                let ink = app.now.desktop_colour.map_or(quiet, of);
                ("desktop".to_owned(), ink, Some(glyph(&MINI, ink.1)))
            }
            Colour::Own(rgb) => (format!("{rgb:06x}"), of(rgb), None),
        };
        let key = format!("colour {key}");
        swatch(t, &key, name(choice), ink, on, choice == now)
            .on_press(move |app: &mut App| app.send(Command::Set(Setting::Colour(choice))))
    });
    row()
        .key("colours")
        .w_full()
        .flex_wrap()
        // The discs stand on the margin, not their targets.
        .mx((metrics::BUTTON - metrics::TARGET) * 0.5)
        .role("radiogroup")
        .label("Colour")
        .focus_group()
        .children(discs)
}

/// The line in Settings.
pub(crate) fn setting(app: &App) -> Entry {
    let t = &app.theme();
    let now = name(app.now.settings.colour);
    let words = paragraph(now, type_scale::BODY_MEDIUM, t.on_surface_variant);
    let body = col()
        .w_full()
        .gap(space::XS)
        .child(words)
        .child(swatches(app));
    Entry::new(
        "Colour",
        Some(now),
        sung_ui::setting_over(t, "Colour", None, body).key(row_key("Colour")),
    )
}
